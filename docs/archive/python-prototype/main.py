"""NUT108 驱动入口。

启动 pywebview 窗口，把 Api 挂到 window.pywebview.api 上供前端调用。
所有 raw HID 收发都经由 proto/ 下的单例，全局一把锁串行化。
"""

from __future__ import annotations

import sys
from pathlib import Path

import webview

from app.proto import srgb, via

WEB_DIR = Path(__file__).parent / "web"


class Api:
    """前端可调用的接口。方法名 = JS 侧 window.pywebview.api.<name>()。"""

    def __init__(self) -> None:
        self._streaming = False

    # ------------------------------------------------------------ 设备
    def device_info(self) -> dict:
        # TODO(P1): 打开 raw HID 并握手，返回真实状态
        return {
            "connected": False,
            "vid": f"{via.VID:04X}",
            "pid": f"{via.PID:04X}",
            "protocol": None,
            "leds": srgb.LOGICAL_LEDS,
            "compact": False,
            "link": None,
        }

    # ------------------------------------------------------------ 灯效
    def set_effect(self, mode: int) -> dict:
        # TODO(P2): VIA custom channel 3 / value 2
        return {"ok": False, "reason": "未实现"}

    def start_audio(self) -> dict:
        # TODO(P2): 启动 AudioEngine，先开 compact 再推流
        return {"ok": False, "reason": "未实现"}

    def stop_audio(self) -> dict:
        # TODO(P2)
        return {"ok": False, "reason": "未实现"}


def main() -> int:
    api = Api()
    webview.create_window(
        "NUT108",
        str(WEB_DIR / "index.html"),
        js_api=api,
        width=980,
        height=680,
        min_size=(860, 600),
    )
    webview.start()
    return 0


if __name__ == "__main__":
    sys.exit(main())
