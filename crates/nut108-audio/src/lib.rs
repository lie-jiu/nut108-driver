//! v0.2 音频律动（M6 实现，不占 v0.1 关键路径）。
//!
//! 算法基准固定为固件 `eff_audio()`：48 kHz 立体声回环 → 混单声道 →
//! 2048 点对称 Hann 窗 → 55 Hz–16 kHz 对数 21 段 → 时间平滑。
//! 这里先固定「段数与包数」这两个会影响带宽的常量。

/// 分析段数（= compact 模式的锚点数）。
pub const BAND_COUNT: usize = 21;

/// FFT 块长。
pub const BLOCK_SIZE: usize = 2048;

/// compact 推流一帧的包数：21 灯 / 9 灯每包。
pub const COMPACT_PACKETS_PER_FRAME: usize = 3;

/// full 推流一帧的包数：130 灯 / 9 灯每包。
pub const FULL_PACKETS_PER_FRAME: usize = 15;

/// 默认帧率。
pub const DEFAULT_FPS: u8 = 30;

#[cfg(test)]
mod tests {
    use nut108_core::protocol::{KEY_LED_COUNT, MAX_LEDS_PER_PACKET};

    use super::*;

    #[test]
    fn packet_counts_follow_led_counts() {
        assert_eq!(
            COMPACT_PACKETS_PER_FRAME,
            BAND_COUNT.div_ceil(MAX_LEDS_PER_PACKET)
        );
        assert_eq!(
            FULL_PACKETS_PER_FRAME,
            (KEY_LED_COUNT as usize + BAND_COUNT).div_ceil(MAX_LEDS_PER_PACKET)
        );
    }

    #[test]
    fn budget_stays_under_160_packets_per_second() {
        let compact = COMPACT_PACKETS_PER_FRAME * DEFAULT_FPS as usize;
        assert_eq!(compact, 90);
        assert!(compact < 160);
        // full 只能 10 fps
        let full = FULL_PACKETS_PER_FRAME * 10;
        assert_eq!(full, 150);
        assert!(full < 160);
    }
}
