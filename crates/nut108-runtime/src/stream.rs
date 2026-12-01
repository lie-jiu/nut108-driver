//! 律动推流模式规划。固件侧帧序由 `Session::write_stream_frame` 保证。

use nut108_core::types::DeviceCapabilities;
use serde::{Deserialize, Serialize};

/// 推流模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StreamMode {
    /// 21 个锚点，3 包/帧。
    Compact,
    /// 130 颗逻辑灯，15 包/帧。
    Full,
}

impl StreamMode {
    /// 该模式的逻辑灯数。
    #[must_use]
    pub const fn led_count(self) -> usize {
        match self {
            Self::Compact => 21,
            Self::Full => 130,
        }
    }

    /// 工程默认帧率上限：compact 30，full 10（D15 禁止 full 30）。
    #[must_use]
    pub const fn max_fps(self) -> u8 {
        match self {
            Self::Compact => 30,
            Self::Full => 10,
        }
    }
}

/// 一帧如何发。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamPlan {
    /// compact / full。
    pub mode: StreamMode,
    /// 是否追加 `0x2A` 整帧提交（仅 compact 且固件 ≥69.0.1）。
    pub commit: bool,
    /// 是否追加 `0x2B` 电平（仅 compact 且固件 ≥69.0.2）。
    pub levels: bool,
}

impl StreamPlan {
    /// 根据能力与 `0x29` 实握手结果决定模式。
    ///
    /// 老固件（没有 69 版本前缀）不碰 `0x29`/`0x2A`/`0x2B`，直接全量。
    #[must_use]
    pub fn from_capabilities(capabilities: &DeviceCapabilities, compact_confirmed: bool) -> Self {
        if compact_confirmed && capabilities.supports_compact {
            Self {
                mode: StreamMode::Compact,
                commit: capabilities.supports_frame_commit,
                levels: capabilities.supports_levels,
            }
        } else {
            Self {
                mode: StreamMode::Full,
                commit: false,
                levels: false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nut108_core::types::{DeviceCapabilities, FirmwareKind, FirmwareVersion};

    use super::*;

    fn caps(version: FirmwareVersion) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::v0_1(FirmwareKind::SignalRgb, 12, 5);
        caps.apply_signalrgb_version(version);
        caps
    }

    #[test]
    fn current_firmware_uses_compact_levels_and_commit() {
        let plan = StreamPlan::from_capabilities(&caps(FirmwareVersion(69, 0, 2)), true);
        assert_eq!(plan.mode, StreamMode::Compact);
        assert!(plan.commit);
        assert!(plan.levels);
    }

    #[test]
    fn sixty_nine_zero_one_has_no_levels() {
        let plan = StreamPlan::from_capabilities(&caps(FirmwareVersion(69, 0, 1)), true);
        assert_eq!(plan.mode, StreamMode::Compact);
        assert!(plan.commit);
        assert!(!plan.levels);
    }

    #[test]
    fn old_firmware_falls_back_to_full_without_new_frames() {
        let plan = StreamPlan::from_capabilities(&caps(FirmwareVersion(68, 9, 9)), true);
        assert_eq!(plan.mode, StreamMode::Full);
        assert!(!plan.commit);
        assert!(!plan.levels);
        assert_eq!(plan.mode.led_count(), 130);
        assert_eq!(plan.mode.max_fps(), 10);
    }

    #[test]
    fn rejected_compact_falls_back_to_full() {
        let plan = StreamPlan::from_capabilities(&caps(FirmwareVersion(69, 0, 2)), false);
        assert_eq!(plan.mode, StreamMode::Full);
        assert!(!plan.commit);
    }
}
