//! 21 段频谱分析：与固件 `tools/nut108_stream.py::eff_audio()` 第六版对齐。
//!
//! 处理顺序不能改：倾斜后的谱取 85 分位参考 → 归一化 → 空间平滑 →
//! 时间平滑 `max(new, old × 0.68)` → **平滑后再桥接** → 配色/电平。

use std::ops::Range;

use realfft::RealFftPlanner;
use realfft::num_complex::Complex;
use serde::{Deserialize, Serialize};

use crate::{BAND_COUNT, BLOCK_SIZE, DEFAULT_FPS};

/// 绝对噪声门。
pub const FLOOR_DB: f32 = -78.0;
/// 参考电平上升插值比例。
pub const REF_ATTACK: f32 = 0.42;
/// 参考电平每帧最多回落多少 dB。
pub const REF_FALL_DB: f32 = 0.60;
/// 参考电平分位。
pub const REF_PERCENTILE: f32 = 85.0;
/// 时间平滑衰减。
pub const TIME_DECAY: f32 = 0.68;

/// 谐动参数。默认值与固件 69.0.2 的调参一致。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioConfig {
    /// 目标帧率；决定 FFT hop（48 kHz / 30 = 1600）。
    pub fps: u8,
    /// 灵敏度：动态跨度 = `20 × gain` dB。
    pub gain: f32,
    /// 去白程度。
    pub desat: f32,
    /// 低频 shelf 补偿 dB。
    pub tilt_db: f32,
    /// 无能量段的亮度下限。
    pub floor: f32,
    /// 全局亮度缩放；不改变柱子高度。
    pub peak: f32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            fps: DEFAULT_FPS,
            gain: 0.6,
            desat: 0.25,
            tilt_db: 16.0,
            floor: 0.0,
            peak: 1.0,
        }
    }
}

impl AudioConfig {
    /// 分析 hop：48 kHz 下 30 fps = 1600 帧。
    #[must_use]
    pub fn hop_size(self) -> usize {
        crate::SAMPLE_RATE as usize / usize::from(self.fps.max(1))
    }

    /// 校验 CLI 与 GUI 共用的调参范围。
    ///
    /// 范围放宽到算法能稳定工作的边界，默认值仍取固件第六版调参；
    /// GUI 滑条和 CLI 参数都走这里，避免「界面能设、命令行拒绝」的分叉。
    pub fn validate(self) -> crate::Result<()> {
        let finite = |value: f32| value.is_finite();
        if !(1..=30).contains(&self.fps) {
            return Err(crate::AudioError::Config(format!(
                "fps 必须在 1..=30，收到 {}",
                self.fps
            )));
        }
        if !finite(self.gain) || !(0.0..=3.0).contains(&self.gain) {
            return Err(crate::AudioError::Config("gain 必须在 0..=3".into()));
        }
        if !finite(self.desat) || !(0.0..=1.0).contains(&self.desat) {
            return Err(crate::AudioError::Config("desat 必须在 0..=1".into()));
        }
        if !finite(self.tilt_db) || !(-30.0..=30.0).contains(&self.tilt_db) {
            return Err(crate::AudioError::Config("tilt 必须在 -30..=30 dB".into()));
        }
        if !finite(self.floor) || !(0.0..=1.0).contains(&self.floor) {
            return Err(crate::AudioError::Config("floor 必须在 0..=1".into()));
        }
        if !finite(self.peak) || !(0.0..=2.0).contains(&self.peak) {
            return Err(crate::AudioError::Config("peak 必须在 0..=2".into()));
        }
        Ok(())
    }
}

/// 一帧分析结果。颜色只含 21 个锚点；full 模式由 [`full_colors`] 铺开。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// 21 段归一化电平 0..=1，已做时间平滑与桥接。
    pub bands: [f32; BAND_COUNT],
    /// 21 段 0–255 电平，直接发 `0x2B`。
    pub levels: [u8; BAND_COUNT],
    /// 21 颗锚点的 RGB。
    pub colors: [[u8; 3]; BAND_COUNT],
}

