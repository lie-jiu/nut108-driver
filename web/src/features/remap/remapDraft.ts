import { useMemo } from "react";
import { create } from "zustand";

import { useApp } from "../../store/app";

interface RemapDraftState {
  /** 正在编辑的层（0 基）。 */
  layer: number;
  /** 矩阵槽位 → 键码草稿；不落盘，写入成功后清空。 */
  draft: Map<number, number>;
  setLayer: (layer: number) => void;
  pick: (cell: number, raw: number) => void;
  /** 恢复到某个键码；传 null 表示撤销这一格的草稿。 */
  restore: (cell: number, raw: number | null) => void;
  clear: () => void;
}

/**
 * 改键草稿：按键检查器（选功能）与配置坞（层 / 应用）共用同一份状态，
 * 不放进 workspace 持久化存储 —— 草稿没写入前不该跨会话保留。
 */
export const useRemapDraft = create<RemapDraftState>((set) => ({
  layer: 0,
  draft: new Map(),
  setLayer: (layer) => {
    set({ layer, draft: new Map() });
  },
  pick: (cell, raw) => {
    set((state) => {
      const next = new Map(state.draft);
      next.set(cell, raw);
      return { draft: next };
    });
  },
  restore: (cell, raw) => {
    set((state) => {
      const next = new Map(state.draft);
      if (raw === null) {
        next.delete(cell);
      } else {
        next.set(cell, raw);
      }
      return { draft: next };
    });
  },
  clear: () => {
    set({ draft: new Map() });
  },
}));

/** 草稿里真正与设备当前层不同的键位数（与原「N 处待写入」口径一致）。 */
export function useRemapChanged(): number {
  const keymap = useApp((state) => state.keymap);
  const layer = useRemapDraft((state) => state.layer);
  const draft = useRemapDraft((state) => state.draft);
  return useMemo(() => {
    if (!keymap) {
      return 0;
    }
    const cells = keymap.rows * keymap.cols;
    const start = layer * cells;
    let count = 0;
    for (const [cell, raw] of draft) {
      if (keymap.keycodes[start + cell] !== raw) {
        count += 1;
      }
    }
    return count;
  }, [keymap, layer, draft]);
}
