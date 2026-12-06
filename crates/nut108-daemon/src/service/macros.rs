//! 宏读写（16 条 / 1380 字节，容量与条数来自设备握手）。
//!
//! 解析失败不报错，转成 `warning` 交给界面——一条坏宏不该让整个宏页打不开。
//! 写入后由 actor 读回比对，`verified=false` 如实上报，不假装成功。

use std::sync::Arc;

use nut108_core::Error;
use nut108_core::macros::{MacroActionDto, MacroSet, MacroView};
use nut108_ipc::ApiError;
use serde::Serialize;

use super::blocking;
use crate::app::Daemon;

/// 读宏缓冲并解析。
pub async fn read(daemon: &Arc<Daemon>) -> Result<MacroView, ApiError> {
    let client = daemon.client()?;
    blocking(move || {
        // 与旧命令层一致：先握手拿条数与容量，再读缓冲。
        let handshake = client.probe().map_err(ApiError::from)?;
        let bytes = client.read_macros().map_err(ApiError::from)?;
        Ok(MacroView::from_bytes(
            &bytes,
            handshake.macro_count,
            handshake.capabilities.macro_capacity,
        ))
    })
    .await
}

/// 宏写入结果。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct MacroWriteResult {
    /// 读回是否与写入一致。
    pub verified: bool,
    /// 写入字节数（不含容量填充）。
    pub bytes: usize,
}

/// 写宏。
pub async fn write(
    daemon: &Arc<Daemon>,
    macros: Vec<Vec<MacroActionDto>>,
) -> Result<MacroWriteResult, ApiError> {
    let client = daemon.client()?;
    blocking(move || {
        let handshake = client.probe().map_err(ApiError::from)?;
        let set = MacroSet::new(
            macros
                .iter()
                .map(|actions| actions.iter().map(MacroActionDto::to_action).collect())
                .collect(),
        );
        let encoded = set.encode();
        if encoded.len() > handshake.capabilities.macro_capacity as usize {
            return Err(ApiError::from(Error::Profile(format!(
                "宏内容 {} 字节超过容量 {}",
                encoded.len(),
                handshake.capabilities.macro_capacity
            ))));
        }
        let verified = client
            .write_macros(encoded.clone())
            .map_err(ApiError::from)?;
        Ok(MacroWriteResult {
            verified,
            bytes: encoded.len(),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn write_without_a_device_is_disconnected() {
        let daemon =
            Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"));
        let error = write(&daemon, Vec::new()).await.expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }
}
