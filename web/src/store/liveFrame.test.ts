import { describe, expect, it } from "vitest";

import { ESC_MIRROR_LED_INDEX, liveLedIndex } from "./liveFrame";

describe("实时预览的灯号取值", () => {
  it("普通键用自己的逻辑灯序号", () => {
    expect(liveLedIndex(0, 0)).toBe(0);
    expect(liveLedIndex(37, 37)).toBe(37);
  });

  it("读不到灯的键（Esc，logicalLed = -1）走 0 号灯", () => {
    // 固件把物理 10 镜像到物理 11（逻辑灯 0），所以 Esc 显示的就是 0 号灯的颜色。
    expect(ESC_MIRROR_LED_INDEX).toBe(0);
    expect(liveLedIndex(109, -1)).toBe(0);
    // 不能返回 keyIndex：109 落在 130 颗逻辑灯里是第 0 颗侧灯锚点，不是 Esc。
    expect(liveLedIndex(109, -1)).not.toBe(109);
  });
});
