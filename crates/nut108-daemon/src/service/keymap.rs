//! 键位读取（5 层 × 147 格）与写回。
//!
//! 读是镜像缓存收益最大的一个命令：真机 USB 读满 5 层要约 2 s，2.4G 约 4 s。
//! 界面重开窗口时命中缓存直接返回，`refresh=true` 才真的回读设备。
//!
//! 写回**不重读整份键位**：写入值 + 读回差异就能拼出新的真相（见
//! `DeviceSlot::patch_layer`）。2.4G 下这是 4 s 与 0 ms 的差别。

use std::sync::Arc;

use nut108_core::Keycode;
use nut108_core::keymap::KeyDiff;
use nut108_core::types::Keymap;
use nut108_ipc::ApiError;

use super::blocking;
use crate::app::Daemon;

/// 读键位。`refresh` 为真时强制回读并刷新缓存。
pub async fn read(daemon: &Arc<Daemon>, refresh: bool) -> Result<Keymap, ApiError> {
    if !refresh && let Some(cached) = daemon.slot().keymap.clone() {
        return Ok(cached);
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let keymap = client.read_keymap().map_err(ApiError::from)?;
        shared.slot().set_keymap(keymap.clone());
        Ok(keymap)
    })
    .await
}

/// 写一层键位，返回读回差异（空表示逐格一致）。
pub async fn write(
    daemon: &Arc<Daemon>,
    layer: u8,
    keys: Vec<u16>,
) -> Result<Vec<KeyDiff>, ApiError> {
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let keycodes = keys.into_iter().map(Keycode::new).collect::<Vec<_>>();
        let diffs = client
            .write_layer(layer, keycodes.clone())
            .map_err(ApiError::from)?;
        shared.slot().patch_layer(layer, &keycodes, &diffs);
        Ok(diffs)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[tokio::test]
    async fn write_without_a_device_is_disconnected() {
        let daemon = daemon();
        let error = write(&daemon, 0, vec![0; 147]).await.expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }
}
