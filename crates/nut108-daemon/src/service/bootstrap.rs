//! 一次拿全：界面启动/重开窗口时只需要这一个调用。
//!
//! 返回的 `cache` 是镜像缓存的快照。界面把它直接灌进 store，就不再触发
//! `refreshDeviceData()` 的 5 层键位回读——这是「重开窗口 ≤300 ms」的全部来源。

use std::sync::Arc;

use nut108_core::KeycodeEntry;
use nut108_core::catalog;
use nut108_core::layout::KeyLayout;
use nut108_core::types::{DeviceCapabilities, DeviceStatus, HsColor, Keymap, LightingState};
use nut108_ipc::ApiError;
use nut108_ipc::api::SessionSnapshot;
use nut108_runtime::Snapshot;
use nut108_runtime::profile_store::ProfileSummary;
use nut108_runtime::settings::AppSettings;
use serde::Serialize;

use crate::app::Daemon;
use crate::service;

/// 镜像缓存快照。
#[derive(Debug, Serialize)]
pub struct CacheSnapshot {
    /// 键位。
    pub keymap: Option<Keymap>,
    /// 灯效。
    pub lighting: Option<LightingState>,
    /// 4 个 RGB 记录。
    pub rgb: Vec<Option<Vec<HsColor>>>,
    /// 休眠分钟。
    pub sleep: Option<u8>,
    /// 设备状态（可能已过期，界面按需重取）。
    pub status: Option<DeviceStatus>,
    /// 能力集合。
    pub capabilities: Option<DeviceCapabilities>,
    /// 缓存版本；界面据此判断是否需要重拉。
    pub mirror_rev: u64,
}

/// `session.bootstrap` 的返回体。字段与旧的 `Bootstrap` 一一对应，
/// 只多出 `session` 与 `cache` 两块。
#[derive(Debug, Serialize)]
pub struct BootstrapReply {
    /// 设备快照。
    pub snapshot: Snapshot,
    /// 守护进程版本。
    pub version: String,
    /// 109 键布局。
    pub layout: KeyLayout,
    /// 已保存方案。
    pub profiles: Vec<ProfileSummary>,
    /// 损坏方案（已隔离）。
    pub broken_profiles: Vec<String>,
    /// 是否便携模式。
    pub portable: bool,
    /// 运行平台：`std::env::consts::OS` 的原样值（`windows` / `linux` / `macos`）。
    ///
    /// 前端以前**完全拿不到平台信息**，所有提示都按 Windows 写：Linux 用户的
    /// "装 udev 规则"指引、`systemctl --user` 的启动方式都无处可放。
    /// 引 `plugin-os` 只为拿一个字符串不划算，随启动一次性返回最省。
    pub platform: String,
    /// 最近一次连接错误。
    pub last_error: Option<String>,
    /// 键码目录。
    pub keycodes: Vec<KeycodeEntry>,
    /// 数据目录（方案与备份所在）。
    pub data_dir: String,
    /// 设置。
    pub settings: AppSettings,
    /// 会话快照（含 `boot_id` / `led_seq` 等重连信息）。
    pub session: SessionSnapshot,
    /// 镜像缓存。
    pub cache: CacheSnapshot,
}

/// 组装 bootstrap。
pub async fn build(daemon: &Arc<Daemon>) -> Result<BootstrapReply, ApiError> {
    let snapshot = if daemon.has_session() {
        service::device::snapshot(daemon).await?
    } else {
        Snapshot::disconnected()
    };
    let listing = service::profile::list(daemon)?;

    // 一次性把槽位里的东西取出来：`std::sync::Mutex` 不可重入，
    // 如果在结构体字面量里再调 `daemon.snapshot()`（它也要锁槽位）会自锁。
    let (cache, last_error) = {
        let slot = daemon.slot();
        (
            CacheSnapshot {
                keymap: slot.keymap.clone(),
                lighting: slot.lighting,
                rgb: slot.rgb.to_vec(),
                sleep: slot.sleep,
                status: slot.fresh_status(),
                capabilities: slot.capabilities.clone(),
                mirror_rev: slot.mirror_rev,
            },
            slot.last_error.clone(),
        )
    };
    let session = daemon.snapshot();

    // 与旧命令层口径一致：数据目录取方案目录的父级（便携模式下就是程序目录）。
    let data_dir = daemon.profiles().root().parent().map_or_else(
        || daemon.profiles().root().display().to_string(),
        |path| path.display().to_string(),
    );

    Ok(BootstrapReply {
        snapshot,
        version: daemon.version().to_owned(),
        layout: daemon.layout().clone(),
        profiles: listing.profiles,
        broken_profiles: listing.broken,
        portable: daemon.portable(),
        platform: std::env::consts::OS.to_owned(),
        last_error,
        keycodes: catalog::entries(),
        data_dir,
        settings: service::settings::get(daemon),
        session,
        cache,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// 回归：`bootstrap` 里曾把 `daemon.slot()` 的临时守卫带进结构体字面量，
    /// 与后面 `daemon.snapshot()`（同样要锁槽位）撞成自锁，表现为界面一开就卡死。
    #[tokio::test]
    async fn bootstrap_does_not_self_deadlock() {
        let daemon =
            Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"));
        let reply = tokio::time::timeout(Duration::from_secs(5), build(&daemon))
            .await
            .expect("bootstrap 不应自锁")
            .expect("bootstrap 应成功");

        assert_eq!(reply.layout.keys.len(), 109);
        assert!(reply.keycodes.len() > 600, "键码目录太小");
        assert!(reply.cache.keymap.is_none(), "未连接时缓存应为空");
        assert_eq!(
            reply.snapshot.state,
            nut108_runtime::DeviceState::Disconnected
        );
        assert_eq!(reply.session.device_state, "disconnected");
    }
}
