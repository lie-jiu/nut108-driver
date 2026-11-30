import { describe, expect, it } from "vitest";

import fixture from "../../../fixtures/layout/nut108-layout.json";
import { toKeyboardLayout } from "./app";

const layout = () => ({
  keys: fixture.keys.map((key) => ({
    key_index: key.key_index,
    matrix_cell: key.matrix_cell,
    logical_led: key.logical_led,
    x: key.x,
    y: key.y,
    w: key.w,
    h: key.h,
  })),
  width: Math.max(...fixture.keys.map((key) => key.x + key.w)),
  height: Math.max(...fixture.keys.map((key) => key.y + key.h)),
});

describe("显示布局", () => {
  it("剔除 ISO Enter 变体键（矩阵 cell 75），补回 Esc", () => {
    const result = toKeyboardLayout(layout());
    expect(result.keys).toHaveLength(109);
    expect(result.keys.some((key) => key.matrixCell === 75)).toBe(false);
    expect(result.keys.filter((key) => key.matrixCell === 0)).toHaveLength(1);
    // 3D/2D 用 keyIndex 当 React key 和选中依据，必须唯一
    expect(new Set(result.keys.map((key) => key.keyIndex)).size).toBe(result.keys.length);
  });

  it("尺寸按实际键位计算，不把变体键算进机身宽度", () => {
    const result = toKeyboardLayout(layout());
    expect(result.width).toBe(22.5);
    expect(result.height).toBe(6.5);
  });
});
