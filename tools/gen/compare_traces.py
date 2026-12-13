#!/usr/bin/env python3
"""逐字节对拍两份 trace：hidapi 侧 vs 官方 WebHID 侧。

用法：
  python tools/gen/compare_traces.py fixtures/traces/webhid-m1b.jsonl hidapi-m1b.jsonl

比对方式：把「tx 帧 + 紧随其后的 rx 帧」配成一个事务，按事务键对齐：

  * 普通命令 → 键是 `cmd`；
  * `0x12`/`0x13`（带偏移的缓冲命令）→ 键是 `cmd + 偏移`。

这样两侧的握手次数、读取顺序不同也不影响判定：真正要比的是**同一事务的字节**。
任何长度或字节差异都会指出第一个不同的字节位置。

退出码：0 一致，1 有差异，2 输入不可用。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

OFFSET_COMMANDS = {0x12, 0x13}


def load_frames(path: Path) -> list[dict]:
    frames: list[dict] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        item = json.loads(line)
        if item.get("type") == "frame":
            frames.append(item)
    return frames


def transactions(frames: list[dict]) -> dict[tuple, dict]:
    """tx（+ 可选 rx）→ 以事务键索引。"""
    result: dict[tuple, dict] = {}
    pending: dict | None = None
    for frame in frames:
        if frame["dir"] == "tx":
            pending = frame
            key = make_key(frame)
            result.setdefault(key, {"tx": frame, "rx": None})
            continue
        if frame["dir"] == "rx" and pending is not None:
            key = make_key(pending)
            entry = result.setdefault(key, {"tx": pending, "rx": None})
            if entry["rx"] is None:
                entry["rx"] = frame
            pending = None
    return result


def make_key(frame: dict) -> tuple:
    cmd = frame["cmd"]
    if cmd in OFFSET_COMMANDS:
        parts = frame["hex"].split()
        # hex[0] 是 report id，hex[1] 是命令号，偏移在 [2]/[3]
        offset = (int(parts[2], 16) << 8) | int(parts[3], 16) if len(parts) > 4 else -1
        return (cmd, offset)
    return (cmd,)


def diff_hex(left: str, right: str) -> str | None:
    a, b = left.split(), right.split()
    if len(a) != len(b):
        return f"长度不同（{len(a)} vs {len(b)}）"
    for index, (x, y) in enumerate(zip(a, b)):
        if x != y:
            return f"第 {index} 字节不同（{x} vs {y}）"
    return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("official", help="官方 WebHID 抓包")
    parser.add_argument("native", help="hidapi 抓包")
    parser.add_argument(
        "--ignore-cmd",
        type=lambda value: int(value, 0),
        action="append",
        default=[],
        help="跳过某命令（例如官方页面独有的 0x21 开关）",
    )
    args = parser.parse_args()

    official_path, native_path = Path(args.official), Path(args.native)
    for path in (official_path, native_path):
        if not path.exists():
            print(f"找不到 {path}", file=sys.stderr)
            return 2

    ignore = set(args.ignore_cmd)
    official = {
        key: value for key, value in transactions(load_frames(official_path)).items() if key[0] not in ignore
    }
    native = {
        key: value for key, value in transactions(load_frames(native_path)).items() if key[0] not in ignore
    }

    if not official or not native:
        print("至少一侧没有事务", file=sys.stderr)
        return 2

    failures = 0
    for key in sorted(official, key=lambda item: (item[0], item[1] if len(item) > 1 else 0)):
        label = f"cmd=0x{key[0]:02X}" + (f" offset={key[1]}" if len(key) > 1 else "")
        if key not in native:
            print(f"[缺失] {label}：native 侧没有该事务")
            failures += 1
            continue

        left, right = official[key], native[key]
        problems = []
        tx_problem = diff_hex(left["tx"]["hex"], right["tx"]["hex"])
        if tx_problem:
            problems.append(f"tx {tx_problem}")
        if left["rx"] and right["rx"]:
            rx_problem = diff_hex(left["rx"]["hex"], right["rx"]["hex"])
            if rx_problem:
                problems.append(f"rx {rx_problem}")
        elif bool(left["rx"]) != bool(right["rx"]):
            problems.append("一侧有响应、另一侧没有（或超时）")

        if problems:
            failures += 1
            print(f"[差异] {label}：" + "；".join(problems))
            print(f"       官方 tx {left['tx']['hex']}")
            print(f"       native tx {right['tx']['hex']}")
            if left["rx"] or right["rx"]:
                print(f"       官方 rx {left['rx']['hex'] if left['rx'] else '(无)'}")
                print(f"       native rx {right['rx']['hex'] if right['rx'] else '(无)'}")
        else:
            print(f"[一致] {label}")

    only_native = sorted(set(native) - set(official))
    if only_native:
        by_cmd: dict[int, int] = {}
        for key in only_native:
            by_cmd[key[0]] = by_cmd.get(key[0], 0) + 1
        summary = "、".join(f"0x{cmd:02X}×{count}" for cmd, count in sorted(by_cmd.items()))
        print(f"[额外] native 侧多出 {len(only_native)} 个事务（{summary}，官方抓包未覆盖，不算差异）")

    print()
    if failures:
        print(f"结论：{failures} 个事务存在差异")
        return 1
    print(f"结论：{len(official)} 个事务逐字节一致")
    return 0


if __name__ == "__main__":
    sys.exit(main())
