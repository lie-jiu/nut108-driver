import { createTheme, MantineProvider } from "@mantine/core";
import "@mantine/core/styles.css";
import { useCallback, useEffect, useMemo, useState } from "react";

import { ConfirmDialog } from "./components/ConfirmDialog";
import { KeyInspector } from "./components/KeyInspector";
import { KeyboardStage } from "./components/KeyboardStage";
import { LightingBar } from "./components/LightingBar";
import { MacroDrawer } from "./components/MacroDrawer";
import { SettingsDrawer } from "./components/SettingsDrawer";
import { Toast } from "./components/Toast";
import { WorkspaceBar } from "./components/WorkspaceBar";
import { FALLBACK_LAYOUT } from "./lib/fallbackLayout";
import { keycapTone } from "./lib/keycapTheme";
import { hsToCss, hsToHsl, shortKeyName } from "./lib/layout";
import {
  allLightingModes,
  effectOfMode,
  type LightingModeKey,
} from "./lib/lightingModes";
import { accentShades, themeOf, type ThemeDefinition } from "./lib/theme";
import { findKeyByIndex, useApp, type KeyboardKey } from "./store/app";
import { useLivePreviewActive, useLivePreviewInfo } from "./store/liveFrame";
import { useWorkspace } from "./store/workspace";
import "./styles.css";

/**
 * Mantine 主题从 `lib/theme.ts` 派生：primaryColor 的 10 阶由 accent 生成，
 * 换主题时整棵 Mantine 树跟着换，不再有第二套硬编码色。
 */
function mantineThemeOf(theme: ThemeDefinition) {
  return createTheme({
    fontFamily:
      '"Fira Sans", "Noto Sans SC", "Segoe UI Variable Display", "Segoe UI", "Microsoft YaHei", system-ui, sans-serif',
    primaryColor: "nut",
    primaryShade: 6,
    autoContrast: true,
    colors: {
      nut: accentShades(theme.palette.accent),
    },
    defaultRadius: "sm",
    headings: { fontWeight: "400" },
  });
}

const IDLE_KEY_COLOR = "#30333a";
const IDLE_KEY_HSL: [number, number, number] = [0.58, 0.05, 0.18];
const ANCHOR_START = 126;
const ANCHOR_COUNT = 21;

function anchorColorsOf(
  cells: Array<{ h: number; s: number }> | null,
  paintLocked: boolean[] | null = null,
  paintColors: Array<{ h: number; s: number }> | null = null,
  paintEnabled = false,
): string[] {
  const hasPaintedAnchor =
    paintEnabled &&
    paintLocked !== null &&
    Array.from({ length: ANCHOR_COUNT }, (_, index) => paintLocked[ANCHOR_START + index]).some(
      Boolean,
    );
  // 没有基础帧色、也没有锁定锚点时返回空数组，交给 3D 的默认彩虹/空闲色；
  // 否则会把整条侧灯条刷成黑色。
  if (!cells && !hasPaintedAnchor) {
    return [];
  }
  return Array.from({ length: ANCHOR_COUNT }, (_, index) => {
    const cell = ANCHOR_START + index;
    const color =
      paintEnabled && paintLocked?.[cell]
        ? paintColors?.[cell]
        : cells?.[cell];
    if (!color || color.s === 0) {
      return "#1a1a1a";
    }
    const hue = (color.h / 255) * 360;
    const sat = Math.max(0.45, (color.s / 255) * 100);
    return `hsl(${Math.round(hue)} ${Math.round(sat)}% 58%)`;
  });
}

/**
 * 实时预览徽章。自己订阅完整 info：fps 每 400 ms 都可能变，挂在 App 上会把整棵树
 * 一起重渲染；App 只订阅 active 布尔，两者共用同一个 400 ms 轮询器。
 */
function LivePreviewBadge() {
  const livePreview = useLivePreviewInfo();
  /*
   * 只播报「开了 + 来源」，fps 每帧都在变，留给视觉不播报，
   * 免得和 boot-pill / Toast 抢同一个 live region。
   */
  return (
    <div className="live-preview-badge" data-testid="live-preview-badge">
      <span role="status" aria-atomic="true" className="sr-only">
        实时灯效已开启，来源：
        {livePreview.source === "readback" ? "固件回读" : "律动镜像"}
      </span>
      <span aria-hidden="true">
        实时灯效 · {livePreview.source === "readback" ? "固件回读" : "律动镜像"} ·{" "}
        {livePreview.fps} fps
      </span>
    </div>
  );
}

