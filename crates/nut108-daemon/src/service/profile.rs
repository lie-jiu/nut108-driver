//! 配置方案：列表、读取、抓取保存、改名/复制/删除、导入导出。
//!
//! 文件读写本身很快（最多 10 个 JSON），且 `ProfileStore` 自带跨进程文件锁，
//! 不需要挪到线程池。**只有 `save` 需要碰设备**（要把当前状态抓成一份方案），
//! 那一步走 `spawn_blocking`。
//!
//! `profile_apply` / `profile_restore` 是整份写事务 + 备份，还没搬（见 §13.4）。

use std::sync::Arc;

use nut108_ipc::ApiError;
use nut108_runtime::apply::capture_profile;
use nut108_runtime::profile_store::{ImportOutcome, Profile, ProfileSummary};
use serde::Serialize;

use super::blocking;
use crate::app::Daemon;

/// 方案列表结果。
#[derive(Debug, Serialize)]
pub struct ProfileListing {
    /// 可用方案。
    pub profiles: Vec<ProfileSummary>,
    /// 损坏文件说明（已隔离）。
    pub broken: Vec<String>,
}

/// 列出全部方案。
pub fn list(daemon: &Arc<Daemon>) -> Result<ProfileListing, ApiError> {
    let listing = daemon.profiles().list().map_err(ApiError::from)?;
    Ok(ProfileListing {
        profiles: listing.profiles,
        broken: listing
            .broken
            .iter()
            .map(|broken| format!("{}：{}", broken.path.display(), broken.reason))
            .collect(),
    })
}

/// 读一个方案。
pub fn show(daemon: &Arc<Daemon>, id: &str) -> Result<Profile, ApiError> {
    daemon.profiles().load(id).map_err(ApiError::from)
}

/// 把设备当前状态抓成一份新方案并入库。
pub async fn save(daemon: &Arc<Daemon>, name: String) -> Result<Profile, ApiError> {
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let mut profile = capture_profile(&client, &name).map_err(ApiError::from)?;
        shared
            .profiles()
            .save(&mut profile)
            .map_err(ApiError::from)?;
        Ok(profile)
    })
    .await
}

/// 改名。
pub fn rename(daemon: &Arc<Daemon>, id: &str, name: &str) -> Result<Profile, ApiError> {
    daemon.profiles().rename(id, name).map_err(ApiError::from)
}

/// 复制一份。
pub fn duplicate(daemon: &Arc<Daemon>, id: &str, name: &str) -> Result<Profile, ApiError> {
    daemon
        .profiles()
        .duplicate(id, name)
        .map_err(ApiError::from)
}

/// 删除。
pub fn delete(daemon: &Arc<Daemon>, id: &str) -> Result<(), ApiError> {
    daemon.profiles().delete(id).map_err(ApiError::from)
}

/// 导出到指定路径，返回实际写入的路径。
///
/// 路径由界面用系统文件对话框选，守护进程只负责写——它没有窗口，弹不出对话框。
pub fn export(daemon: &Arc<Daemon>, id: &str, path: &str) -> Result<String, ApiError> {
    let target = std::path::PathBuf::from(path);
    daemon
        .profiles()
        .export_to(id, &target)
        .map_err(ApiError::from)?;
    Ok(target.display().to_string())
}

/// 从指定路径导入。
pub fn import(daemon: &Arc<Daemon>, path: &str) -> Result<ImportOutcome, ApiError> {
    daemon
        .profiles()
        .import_file(std::path::Path::new(path))
        .map_err(ApiError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[tokio::test]
    async fn save_without_a_device_is_disconnected() {
        let daemon = daemon();
        let error = save(&daemon, "测试".into()).await.expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }

    #[test]
    fn missing_profile_reports_an_error_instead_of_panicking() {
        let daemon = daemon();
        let error = show(&daemon, "no-such-id").expect_err("不存在");
        assert!(!error.message.is_empty());
        assert!(rename(&daemon, "no-such-id", "x").is_err());
        assert!(delete(&daemon, "no-such-id").is_err());
    }

    #[test]
    fn importing_a_missing_file_is_an_error() {
        let daemon = daemon();
        let error = import(&daemon, "C:/definitely/not/here.json").expect_err("文件不存在");
        assert!(!error.message.is_empty());
    }
}
