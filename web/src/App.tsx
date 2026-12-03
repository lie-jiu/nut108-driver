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
import { findKeyByIndex, useApp, type KeyboardKey } from "./store/app";
import { useLiveKeyColors, useLivePreviewInfo } from "./store/liveFrame";
import { useWorkspace } from "./store/workspace";
import "./styles.css";

/** VIA 的暖色系：深棕底 + 浅灰菜单 + 蜜桃色 accent。 */
const theme = createTheme({
  fontFamily:
    '"Fira Sans", "Segoe UI Variable Display", "Segoe UI", "Microsoft YaHei", system-ui, sans-serif',
  primaryColor: "nut",
  colors: {
    nut: [
      "#fdf1ed",
      "#f9e0d8",
      "#f3c6b9",
      "#efb4a8",
      "#e99e8f",
      "#dd8878",
      "#c97263",
      "#a95b4d",
      "#7f4338",
      "#552c25",
    ],
  },
  defaultRadius: "sm",
  headings: { fontWeight: "400" },
});

const IDLE_KEY_COLOR = "#30333a";
const IDLE_KEY_HSL: [number, number, number] = [0.58, 0.05, 0.18];
const ANCHOR_START = 126;
const ANCHOR_COUNT = 21;

function anchorColorsOf(cells: Array<{ h: number; s: number }> | null): string[] {
  if (!cells) {
    return [];
  }
  return Array.from({ length: ANCHOR_COUNT }, (_, index) => {
    const color = cells[ANCHOR_START + index];
    if (!color || color.s === 0) {
      return "#1a1a1a";
    }
    const hue = (color.h / 255) * 360;
    const sat = Math.max(0.45, (color.s / 255) * 100);
    return `hsl(${Math.round(hue)} ${Math.round(sat)}% 58%)`;
  });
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
  const reduceMotion = useWorkspace((state) => state.reduceMotion);
  const autoFocus = useWorkspace((state) => state.autoFocus);
  const showHints = useWorkspace((state) => state.showHints);
  const lightingMode = useWorkspace((state) => state.lightingMode);
  const setLightingMode = useWorkspace((state) => state.setLightingMode);
  const selectedKey = useWorkspace((state) => state.selectedKey);
  const setSelectedKey = useWorkspace((state) => state.setSelectedKey);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);

  const [settingsOpen, setSettingsOpen] = useState(false);
  const [macroOpen, setMacroOpen] = useState(false);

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
      const cell = displayRgb?.[key.matrixCell];
      return cell ? hsToCss(cell) : IDLE_KEY_COLOR;
    },
    [displayRgb],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      const cell = displayRgb?.[key.matrixCell];
      return cell ? hsToHsl(cell) : IDLE_KEY_HSL;
    },
    [displayRgb],
  );

  const anchorColors = useMemo(() => anchorColorsOf(displayRgb), [displayRgb]);

  // 实时预览：3D 光晕在 useFrame 里直接读 store；这里只给 2D 回退低频取色。
  const liveKeyColors = useLiveKeyColors();
  const livePreview = useLivePreviewInfo();
  const liveColorOf = useCallback(
    (key: KeyboardKey): string => {
      const liveRgb = liveKeyColors?.[key.keyIndex];
      if (!liveRgb || (liveRgb[0] === 0 && liveRgb[1] === 0 && liveRgb[2] === 0)) {
        return colorOf(key);
      }
      return `rgb(${liveRgb[0]} ${liveRgb[1]} ${liveRgb[2]})`;
    },
    [liveKeyColors, colorOf],
  );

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
      ? "点键帽即用画笔颜色涂色；改完在底栏点「写入 147 格」才落盘。"
      : lightingMode === "rhythm"
        ? "音乐律动由系统输出回环驱动；底栏可启停、暂停和调参。"
        : selectedKey === null
          ? "点键帽选中并聚焦；灯效在底栏切换，宏在右下角展开。"
          : `已选中 ${selectedName ? selectedName.replace(/^KC_/, "") : `键位 ${selectedKey}`}；右侧可改功能，Esc 回到全景。`;

  return (
    <MantineProvider defaultColorScheme="dark" theme={theme}>
      <div className="app-shell">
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
              {...(livePreview.active ? { liveColorOf } : {})}
              labelOf={labelOf}
              colorOfHsl={colorOfHsl}
              {...(painting ? {} : { toneOf: keycapTone })}
              {...(painting ? { markOf } : {})}
              anchorColors={anchorColors}
              arrowLightColor={arrowLightColor}
              view={viewMode}
              onViewChange={setViewMode}
              autoFocus={autoFocus}
              reducedMotion={reduceMotion}
            />

            {!ready ? (
              <div className="boot-pill" role="status">
                正在读取设备数据… 3D 模型可先预览
              </div>
            ) : null}

            {livePreview.active ? (
              <div className="live-preview-badge" data-testid="live-preview-badge">
                实时灯效 · {livePreview.source === "readback" ? "固件回读" : "律动镜像"} ·{" "}
                {livePreview.fps} fps
              </div>
            ) : null}

            {showHints ? <div className="stage-hint-bar">{hint}</div> : null}

            <KeyInspector />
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