/**
 * 单页工作台：3D 键盘常驻，改键面板、灯效栏、宏抽屉与设置抽屉
 * 都以浮层叠加，不做页面跳转。设备未连接时用打包布局照常渲染模型。
 */
export default function App() {
  const ready = useApp((state) => state.ready);
  const bootstrap = useApp((state) => state.bootstrap);
  const connectedLayout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const lighting = useApp((state) => state.lighting);
  const rgb = useApp((state) => state.rgb);
  const snapshot = useApp((state) => state.snapshot);

  const viewMode = useWorkspace((state) => state.viewMode);
  const setViewMode = useWorkspace((state) => state.setViewMode);
  const themeId = useWorkspace((state) => state.themeId);
  const reduceMotion = useWorkspace((state) => state.reduceMotion);
  const autoFocus = useWorkspace((state) => state.autoFocus);
  const showHints = useWorkspace((state) => state.showHints);
  const lightingMode = useWorkspace((state) => state.lightingMode);
  const setLightingMode = useWorkspace((state) => state.setLightingMode);
  const selectedKey = useWorkspace((state) => state.selectedKey);
  const setSelectedKey = useWorkspace((state) => state.setSelectedKey);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const paintColor = useWorkspace((state) => state.paintColor);
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);

  const [settingsOpen, setSettingsOpen] = useState(false);
  const [macroOpen, setMacroOpen] = useState(false);

  // 主题：Mantine 树与 CSS 变量都跟着 themeId 走，CSS 变量由 data-theme 驱动。
  const activeTheme = useMemo(() => themeOf(themeId), [themeId]);
  const mantineTheme = useMemo(() => mantineThemeOf(activeTheme), [activeTheme]);

  useEffect(() => {
    document.documentElement.dataset.theme = activeTheme.id;
  }, [activeTheme]);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  const layout = connectedLayout ?? FALLBACK_LAYOUT;

  // 当前设备效果不在官方 16 项里时也要出现在模式清单里，保证能显示、能回写。
  const modes = useMemo(
    () => allLightingModes([lighting?.effect, effectOfMode(lightingMode)]),
    [lighting?.effect, lightingMode],
  );

  const painting = lightingMode === "paint";
  const displayRgb = painting ? (rgbDraft ?? rgb) : null;
  const deviceReady = snapshot.state === "ready";

  const nameByRaw = useMemo(
    () => new Map(keycodes.map((entry) => [entry.raw, entry.name])),
    [keycodes],
  );

  const labelOf = useCallback(
    (key: KeyboardKey): string => {
      const raw = keymap?.keycodes[key.matrixCell] ?? null;
      if (raw === null) {
        return "";
      }
      const name = nameByRaw.get(raw);
      if (!name || name === "KC_NO") {
        return "";
      }
      return shortKeyName(name);
    },
    [keymap, nameByRaw],
  );

  const colorOf = useCallback(
    (key: KeyboardKey): string => {
      if (paintEnabled && paintLocked[key.matrixCell]) {
        return hsToCss(rgbDraft?.[key.matrixCell] ?? paintColor);
      }
      const cell = displayRgb?.[key.matrixCell];
      return cell ? hsToCss(cell) : IDLE_KEY_COLOR;
    },
    [displayRgb, paintEnabled, paintLocked, rgbDraft, paintColor],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      if (paintEnabled && paintLocked[key.matrixCell]) {
        return hsToHsl(rgbDraft?.[key.matrixCell] ?? paintColor);
      }
      const cell = displayRgb?.[key.matrixCell];
      return cell ? hsToHsl(cell) : IDLE_KEY_HSL;
    },
    [displayRgb, paintEnabled, paintLocked, rgbDraft, paintColor],
  );

  // 灯条纹理按内容复用：涂一颗键也会让 displayRgb 换新数组，但 21 个锚点色没变。
  // 用内容 key 做记忆，内容相同就返回同一份数组，Case 不会 dispose 再重建 4 张纹理。
  const anchorKey = anchorColorsOf(
    displayRgb,
    paintLocked,
    rgbDraft,
    paintEnabled,
  ).join("\u0000");
  const anchorColors = useMemo(
    () => (anchorKey === "" ? [] : anchorKey.split("\u0000")),
    [anchorKey],
  );

  // 实时预览：3D 光晕在 useFrame 里直接读 store；2D 回退由 Keyboard2D 自己按 10 fps 取帧色。
  // 这里只订阅 active 布尔，fps/source 交给 LivePreviewBadge 自己订阅。
  const liveActive = useLivePreviewActive();

  // 涂色模式下草稿与设备记录不同的键加一圈标记；其他模式不打扰视线。
  const markOf = useCallback(
    (key: KeyboardKey): boolean => {
      if (!painting || !rgbDraft || !rgb) {
        return false;
      }
      const draft = rgbDraft[key.matrixCell];
      const saved = rgb[key.matrixCell];
      if (!draft || !saved) {
        return false;
      }
      return draft.h !== saved.h || draft.s !== saved.s;
    },
    [painting, rgbDraft, rgb],
  );

  const handleSelect = useCallback(
    (keyIndex: number) => {
      const workspace = useWorkspace.getState();
      workspace.setSelectedKey(keyIndex);
      if (workspace.lightingMode === "paint" && workspace.rgbDraft) {
        const key = findKeyByIndex(layout, keyIndex);
        if (key) {
          workspace.paintKey(key.matrixCell);
        }
      }
    },
    [layout],
  );

  const handleModeChange = useCallback(
    (next: LightingModeKey) => {
      setLightingMode(next);
    },
    [setLightingMode],
  );

  useEffect(() => {
    function onKey(event: KeyboardEvent): void {
      if (event.key !== "Escape" || settingsOpen) {
        return;
      }
      if (macroOpen) {
        setMacroOpen(false);
        return;
      }
      setSelectedKey(null);
    }
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
    };
  }, [macroOpen, settingsOpen, setSelectedKey]);

  const selectedName = useMemo(() => {
    if (!keymap || selectedKey === null) {
      return null;
    }
    const key = findKeyByIndex(layout, selectedKey);
    if (!key) {
      return null;
    }
    const raw = keymap.keycodes[key.matrixCell] ?? 0;
    return nameByRaw.get(raw) ?? null;
  }, [keymap, selectedKey, layout, nameByRaw]);

  const hint = !deviceReady
    ? "未连接 · 当前是预览模式；顶部「连接键盘」后即可写入。"
    : painting
      ? "点键帽即涂色并锁定；上色层实时下发，动态灯效/律动不会改掉这些键。"
      : lightingMode === "rhythm"
        ? "音乐律动由系统输出回环驱动；底栏可启停、暂停和调参。"
        : selectedKey === null
          ? "点键帽选中，或用方向键在画布上移动；灯效在底栏切换，宏在右下角展开。"
          : `已选中 ${selectedName ? selectedName.replace(/^KC_/, "") : `键位 ${selectedKey}`}；右侧可改功能，Esc 回到全景。`;

  return (
    <MantineProvider defaultColorScheme="dark" theme={mantineTheme}>
      <div className="app-shell">
        {/* 视觉上不出现，但给屏幕阅读器一个页面级标题，抽屉里的 h1 才有上级 */}
        <h1 className="sr-only">NUT108 键盘工作台</h1>
        <WorkspaceBar
          onOpenSettings={() => {
            setMacroOpen(false);
            setSettingsOpen(true);
          }}
        />

        <main className="workspace">
          <div className="stage-zone">
            <KeyboardStage
              layout={layout}
              selected={selectedKey}
              onSelect={handleSelect}
              colorOf={colorOf}
              live={liveActive}
              labelOf={labelOf}
              colorOfHsl={colorOfHsl}
              {...(painting ? {} : { toneOf: keycapTone })}
              {...(painting ? { markOf } : {})}
              anchorColors={anchorColors}
              arrowLightColor={arrowLightColor}
              view={viewMode}
              onViewChange={setViewMode}
              autoFocus={autoFocus && !painting}
              reducedMotion={reduceMotion}
            />

            {!ready ? (
              <div className="boot-pill" role="status">
                正在读取设备数据… 3D 模型可先预览
              </div>
            ) : null}

            {liveActive ? <LivePreviewBadge /> : null}

            {showHints ? <div className="stage-hint-bar">{hint}</div> : null}

            {/* 涂色模式点键是为了上色，不弹改键面板；否则每次涂色都挡住半屏。 */}
            {painting ? null : <KeyInspector />}
          </div>

          <LightingBar mode={lightingMode} modes={modes} onModeChange={handleModeChange} />
        </main>

        <MacroDrawer
          open={macroOpen}
          onToggle={() => {
            setMacroOpen((value) => !value);
          }}
        />

        <SettingsDrawer
          open={settingsOpen}
          onClose={() => {
            setSettingsOpen(false);
          }}
        />

        <ConfirmDialog />
        <Toast />
      </div>
    </MantineProvider>
  );
}
