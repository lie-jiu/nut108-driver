"""音频 → 21 频段 → 灯效引擎。

参数可在运行时热更新（UI 滑条），采集线程独立于 UI 线程。
参考实现见旧的 nut108-signalrgb/tools/nut108_stream.py 里的 eff_audio()。
"""

from __future__ import annotations

import threading


# 默认参数：与调好的版本一致
DEFAULT_PARAMS = {
    "gain": 1.0,      # 灵敏度：越大亮区越容易往右推
    "desat": 0.25,    # 高亮时去白程度，0 = 颜色始终饱和
    "fps": 30,
    "attack": 0.42,   # 参考电平上升速度（每帧插值比例）
    "ref_fall": 0.60, # 参考电平回落 dB/帧
}


class AudioEngine:
    """采集系统回环 → FFT → 21 段归一化 → 交给 callback 推灯。

    callback(bands: list[tuple[int, int, int]]) 必须是线程安全的：
    它会被采集线程调用，内部要拿 HID 锁。
    """

    def __init__(self, callback, device_name: str | None = None):
        self._callback = callback
        self._device_name = device_name
        self._params = dict(DEFAULT_PARAMS)
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        self._lock = threading.Lock()
        self.stats = {"packs_per_s": 0, "fps": 0, "bands": [0.0] * 21}

    # ------------------------------------------------------------ 参数
    def set_param(self, key: str, value) -> None:
        with self._lock:
            if key not in self._params:
                raise KeyError(key)
            self._params[key] = value

    @property
    def params(self) -> dict:
        with self._lock:
            return dict(self._params)

    # ------------------------------------------------------------ 生命周期
    def start(self) -> None:
        if self._thread and self._thread.is_alive():
            return
        self._stop.clear()
        self._thread = threading.Thread(target=self._run, name="audio-engine", daemon=True)
        self._thread.start()

    def stop(self, timeout: float = 2.0) -> None:
        self._stop.set()
        if self._thread:
            self._thread.join(timeout)
            self._thread = None

    @property
    def running(self) -> bool:
        return bool(self._thread and self._thread.is_alive())

    # ------------------------------------------------------------ 采集循环
    def _run(self) -> None:
        # TODO(P0): 从 tools/nut108_stream.py 的 eff_audio() 移植：
        #   1. soundcard 回环（默认跟随默认扬声器），blocksize 2048 = 23.4Hz 分辨率
        #   2. 55Hz–16kHz 对数 21 段，hanning 窗
        #   3. 全局参考电平取 85 分位，上升 attack、下落 ref_fall
        #   4. 3 点空间平滑 + 凹陷填补（min 邻段 * 0.9）
        #   5. 时间平滑 max(v, prev * 0.68)
        #   6. 位置固定色相 band_hue[k] = 0.62 * k / 20，饱和 0.97 - 0.70*desat*v
        raise NotImplementedError("AudioEngine._run 待移植")
