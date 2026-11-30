import { describe, expect, it } from "vitest";

import type { KeycodeEntry } from "../api/types";
import { toKeycodeOptions, VIA_CUSTOM_KEYCODES } from "./keycodes";

const entry = (raw: number, name: string, category: KeycodeEntry["category"]): KeycodeEntry => ({
  raw,
  name,
  category,
});

describe("键码选项", () => {
  it("同一 raw 只保留第一条，避免 Mantine Select 抛重复 value", () => {
    const options = toKeycodeOptions([
      entry(0x7700, "QK_MACRO", "extended"),
      entry(0x7700, "MACRO(0)", "macro"),
      entry(0x0004, "KC_A", "basic"),
    ]);
    expect(options).toEqual([
      { value: "30464", label: "QK_MACRO" },
      { value: "4", label: "KC_A" },
    ]);
  });

  it("正常目录保持原顺序与数量", () => {
    const options = toKeycodeOptions([
      entry(0, "KC_NO", "special"),
      entry(1, "KC_TRNS", "special"),
    ]);
    expect(options.map((option) => option.label)).toEqual(["KC_NO", "KC_TRNS"]);
  });

  it("VIA 自定义键码按声明顺序落到 QK_KB_0..20", () => {
    expect(VIA_CUSTOM_KEYCODES).toHaveLength(21);
    expect(VIA_CUSTOM_KEYCODES[10]).toBe("RL_MOD");
    expect(VIA_CUSTOM_KEYCODES[13]).toBe("MUS_CUT");
    expect(VIA_CUSTOM_KEYCODES[16]).toBe("RL1_MOD");
    const options = toKeycodeOptions(
      VIA_CUSTOM_KEYCODES.map((name, index) => entry(0x7e00 + index, name, "custom")),
    );
    expect(options[0]).toEqual({ value: String(0x7e00), label: "DEV BT1" });
    expect(new Set(options.map((option) => option.value)).size).toBe(21);
  });
});