/// 主键区 109 颗灯对应的频段（与固件 `KEY_BAND` / `signalrgb_key_anchor` 同源）。
pub const KEY_BAND: [usize; 109] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 0, 1, 2, 3, 4, 5, 6, 7,
    8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
    14, 15, 16, 17, 18, 19, 20, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 17, 18, 19, 1, 0, 1, 2,
    3, 4, 5, 6, 7, 8, 9, 10, 11, 15, 17, 18, 19, 20, 0, 1, 2, 5, 9, 10, 11, 13, 14, 15, 16, 17, 19,
];

/// 把 21 个锚点颜色铺到 130 颗逻辑灯（109 键 + 21 侧灯）。
#[must_use]
pub fn full_colors(frame: &Frame) -> Vec<[u8; 3]> {
    let mut colors = Vec::with_capacity(crate::LOGICAL_LED_COUNT);
    colors.extend(KEY_BAND.iter().map(|band| frame.colors[*band]));
    colors.extend(frame.colors);
    colors
}

/// 有状态的 21 段分析器。
pub struct Analyzer {
    config: AudioConfig,
    hop_size: usize,
    pending: Vec<f32>,
    window: Vec<f32>,
    window_rms: f32,
    bins: Vec<Range<usize>>,
    tilt: [f32; BAND_COUNT],
    fft: std::sync::Arc<dyn realfft::RealToComplex<f32>>,
    fft_input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    ref_db: f32,
    smoothed: [f32; BAND_COUNT],
}

impl std::fmt::Debug for Analyzer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Analyzer")
            .field("config", &self.config)
            .field("hop_size", &self.hop_size)
            .field("ref_db", &self.ref_db)
            .finish_non_exhaustive()
    }
}

