import { useEffect, useState } from "react";

import { useModeSwitch } from "../features/lighting/useModeSwitch";
import { MacroPanel } from "../features/macros/MacroPanel";
import { WriteWarningDialog } from "../components/WriteWarning";
import { usePaintLayerSync } from "../features/paint/usePaintLayerSync";
import { SettingsDrawer } from "../features/settings/SettingsDrawer";
import type { SettingsSection } from "../features/settings/sections";
import { useApp } from "../store/app";
import { useWorkspace, WORKSPACE_MODES } from "../store/workspace";
import { keycodeOfCode, snakeKeyForKeycode } from "../lib/snakeKeys";
import { hasWebgl } from "../lib/webgl";
import { ConfirmDialog } from "../ui/ConfirmDialog";
import { ToastHost } from "../ui/Toast";
import { TooltipProvider } from "../ui/Tooltip";
import { Dock } from "./Dock";
import { Stage } from "./Stage";
import { TopBar } from "./TopBar";

/**
 * 工作台外壳：顶栏 → 3D 舞台（含综合检查器浮层）→ 底部配置坞。
 *
 * 顶部模式导航已移除：模式收进底栏的折叠式选择器，改键/上色在舞台右侧综合浮层，
 * 上色预设/设备/刷机迁入设置抽屉，宏是独立浮层。
 */
export function AppShell() {
  const bootstrap = useApp((state) => state.bootstrap);
  const setSelectedKey = useWorkspace((state) => state.setSelectedKey);
  const keepLivePreview = useWorkspace((state) => state.keepLivePreview);
  const setMacroOpen = useWorkspace((state) => state.setMacroOpen);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("general");
  const webglAvailable = hasWebgl();
  const switchMode = useModeSwitch();

  // 上色层是独立图层，必须常驻：动态灯效/律动下也要保持锁定键颜色。
  usePaintLayerSync();

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  // 「保持开启实时预览」：设备就绪且没有律动/贪吃蛇接管时，自动把预览拉回来。
  const ledPreview = useApp((state) => state.ledPreview);
  const deviceState = useApp((state) => state.snapshot.state);
  const capabilities = useApp((state) => state.capabilities);
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const snakeRunning = useApp((state) => state.snake.running);
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const setLedPreview = useApp((state) => state.setLedPreview);

  useEffect(() => {
    if (!keepLivePreview) {
      return;
    }
    if (
      ledPreview ||
      deviceState !== "ready" ||
      rhythmRunning ||
      snakeRunning ||
      capabilities?.supports_led_readback !== true
    ) {
      return;
    }
    void setLedPreview(true);
  }, [
    keepLivePreview,
    ledPreview,
    deviceState,
    rhythmRunning,
    snakeRunning,
    capabilities?.supports_led_readback,
    setLedPreview,
  ]);

  // Ctrl/⌘ + 1…3 切模式；输入框里不抢键。
  useEffect(() => {
    function onKey(event: KeyboardEvent): void {
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) {
        return;
      }
      // 认物理键位而不是字符：AZERTY 上 Ctrl+1 的 `event.key` 是 `&`，用 key 判会失灵。
      const match = /^Digit([1-3])$/.exec(event.code);
      if (!match) {
        return;
      }
      const target = event.target as HTMLElement | null;
      if (
        target &&
        (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))
      ) {
        return;
      }
      // 模态框开着时不切上下文：写设备的确认框不该被快捷键从底下掀掉。
      // `[data-modal]` 由 `ui/Dialog.tsx` 打在模态内容上（Popover 不标，普通弹层不受影响）。
      if (document.querySelector("[data-modal]") !== null) {
        return;
      }
      const next = WORKSPACE_MODES[Number(match[1]) - 1];
      if (!next) {
        return;
      }
      event.preventDefault();
      void switchMode(next);
    }
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, [switchMode]);

  // 贪吃蛇运行中：按物理键 = 放苹果。用设备当前键位表把 HID usage 反查成
  // 矩阵格；宽键不在游戏网格里，输入框/滑块获得焦点时不抢键。
  useEffect(() => {
    if (!snakeRunning || !layout || !keymap) {
      return;
    }
    const currentLayout = layout;
    const currentKeymap = keymap;
    function onKey(event: KeyboardEvent): void {
      if (event.repeat || event.ctrlKey || event.altKey || event.metaKey) {
        return;
      }
      const target = event.target as HTMLElement | null;
      if (
        target &&
        (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))
      ) {
        return;
      }
      if (document.querySelector("[data-modal]") !== null) {
        return;
      }
      const keycode = keycodeOfCode(event.code);
      if (keycode === null) {
        return;
      }
      // 游戏期间吞掉按键，避免空格/回车误触底栏按钮或触发浏览器快捷键。
      event.preventDefault();
      const key = snakeKeyForKeycode(currentLayout, currentKeymap, keycode);
      if (!key || key.logicalLed < 0) {
        return;
      }
      void useApp.getState().setSnakeFood(key.logicalLed);
    }
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, [snakeRunning, layout, keymap]);

  // 窗口最小化/被遮住时暂停常驻 CSS 动画：WebView2 在后台仍会继续合成。
  useEffect(() => {
    const apply = () => {
      document.documentElement.classList.toggle("animations-paused", document.hidden);
    };
    apply();
    document.addEventListener("visibilitychange", apply);
    return () => {
      document.removeEventListener("visibilitychange", apply);
    };
  }, []);

  // Esc：先关设置抽屉，再取消选中键（宏/装饰灯浮层自己处理）。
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

  function openSettings(section?: SettingsSection): void {
    if (section) {
      setSettingsSection(section);
    }
    setSettingsOpen(true);
  }

  return (
    <TooltipProvider>
      <div className="app-shell flex h-full flex-col bg-page text-ink">
        {/* 视觉上不出现，但给屏幕阅读器一个页面级标题，抽屉里的标题才有上级 */}
        <h1 className="sr-only">NUT108 键盘工作台</h1>
        <TopBar
          webglAvailable={webglAvailable}
          onOpenSettings={openSettings}
          onOpenMacros={() => {
            setMacroOpen(true);
          }}
        />
        <main className="workspace flex min-h-0 flex-1 flex-col">
          <Stage />
          <Dock />
        </main>

        <SettingsDrawer
          open={settingsOpen}
          section={settingsSection}
          onSectionChange={setSettingsSection}
          onClose={() => {
            setSettingsOpen(false);
          }}
        />
        <MacroPanel />
        <WriteWarningDialog />
        <ConfirmDialog />
        <ToastHost />
      </div>
    </TooltipProvider>
  );
}
