//! v0.2 音频律动：回环采集、重采样、21 段分析与推流数据。
//!
//! 算法唯一基准是固件 `tools/nut108_stream.py::eff_audio()` 第六版（69.0.2）：
//! 48 kHz 单声道 → 2048 点 Hann FFT → 55 Hz–16 kHz 对数 21 段 →
//! tilt / 85 分位参考 / 空间平滑 / 时间平滑 / 平滑后桥接。
//! 帧序与命令见 `nut108-runtime::session::Session::write_stream_frame`。

pub mod analysis;
pub mod engine;
/// Linux 走 `parec` 子进程：PulseAudio / PipeWire 的 monitor source 回环。
#[cfg(target_os = "linux")]
pub mod pulse;
#[cfg(windows)]
pub mod wasapi;

pub use analysis::{Analyzer, AudioConfig, Frame, KEY_BAND, full_colors};
pub use engine::{Capture, Processor};
#[cfg(target_os = "linux")]
pub use pulse::AudioDeviceInfo;
#[cfg(windows)]
pub use wasapi::AudioDeviceInfo;

/// 分析采样率。
pub const SAMPLE_RATE: u32 = 48_000;
/// 分析段数（= compact 模式的锚点数）。
pub const BAND_COUNT: usize = 21;
/// FFT 块长。
pub const BLOCK_SIZE: usize = 2048;
/// 逻辑灯总数（109 键 + 21 锚点）。
pub const LOGICAL_LED_COUNT: usize = 130;
/// 按键灯数量。
pub const KEY_LED_COUNT: usize = 109;

/// compact 推流一帧的包数：21 灯 / 9 灯每包。
pub const COMPACT_PACKETS_PER_FRAME: usize = 3;
/// full 推流一帧的包数：130 灯 / 9 灯每包。
pub const FULL_PACKETS_PER_FRAME: usize = 15;
/// 默认帧率。
pub const DEFAULT_FPS: u8 = 30;

/// 音频侧错误。runtime 会把它映射成 `Error::Audio`。
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// 参数不可用。
    #[error("音频参数错误: {0}")]
    Config(String),
    /// 采集设备打不开、拔出或读失败。
    #[error("音频采集错误: {0}")]
    Capture(String),
    /// 指定设备不存在。
    #[error("未找到音频设备: {0}")]
    DeviceNotFound(String),
    /// 重采样失败。
    #[error("重采样错误: {0}")]
    Resample(String),
}

/// 便捷别名。
pub type Result<T, E = AudioError> = core::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_counts_follow_led_counts() {
        assert_eq!(COMPACT_PACKETS_PER_FRAME, BAND_COUNT.div_ceil(9));
        assert_eq!(FULL_PACKETS_PER_FRAME, LOGICAL_LED_COUNT.div_ceil(9));
    }

    #[test]
    fn compact_budget_is_90_packets_per_second() {
        let compact = COMPACT_PACKETS_PER_FRAME * DEFAULT_FPS as usize;
        assert_eq!(compact, 90);
        assert_eq!(FULL_PACKETS_PER_FRAME * 10, 150);
    }

    #[test]
    fn hop_is_1600_at_30_fps() {
        assert_eq!(AudioConfig::default().hop_size(), 1600);
    }

    #[test]
    fn default_config_passes_validation() {
        AudioConfig::default().validate().expect("默认参数应合法");
    }

    #[test]
    fn validation_rejects_out_of_range_parameters() {
        let base = AudioConfig::default();
        assert!(AudioConfig { fps: 31, ..base }.validate().is_err());
        assert!(
            AudioConfig {
                gain: f32::NAN,
                ..base
            }
            .validate()
            .is_err()
        );
        assert!(AudioConfig { desat: 1.5, ..base }.validate().is_err());
        assert!(
            AudioConfig {
                tilt_db: 40.0,
                ..base
            }
            .validate()
            .is_err()
        );
        assert!(
            AudioConfig {
                floor: -0.1,
                ..base
            }
            .validate()
            .is_err()
        );
        assert!(AudioConfig { peak: 3.0, ..base }.validate().is_err());
    }
}
