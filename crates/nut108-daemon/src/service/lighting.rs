//! 灯效与逐键 RGB 的读写路径。
//!
//! RGB 按记录分开缓存：界面会同时看记录 0（固件渲染用）与 1–3（只读参考），
//! 混成一份会让「切记录」变成一次设备往返。

use std::sync::Arc;

use nut108_core::protocol;
use nut108_core::rgb::{self, WRITABLE_RECORD};
use nut108_core::types::{HsColor, LightingState};
use nut108_ipc::ApiError;
use serde::Serialize;

use super::blocking;
use crate::app::Daemon;

/// 读灯效状态（模式、亮度、速度、颜色）。
pub async fn read(daemon: &Arc<Daemon>, refresh: bool) -> Result<LightingState, ApiError> {
    if !refresh && let Some(cached) = daemon.slot().lighting {
        return Ok(cached);
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let lighting = client.read_lighting().map_err(ApiError::from)?;
        shared.slot().set_lighting(lighting);
        Ok(lighting)
    })
    .await
}

/// 读某个 RGB 记录（0–3）。
pub async fn read_rgb(
    daemon: &Arc<Daemon>,
    record: u8,
    refresh: bool,
) -> Result<Vec<HsColor>, ApiError> {
    if record > 3 {
        return Err(ApiError::new(
            "protocol",
            format!("RGB 记录必须是 0..=3，收到 {record}"),
        ));
    }
    if !refresh && let Some(cached) = daemon.slot().rgb[usize::from(record)].clone() {
        return Ok(cached);
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let colors = client.read_rgb_record(record).map_err(ApiError::from)?;
        shared.slot().set_rgb(record, colors.clone());
        Ok(colors)
    })
    .await
}

/// 写灯效，返回设备读回值（不是请求值——亮度可能被固件夹到上限）。
pub async fn write(
    daemon: &Arc<Daemon>,
    lighting: LightingState,
    save: bool,
) -> Result<LightingState, ApiError> {
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let readback = client
            .write_lighting(lighting, save)
            .map_err(ApiError::from)?;
        shared.slot().set_lighting(readback);
        Ok(readback)
    })
    .await
}

/// 逐键 RGB 写入结果。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct RgbApplyResult {
    /// 读回与写入不一致的格数。
    pub mismatched: usize,
}

/// 逐格写 RGB 记录 0。
///
/// 147 次单格写是固件协议决定的（没有批量写 RGB 的命令），`save` 只在最后一格
/// 带上，避免为「保存」把 147 格重写一遍。
pub async fn write_rgb(
    daemon: &Arc<Daemon>,
    cells: Vec<HsColor>,
    save: bool,
) -> Result<RgbApplyResult, ApiError> {
    if cells.len() != protocol::MATRIX_CELLS as usize {
        return Err(ApiError::new(
            "protocol",
            format!(
                "RGB 需要 {} 格，收到 {}",
                protocol::MATRIX_CELLS,
                cells.len()
            ),
        ));
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let mut mismatched = 0usize;
        for (cell, color) in cells.iter().enumerate() {
            let (row, col) = rgb::cell_to_row_col(cell as u16).map_err(ApiError::from)?;
            let readback = client
                .write_rgb_cell(WRITABLE_RECORD, row, col, *color, false)
                .map_err(ApiError::from)?;
            if readback != *color {
                mismatched += 1;
            }
        }
        if save {
            let last = cells.len() - 1;
            let (row, col) = rgb::cell_to_row_col(last as u16).map_err(ApiError::from)?;
            client
                .write_rgb_cell(WRITABLE_RECORD, row, col, cells[last], true)
                .map_err(ApiError::from)?;
        }
        // 镜像按写入值更新：不一致的格数已经如实报给界面，缓存再留旧值只会更糟。
        shared.slot().set_rgb(WRITABLE_RECORD, cells);
        Ok(RgbApplyResult { mismatched })
    })
    .await
}

/// 写入上色层（固件 69.2.0 起，`0x2F`）。
pub async fn paint(
    daemon: &Arc<Daemon>,
    mask: Vec<u8>,
    colors: Vec<HsColor>,
    enabled: bool,
) -> Result<(), ApiError> {
    if mask.len() != protocol::PAINT_MASK_BYTES {
        return Err(ApiError::new(
            "protocol",
            format!(
                "上色层 mask 需要 {} 字节，收到 {}",
                protocol::PAINT_MASK_BYTES,
                mask.len()
            ),
        ));
    }
    if colors.len() != protocol::LOGICAL_LED_COUNT as usize {
        return Err(ApiError::new(
            "protocol",
            format!(
                "上色层颜色需要 {} 颗，收到 {}",
                protocol::LOGICAL_LED_COUNT,
                colors.len()
            ),
        ));
    }
    let client = daemon.client()?;
    blocking(move || {
        client
            .apply_paint_layer(mask, colors, enabled)
            .map_err(ApiError::from)
    })
    .await
}

/// 清空固件里的上色层，并把图层开关恢复到 `enabled`。
pub async fn clear_paint(daemon: &Arc<Daemon>, enabled: bool) -> Result<(), ApiError> {
    let client = daemon.client()?;
    blocking(move || client.clear_paint_layer(enabled).map_err(ApiError::from)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[tokio::test]
    async fn rgb_write_rejects_a_wrong_cell_count_before_touching_the_device() {
        let daemon = daemon();
        let error = write_rgb(&daemon, vec![HsColor { h: 0, s: 0 }; 3], false)
            .await
            .expect_err("格数不对必须报错");
        assert_eq!(error.code, "protocol");
        assert!(error.message.contains("147"), "{}", error.message);
    }

    #[tokio::test]
    async fn paint_rejects_a_wrong_mask_length() {
        let daemon = daemon();
        let error = paint(
            &daemon,
            vec![0; 3],
            vec![HsColor { h: 0, s: 0 }; 130],
            false,
        )
        .await
        .expect_err("mask 长度不对必须报错");
        assert_eq!(error.code, "protocol");
    }

    #[tokio::test]
    async fn paint_rejects_a_wrong_led_count() {
        let daemon = daemon();
        let error = paint(
            &daemon,
            vec![0; protocol::PAINT_MASK_BYTES],
            vec![HsColor { h: 0, s: 0 }; 7],
            false,
        )
        .await
        .expect_err("灯数不对必须报错");
        assert_eq!(error.code, "protocol");
    }

    #[tokio::test]
    async fn writes_report_disconnected_instead_of_panicking() {
        let daemon = daemon();
        let error = write(
            &daemon,
            LightingState {
                effect: 2,
                brightness: 100,
                speed: 100,
                color: HsColor { h: 0, s: 255 },
            },
            false,
        )
        .await
        .expect_err("未连接");
        assert_eq!(error.code, "disconnected");

        let error = clear_paint(&daemon, false).await.expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }
}
