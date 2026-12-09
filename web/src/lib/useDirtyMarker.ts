import { useEffect } from "react";

import { useWorkspace, type WorkspaceMode } from "../store/workspace";

/**
 * 把一个上下文的「草稿未写入」状态登记到导航上。
 *
 * 各 Dock 的草稿都活在组件或局部 store 里，离开上下文就没了；这里只负责把布尔值
 * 同步到 `workspace.dirtyModes`，ModeRail 才能画出脏点。卸载时清掉，避免留下假脏点。
 */
export function useDirtyMarker(mode: WorkspaceMode, dirty: boolean): void {
  const setDirty = useWorkspace((state) => state.setDirty);

  useEffect(() => {
    setDirty(mode, dirty);
    return () => {
      setDirty(mode, false);
    };
  }, [mode, dirty, setDirty]);
}
