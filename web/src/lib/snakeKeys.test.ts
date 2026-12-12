import { describe, expect, it } from "vitest";

import type { Keymap } from "../api/types";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import { keycodeOfCode, snakeKeyForKeycode } from "./snakeKeys";

function key(index: number, cell: number, width = 1): KeyboardKey {
  return { keyIndex: index, matrixCell: cell, logicalLed: index, x: index, y: 0, w: width, h: 1 };
}

function keymap(codes: Record<number, number>): Keymap {
  const keycodes = new Array<number>(147).fill(0);
  for (const [cell, code] of Object.entries(codes)) {
    keycodes[Number(cell)] = code;
  }
  return { layers: 1, rows: 7, cols: 21, keycodes };
}

describe("物理键位映射", () => {
  it("字母与数字按 HID usage 排列", () => {
    expect(keycodeOfCode("KeyA")).toBe(0x04);
    expect(keycodeOfCode("KeyZ")).toBe(0x1d);
    expect(keycodeOfCode("Digit1")).toBe(0x1e);
    expect(keycodeOfCode("Digit0")).toBe(0x27);
  });

  it("功能键、方向键与小键盘", () => {
    expect(keycodeOfCode("F1")).toBe(0x3a);
    expect(keycodeOfCode("F12")).toBe(0x45);
    expect(keycodeOfCode("ArrowUp")).toBe(0x52);
    expect(keycodeOfCode("Numpad1")).toBe(0x59);
    expect(keycodeOfCode("Numpad0")).toBe(0x62);
    expect(keycodeOfCode("ShiftRight")).toBe(0xe5);
  });

  it("标点与无法映射的键", () => {
    expect(keycodeOfCode("Space")).toBe(0x2c);
    expect(keycodeOfCode("Semicolon")).toBe(0x33);
    expect(keycodeOfCode("Backquote")).toBe(0x35);
    expect(keycodeOfCode("MediaPlayPause")).toBeNull();
    expect(keycodeOfCode("Unidentified")).toBeNull();
  });
});

describe("键码反查矩阵格", () => {
  const layout: KeyboardLayout = {
    keys: [key(0, 20), key(1, 21, 2.25)],
    keyByIndex: new Map(),
    width: 20,
    height: 6,
  };
  const map = keymap({ 20: 0x04, 21: 0x2c });

  it("命中键位表里的普通键", () => {
    const found = snakeKeyForKeycode(layout, map, 0x04);
    expect(found?.keyIndex).toBe(0);
  });

  it("宽键与表里没有的键码不返回", () => {
    expect(snakeKeyForKeycode(layout, map, 0x2c)).toBeNull();
    expect(snakeKeyForKeycode(layout, map, 0x05)).toBeNull();
  });
});
