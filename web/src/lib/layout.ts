/** 布局口径与颜色工具。147 / 130 / 109 / 21 是四套索引，不在这里换算。 */

export const MATRIX_CELLS = 147;
export const LOGICAL_LED_COUNT = 130;
export const KEY_COUNT = 109;
export const ANCHOR_COUNT = 21;

/** 设备口径的 HS（0–255）。亮度由全局亮度决定。 */
export interface Hs {
  h: number;
  s: number;
}

/** HS → CSS。2D 视图用。 */
export function hsToCss(hs: Hs): string {
  return `hsl(${Math.round((hs.h / 255) * 360)} ${Math.round((hs.s / 255) * 100)}% 55%)`;
}

/** HS → three 的 HSL 参数（0–1）。3D 用；`Color.set()` 不认空格分隔的 CSS hsl()。 */
export function hsToHsl(hs: Hs): [number, number, number] {
  return [hs.h / 255, Math.max(0.2, hs.s / 255), 0.58];
}

/**
 * 长键名的键帽缩写。
 *
 * 键帽很窄，直接按 5 个字符硬截会切出 `BACKS` / `LEFT_` / `APPLI` 这种半截词，
 * 看起来像渲染坏了。这里给常见的长键名一张固定缩写表，其余才走截断。
 */
const SHORT_NAMES: Record<string, string> = {
  BACKSPACE: "BSPC",
  ESCAPE: "ESC",
  APPLICATION: "APP",
  PRINT_SCREEN: "PRTSC",
  SCROLL_LOCK: "SCRLK",
  PAUSE: "PAUSE",
  PAGE_UP: "PGUP",
  PAGE_DOWN: "PGDN",
  INSERT: "INS",
  DELETE: "DEL",
  HOME: "HOME",
  LEFT_SHIFT: "LSHFT",
  RIGHT_SHIFT: "RSHFT",
  LEFT_CTRL: "LCTRL",
  RIGHT_CTRL: "RCTRL",
  LEFT_ALT: "LALT",
  RIGHT_ALT: "RALT",
  LEFT_GUI: "LWIN",
  RIGHT_GUI: "RWIN",
  LEFT_BRACKET: "[",
  RIGHT_BRACKET: "]",
  BACKSLASH: "\\",
  SEMICOLON: ";",
  QUOTE: "'",
  COMMA: ",",
  PERIOD: ".",
  SLASH: "/",
  MINUS: "-",
  EQUAL: "=",
  GRAVE: "`",
  CAPS_LOCK: "CAPS",
  NUMLOCK: "NUM",
};

/** 键帽文字：去掉 `KC_` 前缀，先查缩写表，再压到 5 个字符。 */
export function shortKeyName(name: string): string {
  const trimmed = name.replace(/^KC_/, "");
  const known = SHORT_NAMES[trimmed.toUpperCase()];
  if (known !== undefined) {
    return known;
  }
  // 按 Unicode 码点截取：slice(0,5) 按 UTF-16 码元切，会劈开 emoji/代理对产生乱码。
  const points = Array.from(trimmed);
  if (points.length <= 5) {
    return trimmed;
  }
  // 截断后不要留一个孤零零的下划线（`LEFT_BRACKET` → `LEFT_`）
  const cut = points.slice(0, 5).join("");
  return cut.endsWith("_") ? cut.slice(0, 4) : cut;
}
