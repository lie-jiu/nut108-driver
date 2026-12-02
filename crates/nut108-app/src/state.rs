//! Tauri 侧的应用状态：设备会话、ProfileStore、布局与便携模式。
//!
//! 设备 I/O 全部经 [`RuntimeClient`]（actor 线程），这里只持句柄与租约；
//! 命令层不直接碰 HID。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use nut108_core::error::{Error, Result};
use nut108_core::layout::{KeyLayout, Nut108Layout};
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::connect::data_dir;
use nut108_runtime::lease::FileLease;
use nut108_runtime::profile_store::ProfileStore;

use crate::settings::{self as app_settings, AppSettings};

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

/// 律动运行状态（前端开关与状态条共用）。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RhythmStatus {
    /// 是否有一路律动会话（暂停时仍为 true）。
    pub running: bool,
    /// 暂停保持：采集线程继续排空缓冲，但不发 HID 帧，键盘保留最后一帧。
    pub paused: bool,
    /// `compact` / `full`。
    pub mode: String,
    /// 目标帧率（来自设置）。
    pub target_fps: u8,
    /// 最近一秒实际发送帧率；暂停/停止为 0。
    pub fps: f32,
    /// 最近一秒 HID 包率；暂停/停止为 0。
    pub packets_per_second: f32,
    /// 当前采集的输出设备描述。
    pub device: Option<String>,
    /// 最近一帧的 21 段电平（0–255，与 `0x2B` 同口径）。
    pub levels: [u8; 21],
    /// 本次会话累计发送的帧数。
    pub frames_total: u64,
    /// 本次会话累计发送的 HID 帧数。
    pub packets_total: u64,
    /// 停止原因；正常停止为 `None`。
    pub error: Option<String>,
}

impl Default for RhythmStatus {
    fn default() -> Self {
        Self {
            running: false,
            paused: false,
            mode: "compact".into(),
            target_fps: 30,
            fps: 0.0,
            packets_per_second: 0.0,
            device: None,
            levels: [0; 21],
            frames_total: 0,
            packets_total: 0,
            error: None,
        }
    }
}

/// 一个正在运行的律动线程。
#[derive(Debug)]
pub struct RhythmSession {
    /// 停止标志。
    pub stop: Arc<AtomicBool>,
    /// 暂停标志：线程仍排空 WASAPI，但不发 HID 帧。
    pub pause: Arc<AtomicBool>,
    /// 采集 + 推流线程。
    pub thread: Option<JoinHandle<()>>,
    /// 线程回写、命令读取的状态。
    pub status: Arc<Mutex<RhythmStatus>>,
}

impl RhythmSession {
    /// 通知线程停止并等待退出（不负责 `0x26`，由调用方在持有设备会话时发）。
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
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
    /// 当前律动会话；`None` 表示未运行。
    pub rhythm: Arc<Mutex<Option<RhythmSession>>>,
    /// M7 设置：律动调参、开机自启与启动模式。
    pub settings: Arc<Mutex<AppSettings>>,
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
        let settings_path = app_settings::settings_path(portable, &data_dir(), &program_dir()?);
        let settings = app_settings::load(&settings_path);

        Ok(Self {
            session: Arc::new(Mutex::new(None)),
            profiles: Arc::new(profiles),
            layout: Arc::new(layout),
            portable,
            last_error: Arc::new(Mutex::new(None)),
            rhythm: Arc::new(Mutex::new(None)),
            settings: Arc::new(Mutex::new(settings)),
        })
    }

    /// 设置文件路径；普通模式在数据目录，便携模式在程序目录。
    pub fn settings_path(&self) -> Result<PathBuf> {
        Ok(app_settings::settings_path(
            self.portable,
            &data_dir(),
            &program_dir()?,
        ))
    }

    /// 持久化设置。命令层负责在成功后同步自启开关。
    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        app_settings::save(&self.settings_path()?, settings)
    }

    /// 停止律动（幂等）。可安全用于断开设备与关窗路径。
    pub fn stop_rhythm(&self) {
        let taken = self.rhythm.lock().ok().and_then(|mut guard| guard.take());
        if let Some(mut rhythm) = taken {
            rhythm.stop();
        }
        if let Ok(session) = self.session.lock()
            && let Some(session) = session.as_ref()
        {
            let _ = session.client.stop_stream();
        }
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
