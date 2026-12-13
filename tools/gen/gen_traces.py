#!/usr/bin/env python3
"""生成 fixtures/traces/*.jsonl。

派生帧的来源只有两处，都可以逐字节复核：
  * 固件固件侧：lie-jiu/nut108-signalrgb @ 2d28bf8 的 signalrgb.c / signalrgb.h / docs/protocol.md
  * 官方前端：weikavnut108.hsgaming.cn 的 VIA 命令封装（见 docs/baseline/official-web-driver.md）

派生文件是 M0 的门禁数据；M1b 的真机抓包会新增文件，不改这里的期望值。
"""

from __future__ import annotations

import json
from pathlib import Path

OUT_DIR = Path(__file__).resolve().parent.parent.parent / "fixtures" / "traces"
REPORT_SIZE = 32
WRITE_SIZE = 33

META_COMMON = {
    "type": "meta",
    "schema_version": 1,
    "created_at": "2026-11-29T07:30:00Z",
    "device": {
        "vendor_id": 0x342D,
        "product_id": 0xE554,
        "usage_page": 0xFF60,
        "usage": 0x61,
        "interface": 1,
        "report_size": 32,
        "no_report_id": True,
    },
}


def tx_frame(payload: list[int]) -> list[int]:
    if len(payload) > REPORT_SIZE:
        raise ValueError(f"载荷 {len(payload)} 超过 32 字节")
    frame = [0] + payload
    return frame + [0] * (WRITE_SIZE - len(frame))


def response(cmd: int, **fields: int) -> list[int]:
    resp = [0] * REPORT_SIZE
    resp[0] = cmd
    for index, value in fields.items():
        resp[int(index.lstrip("b"))] = value
    return resp


def hexs(data: list[int]) -> str:
    return " ".join(f"{b:02x}" for b in data)


def frame(seq: int, payload: list[int], expect: list[int] | None, note: str, source: str) -> dict:
    item = {
        "type": "frame",
        "seq": seq,
        "dir": "tx",
        "cmd": payload[0] if payload else None,
        "hex": hexs(tx_frame(payload)),
        "expect_hex": hexs(expect) if expect is not None else None,
        "expect_source": source,
        "note": note,
    }
    return item


