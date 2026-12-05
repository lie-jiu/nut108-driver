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
  isLogicalLedLocked,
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
