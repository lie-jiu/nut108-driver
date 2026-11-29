//! Tauri 适配层（M4）。
//!
//! 这里只放「命令 → runtime 请求」的映射与事件转发，不放设备逻辑。
//! Tauri 依赖以可选 feature 引入：不启用时 workspace 只需 Rust 工具链即可
//! `fmt / clippy / test`；启用 `--features tauri` 时 CI 在 stable 与 MSRV 1.92
//! 双工具链上编译验证。M4 在此层补 command/event 映射与生命周期。

use nut108_runtime::Snapshot;

/// desktop shell 启动时向 UI 提供的第一帧数据。
#[derive(Debug, Clone)]
pub struct BootstrapPayload {
    /// runtime 快照。
    pub snapshot: Snapshot,
    /// 应用版本。
    pub version: &'static str,
}

impl BootstrapPayload {
    /// 新建。
    #[must_use]
    pub const fn new(snapshot: Snapshot) -> Self {
        Self {
            snapshot,
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}

/// Tauri 最小编译 spike：只构造 builder，不启动事件循环。
///
/// 打开 `--features tauri` 时才会拉入 tauri 2.13；这样没有 MSVC/WebView2 的环境
/// 仍能构建其他 crate，而 CI 上可以单独验证 Tauri 能否编译。
#[cfg(feature = "tauri")]
pub fn default_builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_starts_disconnected() {
        let payload = BootstrapPayload::new(Snapshot::disconnected());
        assert_eq!(payload.snapshot.revision.get(), 0);
        assert!(payload.snapshot.device.is_none());
        assert!(!payload.version.is_empty());
    }
}
