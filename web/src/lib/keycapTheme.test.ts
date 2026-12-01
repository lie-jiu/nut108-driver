import { describe, expect, it } from "vitest";

import { keycapTone } from "./keycapTheme";
import type { KeyboardKey } from "../store/app";

function key(x: number, y: number, w = 1, h = 1): KeyboardKey {
  return { keyIndex: 0, matrixCell: 0, logicalLed: 0, x, y, w, h };
}

describe("keycapTone（统一中性灰，不再固化物理键帽配色）", () => {
  it("所有键帽返回同一中性灰调色板，不再按位置区分颜色", () => {
    const tone = keycapTone(key(0, 0), "");
    expect(tone.base).toBe("#3a3d44");
    expect(tone.legend).toBe("#d7d9de");
  });

  it("字母键、数字键、功能键、空格均返回同一中性灰", () => {
    const keys = [
      key(1.5, 2.5, "Q"),
      key(0, 1.5, "1"),
      key(13.5, 2.5, 2.25, "ENTER"),
      key(3.75, 5.5, 6.25, ""),
    ];
    for (const k of keys) {
      expect(keycapTone(k, "").base).toBe("#3a3d44");
      expect(keycapTone(k, "").legend).toBe("#d7d9de");
    }
  });

  it("不再启用金属材质标识（统一为中性灰塑料感）", () => {
    const space = key(3.75, 5.5, 6.25, "");
    expect(keycapTone(space, "").metal).toBeUndefined();
  });
});
