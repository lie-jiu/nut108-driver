import type { HsColor, PaintCell } from "../api/types";
import { MATRIX_CELLS } from "./layout";

/**
 * 从本地上色草稿收集「锁定格」。
 *
 * 只取 `locked[cell] === true` 的格；未锁定的格即使 `rgbDraft` 里有颜色（例如首次
 * 从设备 RGB 记录 0 种下的预览色），也不进预设——否则会把固件灯效颜色存进去。
 */
export function collectPaintCells(
  locked: readonly boolean[],
  colors: readonly HsColor[] | null | undefined,
): PaintCell[] {
  const cells: PaintCell[] = [];
  for (let cell = 0; cell < MATRIX_CELLS; cell += 1) {
    if (locked[cell] !== true) {
      continue;
    }
    const color = colors?.[cell] ?? { h: 0, s: 0 };
    cells.push({ cell, h: color.h, s: color.s });
  }
  return cells;
}

/** 把预设格子还原成 147 格草稿（未包含的格一律清空并解除锁定）。 */
export function paintDraftFromCells(cells: readonly PaintCell[]): {
  colors: HsColor[];
  locked: boolean[];
} {
  const colors = Array.from({ length: MATRIX_CELLS }, () => ({ h: 0, s: 0 }));
  const locked = new Array<boolean>(MATRIX_CELLS).fill(false);
  for (const cell of cells) {
    if (!Number.isInteger(cell.cell) || cell.cell < 0 || cell.cell >= MATRIX_CELLS) {
      continue;
    }
    colors[cell.cell] = { h: cell.h, s: cell.s };
    locked[cell.cell] = true;
  }
  return { colors, locked };
}
