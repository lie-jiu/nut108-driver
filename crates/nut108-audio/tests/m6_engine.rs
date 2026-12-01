//! M6 门禁：固定 PCM 离线回放，对拍 Python/numpy 独立参考输出。

use std::path::PathBuf;

use nut108_audio::{AudioConfig, Processor};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Fixture {
    sample_rate: u32,
    channels: u16,
    pcm_file: String,
    pcm_samples: usize,
    config: ConfigJson,
    expected: Vec<ExpectedFrame>,
}

#[derive(Debug, Deserialize)]
struct ConfigJson {
    fps: u8,
    gain: f32,
    desat: f32,
    tilt_db: f32,
    floor: f32,
    peak: f32,
}

#[derive(Debug, Deserialize)]
struct ExpectedFrame {
    bands: Vec<f32>,
    levels: Vec<u8>,
    colors: Vec<[u8; 3]>,
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/audio")
}

#[test]
fn fixed_pcm_matches_python_reference() {
    let root = fixture_root();
    let fixture: Fixture =
        serde_json::from_slice(&std::fs::read(root.join("engine-vectors.json")).unwrap()).unwrap();
    let bytes = std::fs::read(root.join(&fixture.pcm_file)).unwrap();
    assert_eq!(bytes.len(), fixture.pcm_samples * 4);
    let samples: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect();

    let config = AudioConfig {
        fps: fixture.config.fps,
        gain: fixture.config.gain,
        desat: fixture.config.desat,
        tilt_db: fixture.config.tilt_db,
        floor: fixture.config.floor,
        peak: fixture.config.peak,
    };
    let mut processor =
        Processor::new(fixture.sample_rate, fixture.channels, config).expect("处理器创建失败");
    let mut actual = Vec::new();
    // 按 10 ms 块喂，模拟 WASAPI 小块到达；同时覆盖攒窗与 hop。
    let block = 480 * usize::from(fixture.channels);
    for chunk in samples.chunks(block) {
        actual.extend(processor.push_interleaved(chunk).expect("处理失败"));
    }

    assert_eq!(actual.len(), fixture.expected.len(), "帧数不一致");
    for (index, (got, want)) in actual.iter().zip(&fixture.expected).enumerate() {
        for band in 0..21 {
            let tolerance = 0.01 + 0.02 * want.bands[band].abs();
            assert!(
                (got.bands[band] - want.bands[band]).abs() <= tolerance,
                "第 {index} 帧 band {band}: {} vs {}",
                got.bands[band],
                want.bands[band]
            );
            assert!(
                got.levels[band].abs_diff(want.levels[band]) <= 1,
                "第 {index} 帧 level {band}: {} vs {}",
                got.levels[band],
                want.levels[band]
            );
            for channel in 0..3 {
                assert!(
                    got.colors[band][channel].abs_diff(want.colors[band][channel]) <= 1,
                    "第 {index} 帧 band {band} RGB[{channel}]: {} vs {}",
                    got.colors[band][channel],
                    want.colors[band][channel]
                );
            }
        }
    }
}

#[test]
fn forty_one_khz_is_resampled_without_panicking() {
    let mut processor = Processor::new(44_100, 2, AudioConfig::default()).unwrap();
    let samples = vec![0.05f32; 44_100 * 2];
    let frames = processor.push_interleaved(&samples).unwrap();
    assert!(!frames.is_empty(), "一秒 44.1 kHz 应产出分析帧");
    assert!(frames.iter().all(|frame| {
        frame
            .bands
            .iter()
            .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
    }));
}
