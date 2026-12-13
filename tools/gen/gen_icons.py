"""生成 Tauri 需要的图标（占位设计：深色底 + 键帽网格）。

只依赖 Pillow。输出到 `crates/nut108-app/icons/`：
- icon.png (512)
- 32x32.png / 128x128.png / 128x128@2x.png
- icon.ico (16/32/48/256)

设计可随时替换；脚本只保证尺寸与格式正确，不参与运行时逻辑。
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent.parent
OUT = ROOT / "crates" / "nut108-app" / "icons"


def draw(size: int) -> Image.Image:
    scale = 4
    canvas = size * scale
    image = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    # 圆角底板
    radius = int(canvas * 0.22)
    draw.rounded_rectangle(
        (0, 0, canvas - 1, canvas - 1), radius=radius, fill=(20, 22, 26, 255)
    )

    # 5×4 键帽网格（只画一部分，避免小尺寸糊成一片）
    cols, rows = 5, 4
    gap = canvas * 0.055
    pad = canvas * 0.13
    cell = (canvas - 2 * pad - (cols - 1) * gap) / cols
    for row in range(rows):
        for col in range(cols):
            x = pad + col * (cell + gap)
            y = pad + row * (cell + gap)
            # 越靠下越亮，形成渐变
            t = (row * cols + col) / (rows * cols - 1)
            color = (
                int(34 + 30 * t),
                int(150 + 60 * t),
                int(140 + 40 * t),
                255,
            )
            draw.rounded_rectangle(
                (x, y, x + cell, y + cell), radius=int(cell * 0.18), fill=color
            )

    # 顶行留一个高亮键，作为视觉锚点
    x = pad + 2 * (cell + gap)
    y = pad
    draw.rounded_rectangle(
        (x, y, x + cell, y + cell),
        radius=int(cell * 0.18),
        fill=(240, 246, 250, 255),
    )

    return image.resize((size, size), Image.LANCZOS)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    sizes = {
        "icon.png": 512,
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon-256.png": 256,
    }
    rendered = {}
    for name, size in sizes.items():
        image = draw(size)
        rendered[size] = image
        image.save(OUT / name)
        print(f"wrote {OUT / name} ({size}px)")

    ico = draw(256)
    ico.save(
        OUT / "icon.ico",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    print(f"wrote {OUT / 'icon.ico'}")


if __name__ == "__main__":
    main()