impl Analyzer {
    /// 新建分析器。
    #[must_use]
    pub fn new(config: AudioConfig) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(BLOCK_SIZE);
        let spectrum = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();
        let window: Vec<f32> = (0..BLOCK_SIZE)
            .map(|index| {
                0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / (BLOCK_SIZE - 1) as f32).cos()
            })
            .collect();
        let window_rms = window.iter().map(|value| value * value).sum::<f32>().sqrt();
        let bins = band_bins();
        let tilt = tilt_curve(config.tilt_db);
        Self {
            config,
            hop_size: config.hop_size().max(1),
            pending: Vec::with_capacity(BLOCK_SIZE * 2),
            window,
            window_rms,
            bins,
            tilt,
            fft,
            fft_input: vec![0.0; BLOCK_SIZE],
            spectrum,
            scratch,
            ref_db: FLOOR_DB,
            smoothed: [0.0; BAND_COUNT],
        }
    }

    /// 参数。
    #[must_use]
    pub const fn config(&self) -> AudioConfig {
        self.config
    }

    /// 送 48 kHz 单声道样本，返回本次凑满 hop 的所有帧。
    pub fn push_mono(&mut self, mono: &[f32]) -> Vec<Frame> {
        self.pending.extend_from_slice(mono);
        let mut frames = Vec::new();
        while self.pending.len() >= BLOCK_SIZE {
            self.fft_input.copy_from_slice(&self.pending[..BLOCK_SIZE]);
            frames.push(self.analyze_block());
            self.pending.drain(..self.hop_size);
        }
        frames
    }

    fn analyze_block(&mut self) -> Frame {
        for (sample, window) in self.fft_input.iter_mut().zip(&self.window) {
            *sample *= window;
        }
        self.fft
            .process_with_scratch(&mut self.fft_input, &mut self.spectrum, &mut self.scratch)
            .expect("FFT 缓冲区由 realfft 自己分配，长度固定");

        let mut db = [0.0f32; BAND_COUNT];
        for (band, range) in self.bins.iter().enumerate() {
            if range.is_empty() {
                db[band] = 20.0 * 1e-9f32.log10();
                continue;
            }
            let mean = range
                .clone()
                .map(|bin| {
                    let value = self.spectrum[bin].norm() / self.window_rms * 2.0;
                    value * value
                })
                .sum::<f32>()
                / range.len() as f32;
            db[band] = 20.0 * (mean.sqrt() + 1e-9).log10();
        }

        let tilted: [f32; BAND_COUNT] = std::array::from_fn(|band| db[band] - self.tilt[band]);
        let frame_ref = percentile(&tilted, REF_PERCENTILE);
        if frame_ref > self.ref_db {
            self.ref_db += (frame_ref - self.ref_db) * REF_ATTACK;
        } else {
            self.ref_db = frame_ref.max(self.ref_db - REF_FALL_DB);
        }
        self.ref_db = self.ref_db.max(FLOOR_DB);

        let range_db = 20.0 * self.config.gain.max(0.2);
        let mut values = [0.0f32; BAND_COUNT];
        for band in 0..BAND_COUNT {
            let raw = (tilted[band] - self.ref_db + range_db) / range_db;
            values[band] = if db[band] < FLOOR_DB {
                0.0
            } else {
                raw.clamp(0.0, 1.0)
            };
        }

        // 空间平滑 0.25/0.5/0.25，然后凹陷填补。
        let mut spatial = [0.0f32; BAND_COUNT];
        for band in 0..BAND_COUNT {
            let left = values[band.saturating_sub(1)];
            let right = values[(band + 1).min(BAND_COUNT - 1)];
            spatial[band] = 0.25 * left + 0.5 * values[band] + 0.25 * right;
        }
        for band in 0..BAND_COUNT {
            let left = spatial[band.saturating_sub(1)];
            let right = spatial[(band + 1).min(BAND_COUNT - 1)];
            spatial[band] = spatial[band].max(left.min(right) * 0.9);
        }

        // 快起慢落。
        for band in 0..BAND_COUNT {
            self.smoothed[band] = spatial[band].max(self.smoothed[band] * TIME_DECAY);
        }
        // 平滑后再桥接：修复快退时「衰减尾巴-真空-新峰」。
        let before = self.smoothed;
        for band in 0..BAND_COUNT {
            let left = before[band.saturating_sub(1)];
            let right = before[(band + 1).min(BAND_COUNT - 1)];
            self.smoothed[band] = self.smoothed[band].max(left.min(right) * 0.85);
        }

        let mut colors = [[0u8; 3]; BAND_COUNT];
        let mut levels = [0u8; BAND_COUNT];
        for band in 0..BAND_COUNT {
            let value = self.smoothed[band];
            let hue = 0.62 * band as f32 / (BAND_COUNT - 1) as f32;
            let saturation = 0.97 - 0.70 * self.config.desat * value;
            let brightness = (self.config.floor + (1.0 - self.config.floor) * value.powf(0.8))
                * self.config.peak;
            colors[band] = hsv_to_rgb(hue, saturation, brightness);
            levels[band] = (value * 255.0).round().clamp(0.0, 255.0) as u8;
        }

        Frame {
            bands: self.smoothed,
            levels,
            colors,
        }
    }
}

/// 55 Hz–16 kHz 的 21 段对数频段，返回每个频段的 FFT bin 区间。
fn band_bins() -> Vec<Range<usize>> {
    let bin_hz = crate::SAMPLE_RATE as f32 / BLOCK_SIZE as f32;
    let ratio = (16_000.0f32 / 55.0).powf(1.0 / BAND_COUNT as f32);
    (0..BAND_COUNT)
        .map(|band| {
            let low = 55.0 * ratio.powi(band as i32);
            let high = 55.0 * ratio.powi(band as i32 + 1);
            let start = (low / bin_hz).ceil() as usize;
            let end = (high / bin_hz).ceil() as usize;
            start.min(BLOCK_SIZE / 2 + 1)..end.min(BLOCK_SIZE / 2 + 1).max(start)
        })
        .collect()
}

