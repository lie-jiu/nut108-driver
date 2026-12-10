//! 设备连接与只读状态。
//!
//! 连接顺序不能改：**先抢租约再打开设备**（`connect_reconnecting` 内部已保证），
//! 否则两个进程会同时打开同一个 HID 接口，都以为自己能写。

use std::sync::Arc;

use nut108_core::types::{ArrowLightAction, DeviceCapabilities, DeviceStatus};
use nut108_ipc::ApiError;
use nut108_runtime::Snapshot;
use nut108_runtime::connect::connect_reconnecting;

use super::blocking;
use crate::app::{Daemon, DeviceSession, reconnect_policy, spawn_forwarder};
use crate::diag;

/// 连接设备。已连接时直接返回当前快照（幂等）。
pub async fn connect(daemon: &Arc<Daemon>) -> Result<Snapshot, ApiError> {
    if daemon.has_session() {
        return snapshot(daemon).await;
    }

    let shared = daemon.clone();
    blocking(move || {
        let connection = match connect_reconnecting(reconnect_policy()) {
            Ok(connection) => connection,
            Err(error) => {
                // 最常见的是 device-busy：界面或 CLI 已经占着设备。
                shared.set_last_error(Some(error.to_string()));
                diag::warn(format!("连接设备失败：{error}"));
                return Err(ApiError::from(error));
            }
        };

        let mut client = connection.client;
        let snapshot = client.snapshot().map_err(ApiError::from)?;
        let forwarder = client
            .take_events()
            .and_then(|events| spawn_forwarder(shared.clone(), events));

        shared.install_session(DeviceSession {
            client,
            actor: connection.handle,
            forwarder,
            lease: connection.lease,
        });
        shared.set_last_error(None);
        // 装上会话后立刻把状态落进槽位，界面不必等下一次 actor 事件。
        shared.apply_snapshot(snapshot.clone());
        diag::info(format!(
            "设备已连接：{}（rev {}）",
            snapshot
                .device
                .as_ref()
                .map_or("未知", |device| device.product_name.as_str()),
            snapshot.revision.get()
        ));
        Ok(snapshot)
    })
    .await
}

/// 断开设备。停律动、关 actor、放租约，顺序由 `DeviceSession::close` 保证。
pub async fn disconnect(daemon: &Arc<Daemon>) -> Result<Snapshot, ApiError> {
    let shared = daemon.clone();
    blocking(move || {
        // 先停音频侧：律动线程在跑时关 actor 会让它的下一帧直接失败。
        // `stop` 会 join 线程并补发 0x26（此时会话还在，幂等）。
        super::rhythm::stop(&shared);
        super::snake::stop(&shared);
        super::rhythm::stop_led_preview(&shared);
        if let Some(session) = shared.take_session() {
            session.close();
        }
        {
            let mut slot = shared.slot();
            slot.state = "disconnected".into();
            slot.device = None;
            slot.clear_mirror();
        }
        diag::info("设备已断开");
        // 与旧命令层一致：显式断开只回快照，不广播（actor 关闭时的事件已被 join 掉）。
        Ok(Snapshot::disconnected())
    })
    .await
}

/// 当前快照。未连接返回 `disconnected`，不报错。
pub async fn snapshot(daemon: &Arc<Daemon>) -> Result<Snapshot, ApiError> {
    let Ok(client) = daemon.client() else {
        return Ok(Snapshot::disconnected());
    };
    blocking(move || client.snapshot().map_err(ApiError::from)).await
}

/// 设备状态（`0x2E`）。命中 2 s 缓存就不碰设备。
pub async fn status(daemon: &Arc<Daemon>) -> Result<DeviceStatus, ApiError> {
    if let Some(cached) = daemon.slot().fresh_status() {
        return Ok(cached);
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let status = client.device_status().map_err(ApiError::from)?;
        shared.slot().set_status(status);
        Ok(status)
    })
    .await
}

/// 能力集合。握手时就有，缓存一次即可。
pub async fn capabilities(daemon: &Arc<Daemon>) -> Result<Option<DeviceCapabilities>, ApiError> {
    if let Some(cached) = daemon.slot().capabilities.clone() {
        return Ok(Some(cached));
    }
    let client = daemon.client()?;
    let shared = daemon.clone();
    blocking(move || {
        let capabilities = client.capabilities().map_err(ApiError::from)?;
        if let Some(capabilities) = capabilities.clone() {
            shared.slot().set_capabilities(capabilities);
        }
        Ok(capabilities)
    })
    .await
}

/// 方向键装饰灯：向 D2 发脉冲，等价于按 `Fn+[` / `Fn+]`。
///
/// 同步阻塞 50/100 ms，绝不能放进律动推流路径。
pub async fn pulse_arrow_light(
    daemon: &Arc<Daemon>,
    action: ArrowLightAction,
) -> Result<(), ApiError> {
    let client = daemon.client()?;
    blocking(move || client.pulse_arrow_light(action).map_err(ApiError::from)).await
}

/// 读 130 颗逻辑灯的当前颜色（`0x2D`）。律动进行中会被 actor 拒绝。
pub async fn read_led_colors(daemon: &Arc<Daemon>) -> Result<Vec<[u8; 3]>, ApiError> {
    let client = daemon.client()?;
    blocking(move || client.read_all_led_colors().map_err(ApiError::from)).await
}
