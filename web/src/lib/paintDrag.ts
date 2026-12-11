/** 拖拽上色的数据格式：底栏色块 → 键帽 / 灯条。
 *
 * 浮层里的色块只响应点击（不可拖出），只有底栏这一处会写 dataTransfer。
 */
import type { HsColor } from "../api/types";

export const PAINT_MIME = "application/x-nut108-paint";

/** 删除色在 dataTransfer 里的标记。 */
export const PAINT_ERASE_VALUE = "erase";

export function serializePaintDrag(color: HsColor | null): string {
  return color ? JSON.stringify({ h: color.h, s: color.s }) : PAINT_ERASE_VALUE;
}

/** 解析拖拽数据；删除色返回 null，格式不对也返回 null。 */
export function parsePaintDrag(raw: string): HsColor | null {
  if (raw === PAINT_ERASE_VALUE) {
    return null;
  }
  try {
    const value = JSON.parse(raw) as Partial<HsColor>;
    if (
      typeof value.h === "number" &&
      Number.isInteger(value.h) &&
      value.h >= 0 &&
      value.h <= 255 &&
      typeof value.s === "number" &&
      Number.isInteger(value.s) &&
      value.s >= 0 &&
      value.s <= 255
    ) {
      return { h: value.h, s: value.s };
    }
  } catch {
    // 忽略损坏的数据
  }
  return null;
}

/** 这次拖拽是不是删除色（清掉该格上色）。 */
export function isEraseDrag(raw: string): boolean {
  return raw === PAINT_ERASE_VALUE;
}
