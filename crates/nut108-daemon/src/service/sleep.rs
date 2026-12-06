//! 休眠时间（`0x08` 读 / `0x07` 写，单位分钟）。

use std::sync::Arc;

use nut108_ipc::ApiError;

use super::blocking;
use crate::app::Daemon;

/// 读休眠分钟数。
pub async fn read(daemon: &Arc<Daemon>) -> Result<u8, ApiError> {
    if let Some(cached) = daemon.slot().sleep {
        return Ok(cached);
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let minutes = client.read_sleep().map_err(ApiError::from)?;
        shared.slot().set_sleep(minutes);
        Ok(minutes)
    })
    .await
}

/// 写休眠分钟数，返回设备读回值。
///
/// 写后必读回：`0x07` 会按设备支持的档位夹取，写 25 可能留下 30，
/// 直接把请求值当结果返回等于骗用户。
pub async fn write(daemon: &Arc<Daemon>, minutes: u8) -> Result<u8, ApiError> {
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        client.write_sleep(minutes).map_err(ApiError::from)?;
        let readback = client.read_sleep().map_err(ApiError::from)?;
        if readback != minutes {
            return Err(ApiError::from(nut108_core::Error::Protocol(format!(
                "休眠读回 {readback}，写入 {minutes}"
            ))));
        }
        shared.slot().set_sleep(readback);
        Ok(readback)
    })
    .await
}
