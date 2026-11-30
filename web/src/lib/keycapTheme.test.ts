import { describe, expect, it } from "vitest";

import { keycapTone } from "./keycapTheme";
import type { KeyboardKey } from "../store/app";

function key(x: number, y: number, w = 1, h = 1): KeyboardKey {
  return { keyIndex: 0, matrixCell: 0, logicalLed: 0, x, y, w, h };
}

describe("keycapTone（NUT108 实机配色）", () => {
  it("按真机照片区分 F 区段位", () => {
    expect(keycapTone(key(0, 0), "").base).toBe("#bf4433"); // Esc 红
    expect(keycapTone(key(1.25, 0), "").base).toBe("#7d5c46"); // F1-F4 棕
    expect(keycapTone(key(5.5, 0), "").base).toBe("#3f4352"); // F5-F8 铁灰蓝
    expect(keycapTone(key(9.75, 0), "").base).toBe("#6f625c"); // F9-F12 暖灰褐
    expect(keycapTone(key(14.0, 0), "").base).toBe("#d3a02f"); // F12 右侧 F13 黄
  });

  it("Print/Scroll/Pause 是铁灰蓝，右端 4 颗自定义键依次棕/棕/深蓝/黄", () => {
    expect(keycapTone(key(15.25, 0), "PSCR").base).toBe("#3f4352");
    expect(keycapTone(key(16.25, 0), "SCRL").base).toBe("#3f4352");
    expect(keycapTone(key(17.25, 0), "PAUSE").base).toBe("#3f4352");
    expect(keycapTone(key(18.5, 0), "").base).toBe("#7d5c46");
    expect(keycapTone(key(19.5, 0), "").base).toBe("#5d4636");
    expect(keycapTone(key(20.5, 0), "").base).toBe("#2f3846");
    expect(keycapTone(key(21.5, 0), "").base).toBe("#d3a02f");
  });

  it("字母奶白、数字行棕、功能键深蓝、空格金属", () => {
    expect(keycapTone(key(1.5, 2.5), "Q").base).toBe("#e6dfcf");
    expect(keycapTone(key(0, 1.5), "1").base).toBe("#7d5c46");
    expect(keycapTone(key(13.5, 2.5, 2.25), "ENTER").base).toBe("#2f3846");
    expect(keycapTone(key(3.75, 5.5, 6.25), "").metal).toBe(true);
  });

  it("导航区与方向键按照片分色", () => {
    expect(keycapTone(key(15.25, 1.5), "INS").base).toBe("#7d5c46");
    expect(keycapTone(key(15.25, 2.5), "DEL").base).toBe("#2f3846");
    expect(keycapTone(key(16.25, 4.5), "UP").base).toBe("#2f3846");
  });
});
