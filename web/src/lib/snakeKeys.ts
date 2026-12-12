/**
 * 物理键位 → QMK 基础键码。
 *
 * 贪吃蛇用设备当前键位表把键码反查成矩阵格，所以这里只覆盖基础键：
 * 字母、数字、标点、功能键、方向键、小键盘和修饰键。`KeyboardEvent.code`
 * 认的是物理位置（AZERTY 上按 Q 仍是 `KeyQ`），不受输入法与大小写影响。
 */

import type { Keymap } from "../api/types";
import type { KeyboardKey, KeyboardLayout } from "../store/app";

/** 宽键不参与游戏网格；与后端 `MAX_KEY_WIDTH` 保持一致。 */
const MAX_KEY_WIDTH = 1.5;

const PUNCTUATION: Record<string, number> = {
  Enter: 0x28,
  Escape: 0x29,
  Backspace: 0x2a,
  Tab: 0x2b,
  Space: 0x2c,
  Minus: 0x2d,
  Equal: 0x2e,
  BracketLeft: 0x2f,
  BracketRight: 0x30,
  Backslash: 0x31,
  Semicolon: 0x33,
  Quote: 0x34,
  Backquote: 0x35,
  Comma: 0x36,
  Period: 0x37,
  Slash: 0x38,
  CapsLock: 0x39,
  PrintScreen: 0x46,
  ScrollLock: 0x47,
  Pause: 0x48,
  Insert: 0x49,
  Home: 0x4a,
  PageUp: 0x4b,
  Delete: 0x4c,
  End: 0x4d,
  PageDown: 0x4e,
  ArrowRight: 0x4f,
  ArrowLeft: 0x50,
  ArrowDown: 0x51,
  ArrowUp: 0x52,
  NumLock: 0x53,
  NumpadDivide: 0x54,
  NumpadMultiply: 0x55,
  NumpadSubtract: 0x56,
  NumpadAdd: 0x57,
  NumpadEnter: 0x58,
  NumpadDecimal: 0x63,
  IntlBackslash: 0x64,
  ContextMenu: 0x65,
  ControlLeft: 0xe0,
  ShiftLeft: 0xe1,
  AltLeft: 0xe2,
  MetaLeft: 0xe3,
  ControlRight: 0xe4,
  ShiftRight: 0xe5,
  AltRight: 0xe6,
  MetaRight: 0xe7,
};

/** 无法映射（媒体键、输入法键等）返回 `null`。 */
export function keycodeOfCode(code: string): number | null {
  if (code.length === 4 && code.startsWith("Key")) {
    const letter = code.charCodeAt(3) - 65;
    if (letter >= 0 && letter < 26) {
      return 0x04 + letter;
    }
  }
  if (code.startsWith("Digit") && code.length === 6) {
    const digit = code.charCodeAt(5) - 48;
    if (digit >= 1 && digit <= 9) {
      return 0x1d + digit;
    }
    if (digit === 0) {
      return 0x27;
    }
  }
  if (code.startsWith("Numpad") && code.length === 7) {
    const digit = code.charCodeAt(6) - 48;
    if (digit >= 1 && digit <= 9) {
      return 0x58 + digit;
    }
    if (digit === 0) {
      return 0x62;
    }
  }
  if (code.startsWith("F")) {
    const number = Number(code.slice(1));
    if (Number.isInteger(number) && number >= 1 && number <= 12) {
      return 0x39 + number;
    }
  }
  return PUNCTUATION[code] ?? null;
}

/** 用当前键位表把键码反查成一颗可玩的键；宽键与未映射的键返回 `null`。 */
export function snakeKeyForKeycode(
  layout: KeyboardLayout,
  keymap: Keymap,
  keycode: number,
): KeyboardKey | null {
  return (
    layout.keys.find(
      (key) => key.w <= MAX_KEY_WIDTH && keymap.keycodes[key.matrixCell] === keycode,
    ) ?? null
  );
}
