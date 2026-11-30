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

/** 键帽文字：去掉 `KC_` 前缀并压到 5 个字符。 */
export function shortKeyName(name: string): string {
  const trimmed = name.replace(/^KC_/, "");
  // 按 Unicode 码点截取：slice(0,5) 按 UTF-16 码元切，会劈开 emoji/代理对产生乱码。
  const points = Array.from(trimmed);
  return points.length > 5 ? points.slice(0, 5).join("") : trimmed;
}
