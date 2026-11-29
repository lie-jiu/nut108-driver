import { describe, expect, it } from "vitest";

import type { MacroAction } from "../api/types";
import { actionBytes, encodedLength } from "./macros";

const tapH: MacroAction = { kind: "tap", keycode: 0x0b };
const delay120: MacroAction = { kind: "delay", ms: 120 };
const downShift: MacroAction = { kind: "down", keycode: 0xe1 };
const upShift: MacroAction = { kind: "up", keycode: 0xe1 };

describe("宏字节估算", () => {
  it("点按/按下/抬起各 3 字节", () => {
    expect(actionBytes(tapH)).toBe(3);
    expect(actionBytes(downShift)).toBe(3);
    expect(actionBytes(upShift)).toBe(3);
  });

  it("延迟 = 前缀 + opcode + 十进制数字 + 分隔符", () => {
    // 120 → "120" 三位 → 2 + 3 + 1 = 6
    expect(actionBytes(delay120)).toBe(6);
    expect(actionBytes({ kind: "delay", ms: 5 })).toBe(4);
    expect(actionBytes({ kind: "delay", ms: 0 })).toBe(4);
  });

  it("整份缓冲按「动作字节 + 每宏结尾 1 字节」累加", () => {
    const macros: MacroAction[][] = [
      [tapH, delay120],
      [downShift, tapH, upShift],
      [],
    ];
    // 第一条 3+6+1=10，第二条 3+3+3+1=10，空宏 1
    expect(encodedLength(macros)).toBe(21);
  });

  it("空集合只算结尾字节", () => {
    expect(encodedLength([])).toBe(0);
    expect(encodedLength([[]])).toBe(1);
  });
});
