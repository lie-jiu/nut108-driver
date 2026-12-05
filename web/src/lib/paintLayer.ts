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
