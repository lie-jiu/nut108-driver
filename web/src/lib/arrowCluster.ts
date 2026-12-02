import type { KeyboardKey } from "../store/app";

/** 方向键组在布局里的包围盒（单位 U，y 向下）。 */
export interface ArrowCluster {
  left: number;
  right: number;
  top: number;
  /** 上箭头键右沿，用来定上段的收尾。 */
  upRight: number;
}

function near(a: number, b: number): boolean {
  return Math.abs(a - b) < 0.01;
}

/**
 * 从布局里认出方向键组：一颗左右都没有邻居的 1U 键（上箭头），
 * 正下方一排三颗 1U（左/下/右）。
 *
 * 只按「3×2 都是 1U」找会先撞上 Insert/Home/PgUp + Delete/End/PgDn 那块
 * 导航键区（它同样是个 3×2 方块），灯就画到键区中间去了。上箭头键左右留空
 * 才是方向键组独有的特征。认不出就返回 null。
 */
export function findArrowCluster(keys: KeyboardKey[]): ArrowCluster | null {
  const hasKey = (x: number, y: number): boolean =>
    keys.some((key) => key.w === 1 && key.h === 1 && near(key.x, x) && near(key.y, y));
  for (const key of keys) {
    if (key.w !== 1 || key.h !== 1) {
      continue;
    }
    if (hasKey(key.x - 1, key.y) || hasKey(key.x + 1, key.y)) {
      continue;
    }
    if (
      hasKey(key.x - 1, key.y + 1) &&
      hasKey(key.x, key.y + 1) &&
      hasKey(key.x + 1, key.y + 1)
    ) {
      return { left: key.x - 1, right: key.x + 2, top: key.y, upRight: key.x + 1 };
    }
  }
  return null;
}
