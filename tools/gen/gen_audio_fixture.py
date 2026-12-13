#!/usr/bin/env python3
"""生成 M6 音频 fixture：固定 PCM + 独立 numpy 参考输出。

fixture 的期望值不是 Rust 运行时生成的，而是按固件 docs/audio.md 第六版
在 Python 里独立实现后写入 JSON；Rust 测试只读文件。
"""
import colorsys
import json
import math
from pathlib import Path

import numpy as np

SR = 48_000
BLOCK = 2048
HOP = 1600
BANDS = 21
N = 5600
TILT = 16.0
GAIN = 0.6
DESAT = 0.25
PEAK = 1.0
FLOOR = 0.0
FLOOR_DB = -78.0
ATTACK = 0.42
REF_FALL = 0.60
REF_PCT = 85


def synth() -> np.ndarray:
    t = np.arange(N, dtype=np.float64) / SR
    signal = np.zeros(N, dtype=np.float64)
    ratio = (16_000.0 / 55.0) ** (1.0 / BANDS)
    for k in range(BANDS):
        freq = 55.0 * ratio ** (k + 0.5)
        env = 0.012 + 0.055 * (0.5 + 0.5 * np.sin(2 * np.pi * (0.8 + 0.11 * k) * t + 0.7 * k))
        signal += env * np.sin(2 * np.pi * freq * t + 0.37 * k)
    for onset in (0.005, 0.045):
        dt = t - onset
        kick = np.where(dt >= 0, np.exp(-dt * 28.0) * np.sin(2 * np.pi * 52.0 * dt), 0.0)
        signal += 0.35 * kick
    # 一次高频镲片瞬态，覆盖时间平滑后的桥接路径
    hat = np.where(t >= 0.030, np.exp(-(t - 0.030) * 55.0), 0.0)
    signal += 0.10 * hat * np.sin(2 * np.pi * 11_000.0 * t)
    signal /= max(1.0, float(np.max(np.abs(signal))) / 0.82)
    return signal.astype(np.float32)


def tilt_curve() -> np.ndarray:
    return np.array(
        [TILT if k <= 6 else max(0.0, TILT * (12 - k) / 6.0) for k in range(BANDS)]
    )


def analyze(samples: np.ndarray):
    freqs = np.fft.rfftfreq(BLOCK, 1 / SR)
    win = np.hanning(BLOCK)
    win_rms = float(np.sqrt((win**2).sum()))
    ratio = (16_000.0 / 55.0) ** (1.0 / BANDS)
    edges = np.array([55.0 * ratio**k for k in range(BANDS + 1)])
    idx = [np.where((freqs >= edges[k]) & (freqs < edges[k + 1]))[0] for k in range(BANDS)]
    cut = tilt_curve()
    ref_db = FLOOR_DB
    smoothed = np.zeros(BANDS)
    expected = []
    offset = 0
    while offset + BLOCK <= len(samples):
        block = samples[offset : offset + BLOCK].astype(np.float64)
        spec = np.abs(np.fft.rfft(block * win)) / win_rms * 2.0
        rms = np.array(
            [float(np.sqrt((spec[ix] ** 2).mean())) if len(ix) else 0.0 for ix in idx]
        )
        db = 20.0 * np.log10(rms + 1e-9)
        frame_ref = float(np.percentile(db - cut, REF_PCT))
        if frame_ref > ref_db:
            ref_db += (frame_ref - ref_db) * ATTACK
        else:
            ref_db = max(frame_ref, ref_db - REF_FALL)
        ref_db = max(ref_db, FLOOR_DB)
        range_db = 20.0 * max(GAIN, 0.2)
        v = np.clip((db - cut - ref_db + range_db) / range_db, 0.0, 1.0)
        v[db < FLOOR_DB] = 0.0
        vp = np.pad(v, 1, mode="edge")
        v = 0.25 * vp[:-2] + 0.5 * vp[1:-1] + 0.25 * vp[2:]
        vp = np.pad(v, 1, mode="edge")
        v = np.maximum(v, np.minimum(vp[:-2], vp[2:]) * 0.9)
        smoothed = np.maximum(v, smoothed * 0.68)
        vp = np.pad(smoothed, 1, mode="edge")
        smoothed = np.maximum(smoothed, np.minimum(vp[:-2], vp[2:]) * 0.85)

        colors = []
        for k in range(BANDS):
            vv = float(smoothed[k])
            lv = (FLOOR + (1.0 - FLOOR) * vv**0.8) * PEAK
            r, g, b = colorsys.hsv_to_rgb(
                0.62 * k / (BANDS - 1), 0.97 - 0.70 * DESAT * vv, lv
            )
            colors.append([int(r * 255), int(g * 255), int(b * 255)])
        expected.append(
            {
                "bands": [float(x) for x in smoothed],
                "levels": [int(round(float(x) * 255)) for x in smoothed],
                "colors": colors,
            }
        )
        offset += HOP
    return expected


def main():
    mono = synth()
    stereo = np.repeat(mono[:, None], 2, axis=1).reshape(-1)
    out = {
        "schema": "nut108.audio-fixture/1",
        "source": "docs/audio.md 第六版 + tools/gen/gen_audio_fixture.py（numpy 独立实现）",
        "sample_rate": SR,
        "channels": 2,
        "pcm_file": "engine-vectors.f32le",
        "pcm_samples": int(stereo.size),
        "config": {
            "fps": 30,
            "gain": GAIN,
            "desat": DESAT,
            "tilt_db": TILT,
            "floor": FLOOR,
            "peak": PEAK,
        },
        "expected": analyze(mono),
    }
    root = Path(__file__).resolve().parents[2] / "fixtures" / "audio"
    root.mkdir(parents=True, exist_ok=True)
    (root / "engine-vectors.f32le").write_bytes(stereo.astype("<f4").tobytes())
    path = root / "engine-vectors.json"
    path.write_text(
        json.dumps(out, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"wrote {path} ({path.stat().st_size} bytes, {len(out['expected'])} frames)")


if __name__ == "__main__":
    main()
