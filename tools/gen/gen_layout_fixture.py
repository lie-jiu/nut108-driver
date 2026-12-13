#!/usr/bin/env python3
"""生成 fixtures/layout/nut108-layout.json。

三份输入全部来自固定 commit 的上游，不入库；本脚本只用它们推导索引映射：

  1. nut108-via-v3.json    @ lie-jiu/nut108-via 6925aee（109 键 + 21 锚点的坐标与矩阵单元）
  2. nut108_keyboard.json  @ lie-jiu/nut108-signalrgb 2d28bf8（rgb_matrix.layout 230 项）
  3. signalrgb.c           @ 同上（signalrgb_led_map / signalrgb_key_anchor / key_rank / anchor_key_count）

用法：
  python tools/gen/gen_layout_fixture.py \
      --via nut108-via-v3.json \
      --led nut108_keyboard.json \
      --signalrgb signalrgb.c \
      --out fixtures/layout/nut108-layout.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path

MATRIX_ROWS = 7
MATRIX_COLS = 21
KEY_COUNT = 109
ANCHOR_COUNT = 21
LOGICAL_LED_COUNT = KEY_COUNT + ANCHOR_COUNT


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def parse_via_layout(path: Path) -> list[dict]:
    """把 VIA v3 的 KLE 风格 keymap 展开成键位列表。"""
    data = json.loads(path.read_text(encoding="utf-8"))
    rows = data["layouts"]["keymap"]
    keys: list[dict] = []
    y = 0.0
    for row in rows:
        x = 0.0
        w = 1.0
        h = 1.0
        for token in row:
            if isinstance(token, dict):
                x += token.get("x", 0)
                y += token.get("y", 0)
                w = token.get("w", w if "w" not in token else token["w"])
                h = token.get("h", h if "h" not in token else token["h"])
                if "w" in token:
                    w = token["w"]
                if "h" in token:
                    h = token["h"]
                continue
            head = token.split("\n")[0]
            r, c = (int(v) for v in head.split(","))
            keys.append(
                {
                    "row": r,
                    "col": c,
                    "x": round(x, 4),
                    "y": round(y, 4),
                    "w": round(w, 4),
                    "h": round(h, 4),
                    "variant": token,
                }
            )
            x += w
            w = 1.0
            h = 1.0
        y += 1.0
    return keys


def parse_led_layout(path: Path) -> list[dict]:
    data = json.loads(path.read_text(encoding="utf-8"))
    return data["rgb_matrix"]["layout"]


def parse_c_array(source: str, name: str, expect: int) -> list[int]:
    match = re.search(rf"{name}\[[^\]]*\]\s*=\s*\{{(.*?)\}}\s*;", source, re.S)
    if not match:
        raise SystemExit(f"表 {name} 未找到")
    values = [int(v) for v in re.findall(r"\d+", match.group(1))]
    if len(values) != expect:
        raise SystemExit(f"表 {name} 期望 {expect} 项，实际 {len(values)} 项")
    return values


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--via", required=True)
    ap.add_argument("--led", required=True)
    ap.add_argument("--signalrgb", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    via_path = Path(args.via)
    led_path = Path(args.led)
    src_path = Path(args.signalrgb)

    via_keys = parse_via_layout(via_path)
    led_layout = parse_led_layout(led_path)
    source = src_path.read_text(encoding="utf-8")
    led_map = parse_c_array(source, "signalrgb_led_map", LOGICAL_LED_COUNT)
    key_anchor = parse_c_array(source, "signalrgb_key_anchor", KEY_COUNT)
    # 从下往上亮的两张表直接取固件常量的真值。不要用 VIA 的 row/col 自己推：
    # 固件按物理灯坐标排序，KLE 里 78/80 两颗键的 row 与视觉顺序不一致，
    # 推导出来的 rank 会与固件差 2 颗（实测 2026-12-02）。
    anchor_key_count = parse_c_array(source, "signalrgb_anchor_key_count", ANCHOR_COUNT)
    key_rank = parse_c_array(source, "signalrgb_key_rank", KEY_COUNT)
    count_check = Counter(key_anchor)
    if any(count_check[a] != anchor_key_count[a] for a in range(ANCHOR_COUNT)):
        raise SystemExit("anchor_key_count 与 key_anchor 统计不一致")
    for a in range(ANCHOR_COUNT):
        ranks = sorted(key_rank[i] for i in range(KEY_COUNT) if key_anchor[i] == a)
        if ranks != list(range(anchor_key_count[a])):
            raise SystemExit(f"锚点 {a} 的 key_rank 不是 0..{anchor_key_count[a] - 1} 的排列")

    if len(led_layout) != 230:
        raise SystemExit(f"物理灯布局应为 230 项，实际 {len(led_layout)}")

    cell_of_physical = [tuple(item["matrix"]) for item in led_layout]
    cell_count = Counter(cell_of_physical)
    mirrored = {f"{r},{c}": n for (r, c), n in cell_count.items() if n > 1}

    # 1..109：按键灯；109..129：锚点灯
    key_leds = led_map[:KEY_COUNT]
    anchor_leds = led_map[KEY_COUNT:]

    real_keys: dict[tuple[int, int], dict] = {}
    fake_cells: list[tuple[int, int]] = []
    duplicates: list[str] = []
    for key in via_keys:
        cell = (key["row"], key["col"])
        if key["h"] <= 0.5:
            fake_cells.append(cell)
            continue
        if cell in real_keys:
            duplicates.append(f"{cell[0]},{cell[1]}")
            continue
        real_keys[cell] = key

    if len(fake_cells) != ANCHOR_COUNT:
        raise SystemExit(f"伪键（h=0.5）应为 {ANCHOR_COUNT} 个，实际 {len(fake_cells)}")
    if len(real_keys) != KEY_COUNT + 1:
        raise SystemExit(f"真实键位应为 {KEY_COUNT + 1} 个单元，实际 {len(real_keys)}")

    keys = []
    for logical, physical in enumerate(key_leds):
        cell = cell_of_physical[physical]
        if cell not in real_keys:
            raise SystemExit(f"逻辑灯 {logical} 指向的矩阵单元 {cell} 在 VIA 布局里找不到")
        key = real_keys[cell]
        keys.append(
            {
                "key_index": logical,
                "logical_led": logical,
                "physical_led": physical,
                "matrix_cell": cell[0] * MATRIX_COLS + cell[1],
                "row": cell[0],
                "col": cell[1],
                "x": key["x"],
                "y": key["y"],
                "w": key["w"],
                "h": key["h"],
            }
        )

    anchors = []
    for offset, physical in enumerate(anchor_leds):
        cell = cell_of_physical[physical]
        anchors.append(
            {
                "anchor_index": offset,
                "logical_led": KEY_COUNT + offset,
                "physical_led": physical,
                "matrix_cell": cell[0] * MATRIX_COLS + cell[1],
                "row": cell[0],
                "col": cell[1],
                "x": led_layout[physical]["x"],
                "y": led_layout[physical]["y"],
            }
        )

    used_cells = {k["matrix_cell"] for k in keys} | {a["matrix_cell"] for a in anchors}
    all_cells = set(range(MATRIX_ROWS * MATRIX_COLS))
    unused = sorted(all_cells - used_cells)

    orphan_physical = 10
    orphan_cell = cell_of_physical[orphan_physical]
    if orphan_physical in led_map:
        raise SystemExit("孤儿灯不应出现在 signalrgb_led_map 中")

    fixture = {
        "schema_version": 1,
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "device": {
            "vendor_id": 0x342D,
            "product_id": 0xE554,
            "product_name": "NUT108",
        },
        "sources": {
            "via": {"file": via_path.name, "sha256": sha256(via_path)},
            "led_layout": {"file": led_path.name, "sha256": sha256(led_path)},
            "signalrgb_c": {"file": src_path.name, "sha256": sha256(src_path)},
        },
        "invariants": {
            "matrix_cells": MATRIX_ROWS * MATRIX_COLS,
            "physical_leds": len(led_layout),
            "logical_leds": LOGICAL_LED_COUNT,
            "keys": KEY_COUNT,
            "anchors": ANCHOR_COUNT,
            "mirrored_cells": mirrored,
            "orphan_physical_led": {
                "physical_index": orphan_physical,
                "matrix_cell": orphan_cell[0] * MATRIX_COLS + orphan_cell[1],
            },
            "unused_matrix_cells": unused,
            "via_duplicate_cells": sorted(set(duplicates)),
            "anchor_row": sorted({a["row"] for a in anchors}),
        },
        "keys": keys,
        "anchors": anchors,
        "key_anchor": [
            {"key_index": i, "anchor_index": a} for i, a in enumerate(key_anchor)
        ],
        # 律动预览：主机展开必须与固件 signalrgb_expand_compact 完全一致。
        "anchor_key_count": anchor_key_count,
        "key_rank": key_rank,
    }

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(
        json.dumps(fixture, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(f"写入 {out_path}：{len(keys)} 键 / {len(anchors)} 锚点 / 未映射 {len(unused)} 格")


if __name__ == "__main__":
    main()
