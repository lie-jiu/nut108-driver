/**
 * 上色层与固件 `0x2F` 的桥接。
 *
 * 固件按 130 个逻辑灯位（109 键 + 21 侧灯锚点）寻址，UI 的草稿是 147 个矩阵格。
 * 这里负责把「矩阵格 + 锁定标记」压成 17 字节 mask 与 130 颗逻辑灯颜色。
 *
 * 坐标来源：
 * - 109 颗键的 `matrixCell → logicalLed` 由布局 fixture 直接给出；
 * - 21 个锚点固定是矩阵 126..146（第 6 行）→ 逻辑灯 109..129。
 * - 其余矩阵格没有灯位，留在草稿里但不参与显示。
 */
import type { HsColor } from "../api/types";
import { ANCHOR_COUNT, LOGICAL_LED_COUNT, MATRIX_CELLS } from "./layout";

export { ANCHOR_COUNT, LOGICAL_LED_COUNT };

export const PAINT_MASK_BYTES = 17;
export const ANCHOR_START_LOGICAL = 109;
export const ANCHOR_START_CELL = 126;

export interface PaintLayoutKey {
  matrixCell: number;
  logicalLed: number;
}

export interface PaintLayout {
  keys: PaintLayoutKey[];
}

export interface PaintLayerWire {
  /** 17 字节位图，bit i = 逻辑灯 i 锁定。 */
  mask: number[];
  /** 130 颗逻辑灯的 H/S。 */
  colors: HsColor[];
  /** 实际可寻址的锁定灯数（147 格里有些没有灯位）。 */
  lockedAddressable: number;
}

export function emptyPaintLocked(): boolean[] {
  return new Array<boolean>(MATRIX_CELLS).fill(false);
}

export function emptyPaintColors(): HsColor[] {
  return Array.from({ length: MATRIX_CELLS }, () => ({ h: 0, s: 0 }));
}

export function buildPaintLayer(
  layout: PaintLayout,
  locked: boolean[],
  colors: HsColor[],
): PaintLayerWire {
  const mask = new Array<number>(PAINT_MASK_BYTES).fill(0);
  const logical = Array.from({ length: LOGICAL_LED_COUNT }, () => ({ h: 0, s: 0 }));
  let lockedAddressable = 0;

  function set(cell: number, logicalLed: number): void {
    if (!locked[cell] || logicalLed < 0 || logicalLed >= LOGICAL_LED_COUNT) {
      return;
    }
    const byteIndex = logicalLed >> 3;
    mask[byteIndex] = (mask[byteIndex] ?? 0) | (1 << (logicalLed & 7));
    logical[logicalLed] = colors[cell] ?? { h: 0, s: 0 };
    lockedAddressable += 1;
  }

  for (const key of layout.keys) {
    set(key.matrixCell, key.logicalLed);
  }
  for (let index = 0; index < ANCHOR_COUNT; index += 1) {
    set(ANCHOR_START_CELL + index, ANCHOR_START_LOGICAL + index);
  }

  return { mask, colors: logical, lockedAddressable };
}

/** 某一逻辑灯是否在 17 字节 mask 里被锁定。 */
export function isLogicalLedLocked(mask: number[] | null, logicalLed: number): boolean {
  if (!mask || logicalLed < 0 || logicalLed >= LOGICAL_LED_COUNT) {
    return false;
  }
  return ((mask[logicalLed >> 3] ?? 0) & (1 << (logicalLed & 7))) !== 0;
}

/**
 * HS + 全局亮度 → RGB，与固件上色层逐位一致。
 *
 * 固件走 `signalrgb_paint_overlay()` → `banroku/qmk_firmware` 的 `hsv_to_rgb()`：
 * - `H=0,S=0` 黑、`H=1,S=1` 白（逐键记录口径，先于 HSV 特判）；
 * - `S=0` 在 QMK 里一律出白，`V=0` 一律黑；
 * - 其余按整数区域法：`region = H*6/255`、`remainder = (2H - 85*region)*3`，
 *   通道用 `>> 8`（除以 256）收尾。`H=255` 落在 region 6，与 region 0 同分支。
 *
 * 别换成浮点 `s/255` + `Math.round`：两者最多差 2 级，`H` 低、`S` 极小时
 * （`H=0,S=2,V=180` → 固件 `(180,178,177)`，浮点法 `(180,179,179)`）肉眼
 * 比得出来。更别用上古的 `region = H/43` 版本——那个会差到 16 级。
 */
export function hsToRgb(hs: HsColor, value: number): [number, number, number] {
  const v = Math.max(0, Math.min(255, Math.round(value)));
  const s = Math.max(0, Math.min(255, hs.s));
  if (hs.h === 0 && hs.s === 0) {
    return [0, 0, 0];
  }
  if (hs.h === 1 && hs.s === 1) {
    return [v, v, v];
  }
  if (s === 0 || v === 0) {
    return [v, v, v];
  }
  const h = Math.max(0, Math.min(255, hs.h));
  const region = Math.floor((h * 6) / 255);
  const remainder = (h * 2 - region * 85) * 3;
  const p = (v * (255 - s)) >> 8;
  const q = (v * (255 - ((s * remainder) >> 8))) >> 8;
  const t = (v * (255 - ((s * (255 - remainder)) >> 8))) >> 8;
  switch (region) {
    case 1:
      return [q, v, p];
    case 2:
      return [p, v, t];
    case 3:
      return [p, q, v];
    case 4:
      return [t, p, v];
    case 5:
      return [v, p, q];
    default:
      // region 0 与 6（H=255）同分支，和固件的 `case 6: case 0:` 一致。
      return [v, t, p];
  }
}

/**
 * 固件的 `RGB_MATRIX_MAXIMUM_BRIGHTNESS`
 * （`keyboards/leku/nut108/keyboard.json` 里 `lighting.max_brightness`）。
 *
 * 上色层吐的是 `hsv.v`（0–102），不是 VIA 亮度（0–255）。
 */
export const PAINT_MAX_BRIGHTNESS = 102;

/**
 * VIA 亮度（0–255，即 `lighting.brightness` 读回值）→ 固件 `hsv.v`。
 *
 * 固件写入时是 `v = (b * 102) >> 8`（QMK `scale8`），读回时是
 * `b = floor(v * 255 / 102)`，所以从读回值反推要用 `round(b * 102 / 255)`。
 * 2026-12-05 真机（69.2.0）实测 `h=1,s=1` 白键：b 177/87/252/35/100/127/197
 * → v 71/35/101/14/40/51/79，全部吻合。
 *
 * 直接把 VIA 亮度当 `v` 用会让锁定键亮约 2.5 倍（b=180 → 真机 71，不是 180）。
 */
export function paintValueFromBrightness(brightness: number): number {
  const b = Math.max(0, Math.min(255, Math.round(brightness)));
  return Math.round((b * PAINT_MAX_BRIGHTNESS) / 255);
}
