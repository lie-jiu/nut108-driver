#!/usr/bin/env python3
"""生成 Noto Sans SC 静态子集（只保留 400 / 500 两档字重）。

流程：可变字体 → 实例化到指定字重（丢掉 fvar/gvar，只留静态轮廓）→ 按字符集裁字形。
为什么要从可变字体实例化，而不是直接拿 @fontsource 的单档文件：
  fontsource 的 `chinese-simplified` 单档只有 8248 字形，连 `→` 都没有；
  完整可变字体覆盖本项目全部 693 个字符，且 400 / 500 是同一份设计的两个实例，
  不会出现「正文字体里混进一句雅黑的箭头」。

文本：`web/src/fonts/static-glyphs.txt`（由 `extract-font-chars.mjs` 从静态 UI 文案生成）。
产物：`web/src/fonts/noto-sans-sc-subset-<w>.woff2`，family 名改为 `Noto Sans SC Subset`，
      避免和机器上安装的完整版 Noto Sans SC 混淆。

用法：
    python web/scripts/subset_font.py                  # 两个字重一起生成
    python web/scripts/subset_font.py --no-hinting     # 去掉 TrueType 微调，体积更小
    python web/scripts/subset_font.py --source path/to/NotoSansSC.ttf
"""

from __future__ import annotations

import argparse
import sys
import urllib.request
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

WEB = Path(__file__).resolve().parent.parent
CHARS_FILE = WEB / "src" / "fonts" / "static-glyphs.txt"
OUT_DIR = WEB / "src" / "fonts"
CACHE = WEB / ".cache" / "fonts" / "NotoSansSC-wght.ttf"

# Google Fonts 官方仓库里的 Noto Sans SC 可变字体（OFL 1.1），wght 100–900。
SOURCE_URL = (
    "https://cdn.jsdelivr.net/gh/google/fonts@main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf"
)

FAMILY = "Noto Sans SC Subset"
WEIGHTS = {400: "Regular", 500: "Medium"}

# 只保留排版真正会用的特性：连字/字距/标点压缩/语言替换。
# 默认的 '*'(全留) 会把原字体上万字形的 GSUB/GPOS 规则带进子集，体积翻倍且用不到。
LAYOUT_FEATURES = "ccmp,locl,mark,mkmk,kern,liga,clig,calt,palt,halt"

# 竖排与基线表对纯横排中文界面无用，直接丢。
DROP_TABLES = ["BASE", "vhea", "vmtx", "STAT", "DSIG"]


def resolve_source(explicit: str | None) -> Path:
    if explicit:
        path = Path(explicit)
        if not path.exists():
            sys.exit(f"指定的源字体不存在：{path}")
        return path
    if CACHE.exists():
        return CACHE
    print(f"下载源字体（约 17 MB，只会发生一次）：{SOURCE_URL}")
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(SOURCE_URL, timeout=120) as resp, CACHE.open("wb") as out:
        out.write(resp.read())
    return CACHE


def rename_family(font: TTFont, style: str) -> None:
    name = font["name"]
    keep = {1, 2, 3, 4, 6}
    name.names = [
        record for record in name.names if record.nameID not in (16, 17, 21, 22) or record.nameID in keep
    ]
    for record in name.names:
        if record.nameID == 1:
            value = FAMILY
        elif record.nameID == 2:
            value = style
        elif record.nameID == 3:
            value = f"{FAMILY}:{style}:2026"
        elif record.nameID == 4:
            value = f"{FAMILY} {style}"
        elif record.nameID == 6:
            value = f"{FAMILY.replace(' ', '')}-{style}"
        else:
            continue
        name.setName(value, record.nameID, record.platformID, record.platEncID, record.langID)


def build_weight(source: Path, weight: int, style: str, chars: str, keep_hinting: bool) -> Path:
    font = TTFont(source, recalcBBoxes=False, recalcTimestamp=False)
    if "fvar" in font:
        font = instantiateVariableFont(font, {"wght": weight}, updateFontNames=False)

    # 实例化后 name 表里还留着可变字体的家族名，统一改成子集专属名字。
    rename_family(font, style)

    options = subset.Options()
    options.flavor = "woff2"
    options.text = chars
    options.layout_features = [f.strip() for f in LAYOUT_FEATURES.split(",")]
    options.drop_tables += DROP_TABLES
    options.name_IDs = [0, 1, 2, 3, 4, 6]
    options.name_legacy = True
    options.notdef_outline = False
    options.hinting = keep_hinting
    options.recalc_timestamp = False
    options.canonical_order = True

    subsetter = subset.Subsetter(options=options)
    subsetter.populate(text=chars)
    subsetter.subset(font)

    out = OUT_DIR / f"noto-sans-sc-subset-{weight}.woff2"
    font.flavor = "woff2"
    font.save(out)
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description="生成中文字体子集")
    parser.add_argument("--source", help="源字体路径（默认用 .cache 里的可变字体，没有则下载）")
    parser.add_argument(
        "--no-hinting",
        action="store_true",
        help="去掉 TrueType 微调指令（体积更小，Windows 小字号清晰度略降）",
    )
    args = parser.parse_args()

    chars = CHARS_FILE.read_text(encoding="utf-8").replace("\n", "").replace("\r", "")
    if not chars:
        sys.exit(f"字符清单为空：{CHARS_FILE}（先跑 node scripts/extract-font-chars.mjs）")

    source = resolve_source(args.source)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    print(f"字符集 {len(set(chars))} 个 · 源字体 {source.name}（{source.stat().st_size / 1048576:.1f} MB）")

    total = 0
    for weight, style in WEIGHTS.items():
        out = build_weight(source, weight, style, chars, keep_hinting=not args.no_hinting)
        size = out.stat().st_size
        total += size
        font = TTFont(out)
        cmap = font.getBestCmap()
        missing = [ch for ch in sorted(set(chars)) if ord(ch) not in cmap]
        detail = f"缺字 {len(missing)}：{''.join(missing)}" if missing else "全覆盖"
        print(f"  {weight}: {size / 1024:6.1f} KB（{len(font.getGlyphOrder()) - 1} 字形，{detail}）")
    print(f"合计 {total / 1024:.1f} KB → {OUT_DIR.relative_to(WEB)}")


if __name__ == "__main__":
    main()
