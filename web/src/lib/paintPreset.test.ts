import { describe, expect, it } from "vitest";

import type { HsColor } from "../api/types";
import { MATRIX_CELLS } from "./layout";
import { collectPaintCells, paintDraftFromCells } from "./paintPreset";

describe("上色预设数据转换", () => {
  it("只收集锁定格，未锁定格的灯效颜色不进预设", () => {
    // 模拟「首次从设备 RGB 记录 0 种下的草稿」：满格都是灯效颜色，但只有 3 格被锁定。
    const colors: HsColor[] = Array.from({ length: MATRIX_CELLS }, (_, cell) => ({
      h: (cell * 7) % 256,
      s: 220,
    }));
    const locked = new Array<boolean>(MATRIX_CELLS).fill(false);
    locked[10] = true;
    locked[12] = true;
    locked[146] = true;

    const cells = collectPaintCells(locked, colors);
    expect(cells).toEqual([
      { cell: 10, h: 70, s: 220 },
      { cell: 12, h: 84, s: 220 },
      { cell: 146, h: 254, s: 220 },
    ]);
  });

  it("没有锁定格时返回空预设（由调用方禁用保存）", () => {
    expect(collectPaintCells(new Array<boolean>(MATRIX_CELLS).fill(false), null)).toEqual([]);
  });

  it("锁定但草稿缺失时按黑色保存，保留锁定事实", () => {
    const locked = new Array<boolean>(MATRIX_CELLS).fill(false);
    locked[5] = true;
    expect(collectPaintCells(locked, null)).toEqual([{ cell: 5, h: 0, s: 0 }]);
  });

  it("应用预设只点亮预设格，其余格恢复未锁定与黑色", () => {
    const draft = paintDraftFromCells([
      { cell: 3, h: 0, s: 235 },
      { cell: 40, h: 128, s: 225 },
    ]);
    expect(draft.locked).toHaveLength(MATRIX_CELLS);
    expect(draft.colors).toHaveLength(MATRIX_CELLS);
    expect(draft.locked[3]).toBe(true);
    expect(draft.colors[3]).toEqual({ h: 0, s: 235 });
    expect(draft.locked[40]).toBe(true);
    expect(draft.colors[40]).toEqual({ h: 128, s: 225 });
    expect(draft.locked.filter(Boolean)).toHaveLength(2);
    expect(draft.colors[0]).toEqual({ h: 0, s: 0 });
  });

  it("忽略越界格号", () => {
    const draft = paintDraftFromCells([
      { cell: -1, h: 10, s: 10 },
      { cell: MATRIX_CELLS, h: 20, s: 20 },
      { cell: 7, h: 30, s: 30 },
    ]);
    expect(draft.locked.filter(Boolean)).toHaveLength(1);
    expect(draft.colors[7]).toEqual({ h: 30, s: 30 });
  });

  it("保存 → 还原往返一致", () => {
    const saved = [
      { cell: 0, h: 8, s: 220 },
      { cell: 126, h: 200, s: 255 },
    ];
    const draft = paintDraftFromCells(saved);
    const locked = draft.locked;
    // 草稿里多出未锁定格的颜色不影响收集结果。
    draft.colors[50] = { h: 99, s: 99 };
    expect(collectPaintCells(locked, draft.colors)).toEqual(saved);
  });
});
