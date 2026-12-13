#!/usr/bin/env python3
"""从固定 commit 的 QMK `quantum/keycodes.h` 生成基础键码表。

用法：
  python tools/gen/gen_keycode_table.py --header keycodes.h --out crates/nut108-core/src/keycode_table.rs

只取 `0x0004..=0x00E7` 这个「基础键码 / 修饰键」区间，同一数值保留**首次出现**的规范名
（QMK 里 `KC_EQL = KC_EQUAL` 这类别名不是十六进制赋值，天然被跳过）。
"""

from __future__ import annotations

import argparse
import hashlib
import re
from pathlib import Path

QMK_COMMIT = "6ed61c65dd66cdbb450a4920a69bae193ec73f15"
LOW = 0x0004
HIGH = 0x00E7
# 扩展区间：magic / lighting / quantum。这些键码在真实键盘上大量出现（例如
# QK_UNDERGLOW_MODE_NEXT = 0x7821），不解析就只能显示成 0x7821。
EXT_LOW = 0x7000
EXT_HIGH = 0x7DFF


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--header", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    header = Path(args.header)
    text = header.read_text(encoding="utf-8")
    digest = hashlib.sha256(header.read_bytes()).hexdigest()

    entries: dict[int, str] = {}
    extended: dict[int, str] = {}
    aliases_raw: dict[str, str] = {}
    for match in re.finditer(
        r"^\s+(KC_[A-Z0-9_]+)\s*=\s*(?:0x([0-9A-Fa-f]{4})|(KC_[A-Z0-9_]+))\s*,", text, re.M
    ):
        name, hex_value, alias_of = match.groups()
        if hex_value is not None:
            value = int(hex_value, 16)
            if LOW <= value <= HIGH and value not in entries:
                entries[value] = name
            elif EXT_LOW <= value <= EXT_HIGH and value not in extended:
                extended[value] = name
        else:
            aliases_raw[name] = alias_of

    # 扩展区间的名字是 QK_*，单独扫一遍（同值保留首个，与 KC_ 一致）
    # 区间基名（QK_LIGHTING）与 *_MAX 只是边界标记，不是可用键码，跳过
    RANGE_MARKERS = {"QK_MAGIC", "QK_LIGHTING", "QK_QUANTUM", "QK_KB", "QK_USER"}
    for match in re.finditer(
        r"^\s+(QK_[A-Z0-9_]+)\s*=\s*0x([0-9A-Fa-f]{4})\s*,", text, re.M
    ):
        name, value = match.group(1), int(match.group(2), 16)
        if name.endswith("_MAX") or name in RANGE_MARKERS:
            continue
        if EXT_LOW <= value <= EXT_HIGH and value not in extended:
            extended[value] = name

    if not entries:
        raise SystemExit("没有解析到任何键码，检查头文件格式")

    # 解析别名链（KC_ESC = KC_ESCAPE，后者有十六进制值）
    by_name: dict[str, int] = {value_name: value for value, value_name in entries.items()}
    resolved: dict[str, int] = {}
    pending = dict(aliases_raw)
    while pending:
        progressed = False
        for name, target in list(pending.items()):
            if target in by_name:
                resolved[name] = by_name[target]
                by_name[name] = by_name[target]
                del pending[name]
                progressed = True
        if not progressed:
            break
    resolved = {name: value for name, value in resolved.items() if LOW <= value <= HIGH}

    lines = [
        "// 由 tools/gen/gen_keycode_table.py 生成，勿手改。",
        f"// 来源：qmk/qmk_firmware @ {QMK_COMMIT} quantum/keycodes.h",
        f"// SHA-256: {digest}",
        "",
        "/// 基础键码（HID usage 0x04–0xE7）的规范名。",
        "pub const BASIC_KEYCODES: &[(u8, &str)] = &[",
    ]
    for value in sorted(entries):
        lines.append(f'    (0x{value:02X}, "{entries[value]}"),')
    lines.append("];")
    lines.append("")
    lines.append("/// 扩展键码（magic 0x7000 / lighting 0x7800 / quantum 0x7C00）。")
    lines.append("pub const EXTENDED_KEYCODES: &[(u16, &str)] = &[")
    for value in sorted(extended):
        lines.append(f'    (0x{value:04X}, "{extended[value]}"),')
    lines.append("];")
    lines.append("")
    lines.append("/// `KC_ESC = KC_ESCAPE` 这类别名（解析用，显示仍用规范名）。")
    lines.append("pub const BASIC_ALIASES: &[(&str, u8)] = &[")
    for name in sorted(resolved):
        value = resolved[name]
        if name not in entries.values():
            lines.append(f'    ("{name}", 0x{value:02X}),')
    lines.append("];")
    lines.append("")

    out = Path(args.out)
    out.write_text("\n".join(lines), encoding="utf-8")
    print(
        f"写入 {out}：基础 {len(entries)} 条（0x{LOW:02X}–0x{HIGH:02X}）、"
        f"扩展 {len(extended)} 条、别名 {len(resolved)} 条"
    )


if __name__ == "__main__":
    main()
