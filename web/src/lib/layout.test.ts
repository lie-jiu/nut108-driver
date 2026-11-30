import { describe, expect, it } from "vitest";

import fixture from "../../../fixtures/layout/nut108-layout.json";
import {
  ANCHOR_COUNT,
  KEY_COUNT,
  LOGICAL_LED_COUNT,
  MATRIX_CELLS,
  hsToCss,
  hsToHsl,
  shortKeyName,
} from "./layout";

describe("索引映射", () => {
  it("四套索引的数量与文档一致", () => {
    expect(fixture.keys).toHaveLength(KEY_COUNT);
    expect(fixture.anchors).toHaveLength(ANCHOR_COUNT);
    expect(KEY_COUNT + ANCHOR_COUNT).toBe(LOGICAL_LED_COUNT);
    expect(MATRIX_CELLS).toBe(147);
  });

  it("键序与数组下标一致（3D 用下标当 instanceId，2D 用 keyIndex）", () => {
    fixture.keys.forEach((key, index) => {
      expect(key.key_index).toBe(index);
      expect(key.logical_led).toBe(index);
    });
  });

  it("矩阵槽位在键之间唯一且不越界", () => {
    const cells = fixture.keys.map((key) => key.matrix_cell);
    expect(new Set(cells).size).toBe(KEY_COUNT);
    for (const cell of cells) {
      expect(cell).toBeGreaterThanOrEqual(0);
      expect(cell).toBeLessThan(MATRIX_CELLS);
    }
  });

  it("锚点从 109 开始，且全部落在矩阵第 6 行", () => {
    fixture.anchors.forEach((anchor, index) => {
      expect(anchor.anchor_index).toBe(index);
      expect(anchor.logical_led).toBe(KEY_COUNT + index);
      expect(anchor.row).toBe(6);
    });
  });
});

describe("颜色口径", () => {
  it("HS → CSS 与 HSL 使用同一套色相/饱和度", () => {
    const css = hsToCss({ h: 128, s: 255 });
    expect(css).toBe("hsl(181 100% 55%)");
    const hsl = hsToHsl({ h: 128, s: 255 });
    expect(hsl[0]).toBeCloseTo(128 / 255, 5);
    expect(hsl[1]).toBeCloseTo(1, 5);
  });

  it("低饱和度仍保留可辨的最低亮度上限", () => {
    expect(hsToHsl({ h: 0, s: 0 })[1]).toBeCloseTo(0.2, 5);
  });
});

describe("键帽文字", () => {
  it("去掉 KC_ 前缀；长键名走缩写表而不是硬截成半截词", () => {
    expect(shortKeyName("KC_A")).toBe("A");
    expect(shortKeyName("KC_ENTER")).toBe("ENTER");
    expect(shortKeyName("KC_BACKSPACE")).toBe("BSPC");
    expect(shortKeyName("KC_LEFT_SHIFT")).toBe("LSHFT");
    expect(shortKeyName("KC_LEFT_BRACKET")).toBe("[");
    expect(shortKeyName("KC_APPLICATION")).toBe("APP");
    expect(shortKeyName("MO(1)")).toBe("MO(1)");
  });

  it("缩写表外才截断，且不留下划线的尾巴", () => {
    expect(shortKeyName("KC_LEFT_UNKNOWN")).toBe("LEFT");
    expect(shortKeyName("KC_UNKNOWN_LONG_NAME")).toBe("UNKNO");
  });

  it("按码点截断，不切断 emoji 代理对", () => {
    // 😀 是代理对（2 个 UTF-16 码元，1 个码点）；slice(0,5) 会劈成半个乱码。
    expect(shortKeyName("😀😀😀😀😀😀")).toBe("😀😀😀😀😀");
    expect(shortKeyName("KC_😀ABCDEF")).toBe("😀ABCD");
  });
});
