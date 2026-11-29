//! Tauri 侧的应用状态：设备会话、ProfileStore、布局与便携模式。
//!
//! 设备 I/O 全部经 [`RuntimeClient`]（actor 线程），这里只持句柄与租约；
//! 命令层不直接碰 HID。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use nut108_core::error::{Error, Result};
use nut108_core::layout::{KeyLayout, Nut108Layout};
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::connect::data_dir;
use nut108_runtime::lease::FileLease;
use nut108_runtime::profile_store::ProfileStore;

/// 一次设备会话；字段顺序即 drop 顺序，先停 actor 再放租约。
#[derive(Debug)]
pub struct DeviceSession {
    /// actor 客户端。
    pub client: RuntimeClient,
    /// actor 线程。
    pub actor: JoinHandle<()>,
    /// 事件转发线程。
    pub forwarder: Option<JoinHandle<()>>,
    /// 设备租约。
    pub lease: FileLease,
}

impl DeviceSession {
    /// 关闭会话：先停 actor（Drop 发 Shutdown），再等线程，最后放租约。
    pub fn close(self) {
        let Self {
            client,
            actor,
            forwarder,
            lease,
        } = self;
        drop(client);
        let _ = actor.join();
        if let Some(forwarder) = forwarder {
            let _ = forwarder.join();
        }
        drop(lease);
    }
}

/// 应用全局状态。字段用 `Arc` 包一层，方便 async 命令在 `await` 前 clone 出来。
#[derive(Debug, Clone)]
pub struct AppState {
    /// 当前设备会话；`None` 表示未连接。
    pub session: Arc<Mutex<Option<DeviceSession>>>,
    /// 主机侧方案存储。
    pub profiles: Arc<ProfileStore>,
    /// 109 键布局（3D/2D 共用）。
    pub layout: Arc<KeyLayout>,
    /// 是否便携模式（数据写在程序目录）。
    pub portable: bool,
    /// 最近一次连接失败原因，UI 空状态展示用。
    pub last_error: Arc<Mutex<Option<String>>>,
}

impl AppState {
    /// 构造：解析布局、确定数据目录、打开 ProfileStore。
    pub fn new() -> Result<Self> {
        let layout =
            Nut108Layout::from_json(include_str!("../../../fixtures/layout/nut108-layout.json"))?
                .key_layout()?;

        let portable = std::env::args().any(|arg| arg == "--portable");
        let profiles = if portable {
            let dir = program_dir()?;
            ProfileStore::open_portable(&dir)?
        } else {
            ProfileStore::open_default()
        };

        Ok(Self {
            session: Arc::new(Mutex::new(None)),
            profiles: Arc::new(profiles),
            layout: Arc::new(layout),
            portable,
            last_error: Arc::new(Mutex::new(None)),
        })
    }

    /// 备份目录：便携模式在程序目录，否则在数据目录。
    pub fn backup_dir(&self) -> Result<PathBuf> {
        let base = if self.portable {
            program_dir()?
        } else {
            data_dir()
        };
        let dir = base.join("backups");
        std::fs::create_dir_all(&dir)
            .map_err(|error| Error::Io(format!("创建备份目录失败: {error}")))?;
        Ok(dir)
    }
}

/// 便携模式的程序目录。
pub fn program_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()
        .map_err(|error| Error::Io(format!("取可执行文件路径失败: {error}")))?;
    exe.parent()
        .map(PathBuf::from)
        .ok_or_else(|| Error::Io("可执行文件没有父目录".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_loads_and_state_is_constructible() {
        let state = AppState::new().expect("状态可构造");
        assert_eq!(state.layout.keys.len(), 109);
        assert!(state.backup_dir().is_ok());
    }

    #[test]
    fn portable_dir_resolution_does_not_panic() {
        // 只验证路径规则可得；真实可写性由 ProfileStore::open_portable 校验
        assert!(program_dir().is_ok());
    }
}
