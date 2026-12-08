import { useEffect, useState } from "react";

import { DfuPage } from "../features/device/DfuPage";
import { usePaintLayerSync } from "../features/paint/usePaintLayerSync";
import { SettingsDrawer } from "../features/settings/SettingsDrawer";
import { useApp } from "../store/app";
import { useWorkspace } from "../store/workspace";
import { hasWebgl } from "../lib/webgl";
import { ConfirmDialog } from "../ui/ConfirmDialog";
import { ToastHost } from "../ui/Toast";
import { TooltipProvider } from "../ui/Tooltip";
import { Dock } from "./Dock";
import { ModeRail } from "./ModeRail";
import { Stage } from "./Stage";
import { TopBar } from "./TopBar";

/**
 * 工作台 2.0 外壳：顶栏 → 模式导航 → 3D 舞台 → 底部配置坞。
 * 控件上下分布，键盘（长方形）横向占满中间，窗口视觉均衡。
 *
 * 刷机是唯一例外：它需要整屏放操作面板与引导，进入 `dfu` 上下文时用 `DfuPage`
 * 顶掉「舞台 + 配置坞」，而不是塞进 34vh 的配置坞里。
 */
export function AppShell() {
  const bootstrap = useApp((state) => state.bootstrap);
  const mode = useWorkspace((state) => state.mode);
  const setSelectedKey = useWorkspace((state) => state.setSelectedKey);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const webglAvailable = hasWebgl();

  // 上色层是独立图层，必须常驻：动态灯效/律动下也要保持锁定键颜色。
  usePaintLayerSync();

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  // Esc：先关设置抽屉，再取消选中键。
  useEffect(() => {
    function onKey(event: KeyboardEvent): void {
      if (event.key !== "Escape") {
        return;
      }
      if (settingsOpen) {
        return;
      }
      setSelectedKey(null);
    }
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
    };
  }, [settingsOpen, setSelectedKey]);

  return (
    <TooltipProvider>
      <div className="app-shell flex h-full flex-col bg-page text-ink">
        {/* 视觉上不出现，但给屏幕阅读器一个页面级标题，抽屉里的标题才有上级 */}
        <h1 className="sr-only">NUT108 键盘工作台</h1>
        <TopBar
          webglAvailable={webglAvailable}
          onOpenSettings={() => {
            setSettingsOpen(true);
          }}
        />
        <ModeRail />
        <main className="workspace flex min-h-0 flex-1 flex-col">
          {mode === "dfu" ? (
            <DfuPage />
          ) : (
            <>
              <Stage />
              <Dock />
            </>
          )}
        </main>

        <SettingsDrawer
          open={settingsOpen}
          onClose={() => {
            setSettingsOpen(false);
          }}
        />
        <ConfirmDialog />
        <ToastHost />
      </div>
    </TooltipProvider>
  );
}