def write_jsonl(path: Path, meta: dict, frames: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = [json.dumps(meta, ensure_ascii=False)]
    lines += [json.dumps(f, ensure_ascii=False) for f in frames]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{path.name}: {len(frames)} 帧")


def signalrgb_probe() -> None:
    meta = dict(META_COMMON)
    meta.update(
        {
            "source": "firmware-derived",
            "firmware": {
                "kind": "signalrgb",
                "commit": "2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb",
                "srgb_protocol": "1.0.6",
                "firmware_type": 2,
                "logical_leds": 130,
                "key_leds": 109,
                "anchor_leds": 21,
            },
            "derivation": "firmware/src/signalrgb/signalrgb.c + docs/protocol.md",
            "notes": "派生帧，未经真机验证；响应字节取自固件 switch 分支",
        }
    )

    frames = [
        frame(1, [0x21], response(0x21, b1=0, b2=0, b3=0), "GET_QMK_VERSION（厂商 0x21 冲突点）", "firmware"),
        frame(2, [0x22], response(0x22, b1=1, b2=0, b3=6), "GET_PROTOCOL_VERSION → 1.0.6", "firmware"),
        frame(3, [0x23], response(0x23, b1=0, b2=0, b3=0), "GET_UNIQUE_IDENTIFIER", "firmware"),
        frame(4, [0x27], response(0x27, b1=130), "GET_TOTAL_LEDS（非 compact，逻辑灯 130）", "firmware"),
        frame(5, [0x28], response(0x28, b1=2), "GET_FIRMWARE_TYPE → 2（VIA 风格）", "firmware"),
        frame(6, [0x25], response(0x25), "SET_SIGNALRGB_MODE_ENABLE", "firmware"),
        frame(7, [0x29, 1], response(0x29), "SET_SIGNALRGB_COMPACT on", "firmware"),
        frame(8, [0x27], response(0x27, b1=21), "GET_TOTAL_LEDS（compact，锚点 21）", "firmware"),
        # 推流：成功无响应
        no_response(
            9,
            [0x24, 0, 9] + [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0, 0, 255, 255, 255, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0],
            "STREAM_RGB_DATA 全量 9 灯，成功无响应",
        ),
        frame(10, [0x24, 0, 10] + [0] * 29, response(0x24, b1=254), "error-case: 单包 10 灯 → 254", "firmware"),
        frame(11, [0x24, 125, 9] + [0] * 29, response(0x24, b1=253), "error-case: 125+9 越界 → 253", "firmware"),
        no_response(12, [0x24, 121, 9] + [1, 2, 3] * 9, "边界：121+9=130，恰好合法，无响应"),
        frame(13, [0x29, 0], response(0x29), "SET_SIGNALRGB_COMPACT off", "firmware"),
        frame(14, [0x26], response(0x26), "SET_SIGNALRGB_MODE_DISABLE（固件 reload eeprom）", "firmware"),
    ]
    write_jsonl(OUT_DIR / "signalrgb-probe.jsonl", meta, frames)


def no_response(seq: int, payload: list[int], note: str) -> dict:
    item = frame(seq, payload, None, note, "firmware")
    item["expect_status"] = "no-response"
    return item


def via_baseline() -> None:
    meta = dict(META_COMMON)
    meta.update(
        {
            "source": "official-webhid-derived",
            "firmware": {
                "kind": "signalrgb",
                "via_protocol": 12,
                "layers": 5,
                "macro_count": 16,
                "macro_capacity": 1380,
                "note": "2026-11-29 实机测得（docs/baseline/m1b-results.md）；原厂固件待另测",
            },
            "derivation": "docs/baseline/official-web-driver.md §3（命令矩阵）",
            "notes": "骨架帧：字节布局确定，期望响应待 M1b 实测；expect_source 为 null 表示未测定",
        }
    )

    pending = [
        ([0x01], "GET_PROTOCOL_VERSION（VIA，期望大端版本号）"),
        ([0x11], "GET_LAYER_COUNT（>5 时进入只读保护）"),
        ([0x0C], "MACRO_GET_COUNT"),
        ([0x0D], "MACRO_GET_BUFFER_SIZE（u16 大端）"),
        ([0x08, 0x00, 0x01], "CUSTOM_GET 休眠时间"),
        ([0x07, 0x00, 0x01, 0x05], "CUSTOM_SET 休眠时间（值仅为示例）"),
        ([0x08, 0x00, 0x03, 0x00, 0x05, 0x06], "CUSTOM_GET 单键 HS（row 5 col 6）"),
        ([0x07, 0x00, 0x03, 0x00, 0x05, 0x06, 0x00, 0xff], "CUSTOM_SET 单键 HS"),
        ([0x07, 0x00, 0x02, 0x00], "CUSTOM_SET 保存 RGB record"),
        ([0x08, 0x03, 0x01], "CUSTOM_GET 灯效亮度"),
        ([0x07, 0x03, 0x02, 0x1a], "CUSTOM_SET 效果编号（值仅为示例）"),
        ([0x09, 0x03], "CUSTOM_SAVE channel 3"),
        ([0x12, 0x00, 0x00, 0x1c], "DYNAMIC_KEYMAP_GET_BUFFER 前 28 字节"),
        ([0x13, 0x00, 0x00, 0x02, 0x00, 0x04], "DYNAMIC_KEYMAP_SET_BUFFER 一个 keycode"),
        (
            [0x0F, 0x05, 0x63, 0x01, 0xFF],
            "MACRO_SET_BUFFER 结束哨兵（cap=1380 → offset 1379 = 0x0563）",
        ),
    ]

    frames = []
    seq = 1
    for payload, note in pending:
        frames.append(
            {
                "type": "frame",
                "seq": seq,
                "dir": "tx",
                "cmd": payload[0],
                "hex": hexs(tx_frame(payload)),
                "expect_hex": None,
                "expect_source": None,
                "expect_status": "pending-measurement",
                "note": note,
            }
        )
        seq += 1

    write_jsonl(OUT_DIR / "via-baseline.jsonl", meta, frames)


def main() -> None:
    signalrgb_probe()
    via_baseline()


if __name__ == "__main__":
    main()
