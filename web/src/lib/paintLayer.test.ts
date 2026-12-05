import { describe, expect, it } from "vitest";

import fixture from "../../../fixtures/layout/nut108-layout.json";
import {
  ANCHOR_COUNT,
  ANCHOR_START_CELL,
  ANCHOR_START_LOGICAL,
  LOGICAL_LED_COUNT,
  PAINT_MASK_BYTES,
  buildPaintLayer,
  emptyPaintColors,
  emptyPaintLocked,
  hsToRgb,
  isLogicalLedLocked,
  paintValueFromBrightness,
} from "./paintLayer";

const layout = {
  keys: fixture.keys.map((key) => ({
    matrixCell: key.matrix_cell,
    logicalLed: key.logical_led,
  })),
};

describe("上色层映射", () => {
  it("空图层不锁任何灯", () => {
    const wire = buildPaintLayer(layout, emptyPaintLocked(), emptyPaintColors());
    expect(wire.mask).toHaveLength(PAINT_MASK_BYTES);
    expect(wire.colors).toHaveLength(LOGICAL_LED_COUNT);
    expect(wire.mask.every((byte) => byte === 0)).toBe(true);
    expect(wire.lockedAddressable).toBe(0);
  });

  it("键按 logical_led 落位，颜色跟随草稿", () => {
    const locked = emptyPaintLocked();
    const colors = emptyPaintColors();
    const first = layout.keys[0]!;
    locked[first.matrixCell] = true;
    colors[first.matrixCell] = { h: 12, s: 34 };

    const wire = buildPaintLayer(layout, locked, colors);
    expect(isLogicalLedLocked(wire.mask, first.logicalLed)).toBe(true);
    expect(wire.colors[first.logicalLed]).toEqual({ h: 12, s: 34 });
    expect(wire.lockedAddressable).toBe(1);
  });

  it("21 个锚点固定映射到矩阵 126..146 与逻辑灯 109..129", () => {
    const locked = emptyPaintLocked();
    const colors = emptyPaintColors();
    for (let index = 0; index < ANCHOR_COUNT; index += 1) {
      const cell = ANCHOR_START_CELL + index;
      locked[cell] = true;
      colors[cell] = { h: index, s: 200 };
    }

    const wire = buildPaintLayer(layout, locked, colors);
    expect(wire.lockedAddressable).toBe(ANCHOR_COUNT);
    for (let index = 0; index < ANCHOR_COUNT; index += 1) {
      expect(isLogicalLedLocked(wire.mask, ANCHOR_START_LOGICAL + index)).toBe(true);
      expect(wire.colors[ANCHOR_START_LOGICAL + index]!.h).toBe(index);
    }
  });

  it("没有灯位的矩阵格只留在草稿里，不进入 mask", () => {
    const locked = new Array<boolean>(147).fill(true);
    const wire = buildPaintLayer(layout, locked, emptyPaintColors());
    // 147 格里有 17 个无灯位格；有效灯位是 130。
    expect(wire.lockedAddressable).toBe(LOGICAL_LED_COUNT);
    expect((wire.mask[PAINT_MASK_BYTES - 1] ?? 0) & 0b1111_1100).toBe(0);
  });
});

describe("HS 转 RGB（对齐固件 hsv_to_rgb）", () => {
  it("0x0000 是黑、0x0101 是白，且白跟随亮度", () => {
    expect(hsToRgb({ h: 0, s: 0 }, 180)).toEqual([0, 0, 0]);
    expect(hsToRgb({ h: 1, s: 1 }, 180)).toEqual([180, 180, 180]);
    expect(hsToRgb({ h: 1, s: 1 }, 0)).toEqual([0, 0, 0]);
  });

  it("S=0 在 QMK 里一律出白，而不是黑", () => {
    expect(hsToRgb({ h: 100, s: 0 }, 200)).toEqual([200, 200, 200]);
    expect(hsToRgb({ h: 200, s: 0 }, 36)).toEqual([36, 36, 36]);
  });

  it("亮度为 0 时任何色相都不出光", () => {
    expect(hsToRgb({ h: 120, s: 200 }, 0)).toEqual([0, 0, 0]);
    expect(hsToRgb({ h: 255, s: 255 }, 0)).toEqual([0, 0, 0]);
  });

  it("纯红落在区域 0，色相推进到区尾时转向黄", () => {
    expect(hsToRgb({ h: 0, s: 255 }, 255)).toEqual([255, 0, 0]);
    expect(hsToRgb({ h: 42, s: 255 }, 255)).toEqual([255, 252, 0]);
  });

  it("H=255 落在 region 6，与 region 0 同分支（纯红）", () => {
    expect(hsToRgb({ h: 255, s: 255 }, 255)).toEqual([255, 0, 0]);
    // 固定住固件的整数收尾（>>8 而非四舍五入）：H 低、S 极小时三通道不等。
    expect(hsToRgb({ h: 0, s: 2 }, 180)).toEqual([180, 178, 177]);
  });

  it("中间色按整数区域法换算", () => {
    expect(hsToRgb({ h: 85, s: 255 }, 255)).toEqual([0, 255, 0]);
    expect(hsToRgb({ h: 128, s: 128 }, 180)).toEqual([89, 178, 180]);
  });
});

describe("VIA 亮度 → 固件 hsv.v", () => {
  it("按 102/255 反推读回值（2026-12-05 真机 69.2.0 实测白键）", () => {
    // b 是 light status 的读回值，右值是 0x2D 读到的那颗 h=1,s=1 灯的亮度。
    const measured: [number, number][] = [
      [0, 0],
      [50, 20],
      [87, 35],
      [100, 40],
      [127, 51],
      [177, 71],
      [197, 79],
      [252, 101],
      [255, 102],
    ];
    for (const [brightness, value] of measured) {
      expect(paintValueFromBrightness(brightness)).toBe(value);
    }
  });

  it("越界亮度被夹住", () => {
    expect(paintValueFromBrightness(-5)).toBe(0);
    expect(paintValueFromBrightness(300)).toBe(102);
  });
});
