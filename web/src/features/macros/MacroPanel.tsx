import { useEffect } from "react";

import { useWorkspace } from "../../store/workspace";
import { CloseIcon } from "../../ui/icons";
import { IconButton } from "../../ui/IconButton";
import { DockMacros } from "./DockMacros";

/** 宏浮层：遮罩 + 居中大面板；Esc / 点遮罩关闭。入口在顶栏设置按钮左边。 */
export function MacroPanel() {
  const open = useWorkspace((state) => state.macroOpen);
  const setMacroOpen = useWorkspace((state) => state.setMacroOpen);

  useEffect(() => {
    if (!open) {
      return;
    }
    function onKey(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        setMacroOpen(false);
      }
    }
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
    };
  }, [open, setMacroOpen]);

  if (!open) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 z-[var(--z-dialog)] flex items-center justify-center bg-black/50 p-4"
      data-testid="macro-panel"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          setMacroOpen(false);
        }
      }}
    >
      <div className="flex max-h-[min(680px,90vh)] w-[min(1040px,94vw)] flex-col overflow-hidden rounded-card border border-stroke-strong bg-surface-1 shadow-3">
        <header className="flex shrink-0 items-center justify-between gap-3 border-b border-stroke px-4 py-2.5">
          <div className="flex min-w-0 flex-col leading-tight">
            <h2 className="text-base text-ink">宏编辑器</h2>
            <span className="text-xs text-faint">
              写入会覆盖设备上的全部宏槽位；入口固定在顶栏右上角。
            </span>
          </div>
          <IconButton
            label="关闭宏编辑器"
            size="sm"
            data-testid="macro-panel-close"
            onClick={() => {
              setMacroOpen(false);
            }}
          >
            <CloseIcon size={16} />
          </IconButton>
        </header>
        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">
          <DockMacros />
        </div>
      </div>
    </div>
  );
}