fn tilt_curve(tilt_db: f32) -> [f32; BAND_COUNT] {
    std::array::from_fn(|band| {
        if band <= 6 {
            tilt_db
        } else {
            (tilt_db * (12.0 - band as f32) / 6.0).max(0.0)
        }
    })
}

fn percentile(values: &[f32; BAND_COUNT], percent: f32) -> f32 {
    let mut sorted = *values;
    sorted.sort_by(f32::total_cmp);
    let rank = (BAND_COUNT - 1) as f32 * percent / 100.0;
    let low = rank.floor() as usize;
    let high = rank.ceil() as usize;
    if low == high {
        sorted[low]
    } else {
        sorted[low] + (sorted[high] - sorted[low]) * (rank - low as f32)
    }
}

/// Python `colorsys.hsv_to_rgb` 的等价实现，最后截断到 0–255。
#[must_use]
pub fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let hue = hue.rem_euclid(1.0);
    let saturation = saturation.clamp(0.0, 1.0);
    let value = value.clamp(0.0, 1.0);
    let sector = hue * 6.0;
    let index = sector.floor() as i32;
    let fraction = sector - index as f32;
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - saturation * fraction);
    let t = value * (1.0 - saturation * (1.0 - fraction));
    let (red, green, blue) = match index.rem_euclid(6) {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    [
        (red * 255.0) as u8,
        (green * 255.0) as u8,
        (blue * 255.0) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_band_covers_every_anchor_and_has_109_entries() {
        assert_eq!(KEY_BAND.len(), crate::KEY_LED_COUNT);
        let mut seen = [false; BAND_COUNT];
        for band in KEY_BAND {
            assert!(band < BAND_COUNT);
            seen[band] = true;
        }
        assert!(seen.iter().all(|hit| *hit), "每个频段至少有一颗键");
    }

    #[test]
    fn full_colors_is_109_keys_plus_21_anchors() {
        let frame = Frame {
            bands: [0.0; BAND_COUNT],
            levels: [0; BAND_COUNT],
            colors: std::array::from_fn(|band| [band as u8, 0, 0]),
        };
        let colors = full_colors(&frame);
        assert_eq!(colors.len(), crate::LOGICAL_LED_COUNT);
        assert_eq!(colors[0], [1, 0, 0]);
        assert_eq!(colors[crate::KEY_LED_COUNT], [0, 0, 0]);
    }

    #[test]
    fn hsv_matches_python_colorsys_reference() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(hsv_to_rgb(1.0 / 3.0, 1.0, 1.0), [0, 255, 0]);
        assert_eq!(hsv_to_rgb(2.0 / 3.0, 1.0, 1.0), [0, 0, 255]);
        assert_eq!(hsv_to_rgb(0.62, 0.79, 1.0), [53, 109, 255]);
    }

    #[test]
    fn percentile_interpolates_like_numpy() {
        let values: [f32; BAND_COUNT] = std::array::from_fn(|index| index as f32);
        assert_eq!(percentile(&values, 85.0), 17.0);
        assert!((percentile(&values, 7.5) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn analyzer_emits_one_frame_per_hop_after_the_first_window() {
        let mut analyzer = Analyzer::new(AudioConfig::default());
        assert!(analyzer.push_mono(&vec![0.0; BLOCK_SIZE - 1]).is_empty());
        assert_eq!(analyzer.push_mono(&[0.0]).len(), 1);
        assert_eq!(analyzer.push_mono(&vec![0.0; 1600]).len(), 1);
    }

    #[test]
    fn silence_is_dark_and_hits_the_floor() {
        let mut analyzer = Analyzer::new(AudioConfig::default());
        let frames = analyzer.push_mono(&vec![0.0; BLOCK_SIZE]);
        assert_eq!(frames.len(), 1);
        assert!(frames[0].bands.iter().all(|value| *value == 0.0));
        assert_eq!(frames[0].levels, [0; BAND_COUNT]);
        assert!(frames[0].colors.iter().all(|color| *color == [0, 0, 0]));
    }
}
