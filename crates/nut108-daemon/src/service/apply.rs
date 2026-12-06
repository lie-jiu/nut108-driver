//! 方案应用与从备份恢复。
//!
//! 一次应用是一条**写事务**：5 层键位 + 宏 + 灯效 + 147 格 RGB + 休眠，中间任何
//! 一步失败都会停在当前阶段。所以：
//!
//! 1. 先校验作用域（VID/PID/矩阵尺寸/层数），不兼容直接拒绝，别写坏一半；
//! 2. **先抓备份再动手**——备份写不出来就不开始，否则失败后无处回滚；
//! 3. 逐阶段进度经 `write-progress` 广播，失败额外补一条 `write-failed`
//!    （`may_have_partially_written: true`，界面据此提示「设备可能已被改动」）。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{SystemTime, UNIX_EPOCH};

use nut108_ipc::ApiError;
use nut108_ipc::api::event;
use nut108_runtime::apply::{ApplyPlan, ApplyProgress, ApplyReport, StageStatus, capture_profile};
use nut108_runtime::profile_store::{DeviceScope, PROFILE_FORMAT, Profile};
use serde::Serialize;

use super::blocking;
use crate::app::{Daemon, program_dir};

/// 应用结果 + 备份路径。
#[derive(Debug, Serialize)]
pub struct ApplyOutcome {
    /// 逐阶段结果。
    pub report: ApplyReport,
    /// 应用前自动备份。
    pub backup_path: Option<String>,
}

/// 写事务失败事件（`write-failed` 的载荷）。
#[derive(Debug, Serialize)]
pub struct WriteFailed {
    /// 失败的阶段。
    pub stage: nut108_runtime::apply::WriteStage,
    /// 失败原因。
    pub message: String,
    /// 是否可能已部分写入。
    pub may_have_partially_written: bool,
    /// 设备是否已被改动。
    pub device_updated: bool,
}

/// 应用一个已入库的方案。
pub async fn apply(daemon: &Arc<Daemon>, id: String) -> Result<ApplyOutcome, ApiError> {
    let profile = daemon.profiles().load(&id).map_err(ApiError::from)?;
    let shared = daemon.clone();
    blocking(move || run(&shared, &profile)).await
}

/// 从磁盘上的方案文件恢复（用户在文件对话框里选的路径）。
pub async fn restore(daemon: &Arc<Daemon>, path: String) -> Result<ApplyOutcome, ApiError> {
    let text = std::fs::read_to_string(&path)
        .map_err(|error| ApiError::new("io", format!("读取 {path} 失败：{error}")))?;
    let profile: Profile = serde_json::from_str(&text)
        .map_err(|error| ApiError::new("serde", format!("方案文件无效：{error}")))?;
    if profile.format != PROFILE_FORMAT {
        return Err(ApiError::new("profile", "不是 nut108.profile 文件"));
    }
    let shared = daemon.clone();
    blocking(move || run(&shared, &profile)).await
}

/// 真正的写事务。必须在 `spawn_blocking` 里跑：一次应用几十秒。
fn run(daemon: &Arc<Daemon>, profile: &Profile) -> Result<ApplyOutcome, ApiError> {
    let client = daemon.client()?;

    let handshake = client.probe().map_err(ApiError::from)?;
    let target = DeviceScope::from_device(&handshake.info, &handshake.capabilities);
    profile.ensure_compatible(&target).map_err(ApiError::from)?;

    let backup = capture_profile(&client, "pre-apply").map_err(ApiError::from)?;
    let backup_path = write_backup(daemon, &backup)?;

    let plan = ApplyPlan::from_profile(profile);
    let (tx, rx) = channel::<ApplyProgress>();
    let forwarder = spawn_progress_forwarder(daemon.clone(), rx);
    let result = client.apply_profile(plan, tx);
    let _ = forwarder.join();
    let report = result.map_err(ApiError::from)?;

    Ok(ApplyOutcome {
        report,
        backup_path: Some(backup_path.display().to_string()),
    })
}

/// 把 actor 线程推来的进度转成 IPC 事件。
fn spawn_progress_forwarder(
    daemon: Arc<Daemon>,
    rx: std::sync::mpsc::Receiver<ApplyProgress>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("nut108d-apply-progress".into())
        .spawn(move || {
            while let Ok(progress) = rx.recv() {
                if progress.status == StageStatus::Failed {
                    daemon.publish(
                        event::WRITE_FAILED,
                        &WriteFailed {
                            stage: progress.stage,
                            message: progress.detail.clone().unwrap_or_default(),
                            may_have_partially_written: true,
                            device_updated: true,
                        },
                    );
                }
                daemon.publish(event::WRITE_PROGRESS, &progress);
            }
        })
        .unwrap_or_else(|error| {
            // 起不了线程就别拦着应用：进度只是观感，写事务本身照跑。
            crate::diag::warn(format!("进度转发线程启动失败：{error}"));
            std::thread::spawn(|| {})
        })
}

/// 应用前备份：落在 `<数据目录>/backups/pre-apply-<时间戳>.json`。
fn write_backup(daemon: &Daemon, profile: &Profile) -> Result<PathBuf, ApiError> {
    let dir = backup_dir(daemon)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let path = dir.join(format!("pre-apply-{stamp}.json"));
    let text = serde_json::to_string_pretty(profile)
        .map_err(|error| ApiError::new("serde", format!("序列化备份失败：{error}")))?;
    std::fs::write(&path, text)
        .map_err(|error| ApiError::new("io", format!("写入备份失败：{error}")))?;
    Ok(path)
}

/// 备份目录。便携模式在程序目录，普通模式在数据目录。
fn backup_dir(daemon: &Daemon) -> Result<PathBuf, ApiError> {
    let base: PathBuf = if daemon.portable() {
        program_dir().map_err(ApiError::from)?
    } else {
        PathBuf::from(daemon.data_dir())
    };
    let dir = base.join("backups");
    std::fs::create_dir_all(&dir)
        .map_err(|error| ApiError::new("io", format!("创建备份目录失败：{error}")))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[tokio::test]
    async fn apply_of_a_missing_profile_fails_before_touching_the_device() {
        let daemon = daemon();
        let error = apply(&daemon, "no-such-id".into())
            .await
            .expect_err("不存在");
        // 关键不变量：方案先加载，读不到就在这一步失败，不会走到设备
        // （否则报的是 `disconnected`，会让人以为是设备问题）。
        assert_ne!(error.code, "disconnected");
        assert_eq!(error.code, "io", "{}", error.message);
    }

    #[tokio::test]
    async fn restore_of_a_missing_file_reports_io() {
        let daemon = daemon();
        let error = restore(&daemon, "C:/definitely/not/here.json".into())
            .await
            .expect_err("文件不存在");
        assert_eq!(error.code, "io");
    }

    #[test]
    fn backup_dir_is_created_on_demand() {
        let daemon = daemon();
        let dir = backup_dir(&daemon).expect("可创建");
        assert!(dir.ends_with("backups"));
        assert!(dir.is_dir());
    }
}
