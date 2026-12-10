import { useEffect } from "react";

import { useWorkspace, type WorkspaceMode } from "../store/workspace";

/**
 * 把一个上下文的「草稿未写入」状态登记到导航上。
 *
 * 各 Dock 的草稿有的活在组件局部 state，有的活在独立 store（`remapDraft` /
 * `workspace.rgbDraft`）。前者随 Dock 卸载一起消失，后者卸载后还在——所以卸载时
 * 要不要清脏点必须由调用方按草稿的实际寿命来定，不能一刀切：
 *
 * - `keepAfterUnmount = false`（组件局部草稿）：卸载即草稿没了，清掉，避免留假脏点；
 * - `keepAfterUnmount = true`（store 草稿）：草稿活过卸载，脏点必须留着——否则切到
 *   别的上下文就看不见「这边还有没写入的改动」，正好丢掉这个特性存在的意义。
 *   这类上下文由 `dirty` 自身变回 false（草稿清空 / 写回设备）来收尾。
 */
export function useDirtyMarker(
  mode: WorkspaceMode,
  dirty: boolean,
  keepAfterUnmount: boolean,
): void {
  const setDirty = useWorkspace((state) => state.setDirty);

  useEffect(() => {
    setDirty(mode, dirty);
  }, [mode, dirty, setDirty]);

  // 只有「草稿随卸载消失」的上下文才在卸载时清；其余留给 `dirty=false` 收尾。
  useEffect(() => {
    if (keepAfterUnmount) {
      return;
    }
    return () => {
      setDirty(mode, false);
    };
  }, [mode, keepAfterUnmount, setDirty]);
}
