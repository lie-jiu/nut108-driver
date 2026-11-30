/**
 * NUT108 实机键帽配色（依据真机三视图取色）。
 *
 * 真机是一套 "Chocolate" 主题键帽：奶白字母区 + 棕色数字/F 区 +
 * 石板蓝功能键 + 红色 Esc + 黄色点缀 + 银色金属空格。
 * 3D 视图在改键页按这套物理配色渲染，灯效页仍然按 RGB 颜色渲染。
 */
import type { KeyboardKey } from "../store/app";

export interface KeycapTone {
  /** 键帽底色。 */
  base: string;
  /** 字色。 */
  legend: string;
  /** 金属材质（空格）。 */
  metal?: boolean;
}

const TONE = {
  alpha: { base: "#e6dfcf", legend: "#4a3b2e" },
  cream: { base: "#ded5c2", legend: "#46382c" },
  brown: { base: "#7d5c46", legend: "#f3e8d5" },
  cocoa: { base: "#5d4636", legend: "#f0e3d1" },
  slate: { base: "#4a5361", legend: "#e7e9ed" },
  graphite: { base: "#3f4352", legend: "#e4e4ea" },
  taupe: { base: "#6f625c", legend: "#efe8dd" },
  navy: { base: "#2f3846", legend: "#eae3d3" },
  red: { base: "#bf4433", legend: "#f8eadf" },
  yellow: { base: "#d3a02f", legend: "#3a2c14" },
  metal: { base: "#b8b5ad", legend: "#6a655b", metal: true },
} as const satisfies Record<string, KeycapTone>;

const MOD_LABELS = new Set([
  "TAB",
  "CAPS",
  "LSFT",
  "RSFT",
  "LCTL",
  "RCTL",
  "LWIN",
  "RWIN",
  "LGUI",
  "RGUI",
  "LALT",
  "RALT",
  "FN",
  "MO",
  "MENU",
  "APP",
  "ESC",
]);

const NAV_BROWN = new Set(["INS", "INSERT", "HOME", "PGUP"]);
const NAV_NAVY = new Set(["DEL", "DELETE", "END", "PGDN"]);

function isSingleLetter(label: string): boolean {
  return /^[A-Z0-9]$/.test(label) || /^[`~!@#$%^&*()\-_=+[\]{};:'",.<>/?\\|]$/.test(label);
}

/**
 * 按物理位置 + 键名推断键帽配色。
 * 位置口径：y=0 F 区、1.5 数字区、2.5 Q 行、3.5 A 行、4.5 Z 行、5.5 底行。
 */
export function keycapTone(key: KeyboardKey, label: string): KeycapTone {
  const name = label.trim().toUpperCase();
  const { x, y, w } = key;

  // 空格是一整块银色金属（真机刻了 Asika 图案，这里只还原材质）。
  if (w >= 5) {
    return TONE.metal;
  }

  if (name === "ESC") {
    return TONE.red;
  }

  // F 区按真机照片分段：
  // Esc(红) | F1-F4(棕) | F5-F8(铁灰蓝) | F9-F12(暖灰褐) | F13(黄) |
  // Print/Scroll/Pause(铁灰蓝) | 自定义 4 颗(棕/棕/深蓝/黄)。
  if (y < 0.9) {
    if (x < 0.6) {
      return TONE.red;
    }
    if (x < 5.0) {
      return TONE.brown;
    }
    if (x < 9.6) {
      return TONE.graphite;
    }
    if (x < 13.9) {
      return TONE.taupe;
    }
    if (x < 14.6) {
      return TONE.yellow;
    }
    if (x < 18.4) {
      return TONE.graphite;
    }
    if (x < 19.4) {
      return TONE.brown;
    }
    if (x < 20.4) {
      return TONE.cocoa;
    }
    if (x < 21.4) {
      return TONE.navy;
    }
    return TONE.yellow;
  }

  // 数字行整体棕色（含 2U 退格）。
  if (y < 2.0) {
    return TONE.brown;
  }

  // 导航区：Insert/Home/PgUp 棕，Delete/End/PgDn 深蓝。
  if (x >= 15.2 && x < 18.4) {
    if (y >= 4.4) {
      return TONE.navy;
    }
    if (NAV_BROWN.has(name)) {
      return TONE.brown;
    }
    if (NAV_NAVY.has(name)) {
      return TONE.navy;
    }
    return y >= 2.4 && y < 3.2 ? TONE.navy : TONE.brown;
  }

  // 方向键：深蓝 + 青色字。
  if (x >= 15.2 && y >= 4.4 && x < 18.4) {
    return TONE.navy;
  }

  // 小键盘：数字奶白，运算/回车深蓝；顶行 Lock 奶白、÷/× 棕。
  if (x >= 18.4) {
    if (isSingleLetter(name) || name === "P0" || name === "PDOT" || name === "P1") {
      return TONE.alpha;
    }
    if (name === "NUML" || name === "LOCK") {
      return TONE.alpha;
    }
    if (name === "") {
      if (x >= 21.4) {
        return TONE.navy;
      }
      if (y < 2) {
        return x < 19.4 ? TONE.alpha : TONE.brown;
      }
      return TONE.alpha;
    }
    return TONE.navy;
  }

  // 字母/符号区。
  if (isSingleLetter(name)) {
    return TONE.alpha;
  }

  if (name === "BSPC" || name === "BACKSPACE") {
    return TONE.brown;
  }
  if (name === "ENTER" || name === "RETURN" || name === "PENT") {
    return TONE.navy;
  }
  if (name === "SPC" || name === "SPACE") {
    return TONE.metal;
  }
  if (["UP", "DOWN", "LEFT", "RIGHT"].includes(name)) {
    return TONE.navy;
  }
  if (name.startsWith("F") && /^F\d{1,2}$/.test(name)) {
    return TONE.brown;
  }
  if (y >= 5.4 || MOD_LABELS.has(name) || w >= 1.4) {
    return TONE.slate;
  }

  return TONE.alpha;
}

/** 键帽底色 + 字色，供 3D 纹理使用。 */
export function toneColors(tone: KeycapTone): { background: string; foreground: string } {
  return { background: tone.base, foreground: tone.legend };
}

export const KEYCAP_PALETTE = TONE;
