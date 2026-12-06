//! 设备运行时：actor、状态机与快照。
//!
//! M0 只落状态机与 revision 语义；HID actor、命令队列、进程租约在 M1a 实现。
//! 这里先固定「谁说真话」：前端只存草稿，设备真相永远来自 actor 快照 + revision。

pub mod actor;
pub mod apply;
pub mod connect;
pub mod devices;
pub mod fake;
pub mod hid;
pub mod lease;
pub mod profile_store;
pub mod session;
pub mod settings;
pub mod stream;
pub mod trace;

use nut108_core::types::DeviceInfo;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// 重连与心跳节奏。
///
/// 只在长驻连接（GUI、`nut108 watch`）里启用；CLI 的单次命令仍走阻塞式 actor，
/// 不留任何轮询开销。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// 空闲轮询周期：`Disconnected` 时按这个节奏尝试重开设备。
    ///
    /// 也是 actor 线程在空闲时唯一会被唤醒的原因，取值不宜过小。
    pub poll_interval: Duration,
    /// `Ready` 状态下的只读心跳间隔；`None` 关闭心跳。
    ///
    /// 心跳用来发现「设备被拔掉但主机没有报错」的情况：GUI 空闲时不发命令，
    /// 没有心跳就只能等用户下一次操作才知道设备没了。
    pub heartbeat: Option<Duration>,
}

impl ReconnectPolicy {
    /// 桌面端默认：1 秒重连节奏 + 2 秒只读心跳。
    #[must_use]
    pub const fn desktop() -> Self {
        Self {
            poll_interval: Duration::from_secs(1),
            heartbeat: Some(Duration::from_secs(2)),
        }
    }

    /// 只重连不心跳：给不想产生任何空闲设备流量的场景（诊断、录像对比）。
    #[must_use]
    pub const fn on_demand() -> Self {
        Self {
            poll_interval: Duration::from_secs(1),
            heartbeat: None,
        }
    }
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self::desktop()
    }
}

/// 设备连接状态。写事务只能在 `Servicing` 里进行，且只能有一个。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceState {
    /// 没有设备。
    Disconnected,
    /// 正在握手/枚举。
    Connecting,
    /// 空闲可用。
    Ready,
    /// 正在执行写事务；期间的普通命令排队等待。
    Servicing,
}

impl DeviceState {
    /// 是否允许发起写事务。
    #[must_use]
    pub const fn can_start_write(self) -> bool {
        matches!(self, Self::Ready)
    }

    /// 写事务结束必须回到 `Ready` 或 `Disconnected`，不允许停在 `Servicing`。
    #[must_use]
    pub const fn is_terminal_after_write(self) -> bool {
        matches!(self, Self::Ready | Self::Disconnected)
    }
}

/// 单调递增的 revision。前端凭它判断快照是否过期。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Revision(u64);

impl Revision {
    /// 初始值。
    #[must_use]
    pub const fn initial() -> Self {
        Self(0)
    }

    /// 当前值。
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// 前进一格；溢出时饱和到 `u64::MAX`（实际不可能触发）。
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// 前端可拿到的一份状态快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// 设备信息；未连接时为 `None`。
    pub device: Option<DeviceInfo>,
    /// 当前状态。
    pub state: DeviceState,
    /// 快照版本。
    pub revision: Revision,
}

impl Snapshot {
    /// 未连接时的初始快照。
    #[must_use]
    pub const fn disconnected() -> Self {
        Self {
            device: None,
            state: DeviceState::Disconnected,
            revision: Revision::initial(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_only_from_ready() {
        assert!(DeviceState::Ready.can_start_write());
        for state in [
            DeviceState::Disconnected,
            DeviceState::Connecting,
            DeviceState::Servicing,
        ] {
            assert!(!state.can_start_write(), "{state:?} 不该允许写");
        }
    }

    #[test]
    fn servicing_must_be_left() {
        assert!(!DeviceState::Servicing.is_terminal_after_write());
        assert!(DeviceState::Ready.is_terminal_after_write());
        assert!(DeviceState::Disconnected.is_terminal_after_write());
    }

    #[test]
    fn revision_is_monotonic() {
        let a = Revision::initial();
        let b = a.next();
        assert_eq!(a.get(), 0);
        assert_eq!(b.get(), 1);
        assert!(b > a);
    }

    #[test]
    fn initial_snapshot_is_disconnected() {
        let snapshot = Snapshot::disconnected();
        assert_eq!(snapshot.state, DeviceState::Disconnected);
        assert!(snapshot.device.is_none());
        assert_eq!(snapshot.revision, Revision::initial());
    }
}
