import { useCallback, useEffect, useMemo, useState } from "react";

import type { HsColor } from "../api/types";
import { KeyboardStage } from "../components/KeyboardStage";
import { ArrowLightPanel } from "../features/device/ArrowLight";
import { StageInspector } from "../features/inspector/StageInspector";
import { FALLBACK_LAYOUT } from "../lib/fallbackLayout";
import { keycapTone } from "../lib/keycapTheme";
import { hsToCss, hsToHsl, shortKeyName } from "../lib/layout";
import { useApp, findKeyByIndex, type KeyboardKey } from "../store/app";
import { useLivePreviewActive, useLivePreviewInfo } from "../store/liveFrame";
import { useWorkspace } from "../store/workspace";

const IDLE_KEY_COLOR = "#30333a";
const IDLE_KEY_HSL: [number, number, number] = [0.58, 0.05, 0.18];
const ANCHOR_START = 126;
const ANCHOR_COUNT = 21;
/** 舞台提示 8 秒后自动退场：常驻会让舞台一直有个抢焦点的胶囊。 */
const HINT_MS = 8000;

/**
 * 取景比例按窗口算，而不是按画布算。
 *
 * 顶栏 + 模式选择条 + 配置页共同构成固定高度：模式选择条只在展开时浮出，不占布局，
 * 所以不同模式之间画布高度不变，3D 键盘也就不会缩放。
 */
function measureStageFit(): { width: number; height: number } {
  const styles = window.getComputedStyle(document.documentElement);
  const topbar = Number.parseFloat(styles.getPropertyValue("--topbar-h")) || 48;
  const modebar = Number.parseFloat(styles.getPropertyValue("--dock-modebar-h")) || 40;
  // 坞高全模式统一，画布高度只随窗口变，键盘像素尺寸因此恒定。
  const dock = Number.parseFloat(styles.getPropertyValue("--dock-h")) || 224;
  return {
    width: window.innerWidth,
    height: Math.max(320, window.innerHeight - topbar - modebar - dock),
  };
}

/** 舞台取景基准：跟窗口走，不跟配置页内容走。 */
function useStageFit(): { width: number; height: number } {
  const [fit, setFit] = useState(measureStageFit);
  useEffect(() => {
    const onResize = () => {
      setFit(measureStageFit());
    };
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
    };
  }, []);
  return fit;
}

function anchorColorsOf(
  cells: Array<{ h: number; s: number }> | null,
  paintLocked: boolean[],
  paintColors: Array<{ h: number; s: number }> | null,
  paintEnabled: boolean,
): string[] {
  const hasPaintedAnchor =
    paintEnabled &&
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
    // 上色层开启时只有锁定锚点按画笔色点亮；未锁定格与未锁定键一样熄灭。
    const color = paintEnabled
      ? paintLocked[cell]
        ? paintColors?.[cell]
        : undefined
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
 * 实时预览徽章。自己订阅完整 info：fps 每 400 ms 都可能变，挂在 Stage 上会把整棵
 * 树一起重渲染；舞台只订阅 active 布尔，两者共用同一个 400 ms 轮询器。
 */
function LivePreviewBadge() {
  const livePreview = useLivePreviewInfo();
  /*
   * 只播报「开了 + 来源」，fps 每帧都在变，留给视觉不播报，
   * 免得和顶栏状态 / Toast 抢同一个 live region。
   */
  return (
    <div
      className="live-preview-badge absolute top-4 right-[var(--shell-inset)] z-[var(--z-stage-overlay)] flex items-center gap-2 rounded-pill border border-[var(--live-line)] bg-[var(--live-bg)] px-2.5 py-1 text-xs text-live"
      data-testid="live-preview-badge"
    >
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
 * 舞台操作提示：出 8 秒后自己退场，原位收成一枚「显示操作提示」的小胶囊。
 *
 * 由外层用 `key={mode + 连接状态}` 重挂载来重放，而不是监听变化：
 * 选键也会改提示文案，但每点一颗键都闪一次提示会很吵。
 */
function StageHint({ text }: { text: string }) {
  const [visible, setVisible] = useState(true);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setVisible(false);
    }, HINT_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, []);

  if (visible) {
    return (
      <div className="stage-hint-bar absolute bottom-4 left-1/2 z-[var(--z-stage-overlay)] max-w-[min(680px,90%)] -translate-x-1/2 rounded-pill border border-stroke bg-surface-1/90 px-3 py-1 text-xs text-ink-2">
        {text}
      </div>
    );
  }

  return (
    <button
      type="button"
      className="absolute bottom-4 left-1/2 z-[var(--z-stage-overlay)] -translate-x-1/2 rounded-pill border border-stroke bg-surface-1/80 px-2.5 py-0.5 text-xs text-faint transition-colors duration-[var(--dur-fast)] hover:text-ink"
      onClick={() => {
        setVisible(true);
      }}
    >
      显示操作提示
    </button>
  );
}

/**
 * 中央舞台：3D/2D 键盘 + 画布浮层（启动提示、实时预览徽章、操作提示）。
 *
 * 改键与上色合并成右侧「键位检查器」浮层，点键帽浮出；方向键装饰灯是另一块独立浮层。
 */
export function Stage() {
  const ready = useApp((state) => state.ready);
  const connectedLayout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const rgb = useApp((state) => state.rgb);
  const snapshot = useApp((state) => state.snapshot);
  const snakeRunning = useApp((state) => state.snake.running);

  const viewMode = useWorkspace((state) => state.viewMode);
  const reduceMotion = useWorkspace((state) => state.reduceMotion);
  const autoFocus = useWorkspace((state) => state.autoFocus);
  const showHints = useWorkspace((state) => state.showHints);
  const mode = useWorkspace((state) => state.mode);
  const selectedKey = useWorkspace((state) => state.selectedKey);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const paintColor = useWorkspace((state) => state.paintColor);
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);
  const arrowLightOpen = useWorkspace((state) => state.arrowLightOpen);
  const stageFit = useStageFit();

  const layout = connectedLayout ?? FALLBACK_LAYOUT;
  // 实时预览 / 律动推流期间后端停在 servicing，但设备仍然连着，不能按未连接提示。
  const deviceConnected =
    snapshot.state === "ready" || snapshot.state === "servicing";
  // 提示的「重放键」：只随模式、连接状态和贪吃蛇启停变，选键不改它。
  const hintKey = `${mode}:${deviceConnected ? "on" : "off"}:${snakeRunning ? "snake" : "idle"}`;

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

  const lockedColorOf = useCallback(
    (cell: number): string => hsToCss(rgbDraft?.[cell] ?? paintColor),
    [rgbDraft, paintColor],
  );

  const colorOf = useCallback(
    (key: KeyboardKey): string => {
      const cell = key.matrixCell;
      // 上色层开启时只有锁定键被图层覆写；未锁定的键交回真机基础灯效。
      if (paintEnabled && paintLocked[cell]) {
        return lockedColorOf(cell);
      }
      const rgbCell = rgb?.[cell];
      return rgbCell ? hsToCss(rgbCell) : IDLE_KEY_COLOR;
    },
    [paintEnabled, paintLocked, lockedColorOf, rgb],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      const cell = key.matrixCell;
      if (paintEnabled && paintLocked[cell]) {
        return hsToHsl(rgbDraft?.[cell] ?? paintColor);
      }
      const rgbCell = rgb?.[cell];
      return rgbCell ? hsToHsl(rgbCell) : IDLE_KEY_HSL;
    },
    [paintEnabled, paintLocked, rgbDraft, paintColor, rgb],
  );

  // 物理键帽配色：锁定的键按上色层显示，其余保持中性灰（灯效由底部光晕表达）。
  const toneOf = useCallback(
    (key: KeyboardKey, label: string) => {
      if (paintEnabled && paintLocked[key.matrixCell]) {
        return { base: lockedColorOf(key.matrixCell), legend: "#141414" };
      }
      return keycapTone(key, label);
    },
    [paintEnabled, paintLocked, lockedColorOf],
  );

  // 灯条纹理按内容复用：涂一颗键也会让 colors 换新数组，但 21 个锚点色没变。
  const anchorKey = anchorColorsOf(
    rgb,
    paintLocked,
    rgbDraft,
    paintEnabled,
  ).join("\u0000");
  const anchorColors = useMemo(
    () => (anchorKey === "" ? [] : anchorKey.split("\u0000")),
    [anchorKey],
  );

  // 实时预览：3D 光晕在 useFrame 里直接读 store；2D 回退由 Keyboard2D 自己按 10 fps 取帧色。
  const liveActive = useLivePreviewActive();

  const handleSelect = useCallback((keyIndex: number) => {
    // 贪吃蛇运行中，点键帽是「放苹果」，不打开检查器。
    if (useApp.getState().snake.running) {
      const key = findKeyByIndex(layout, keyIndex);
      if (key && key.logicalLed >= 0) {
        void useApp.getState().setSnakeFood(key.logicalLed);
      }
      return;
    }
    const workspace = useWorkspace.getState();
    workspace.setArrowLightOpen(false);
    workspace.setSelectedKey(keyIndex);
  }, [layout]);

  const handleDropPaint = useCallback(
    (keyIndex: number, color: HsColor | null) => {
      const key = findKeyByIndex(layout, keyIndex);
      if (!key) {
        return;
      }
      const workspace = useWorkspace.getState();
      // 拖色只上色，不选中键：否则会拉起右侧检查器并把相机拉成特写，
      // 连续拖几格时视野一直跟着跳。
      if (color) {
        workspace.paintKey(key.matrixCell, color);
      } else {
        workspace.unlockKey(key.matrixCell);
      }
    },
    [layout],
  );

  const handleArrowLight = useCallback(() => {
    const workspace = useWorkspace.getState();
    workspace.setSelectedKey(null);
    workspace.setArrowLightOpen(true);
  }, []);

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

  const hint = !deviceConnected
    ? "未连接 · 当前是预览模式；顶部「连接键盘」后即可写入。"
    : mode === "rhythm"
      ? "音乐律动由系统输出回环驱动；底栏可启停、暂停和调参。"
      : mode === "snake"
        ? snakeRunning
          ? "贪吃蛇运行中：按物理键或点键帽放苹果，蛇会去吃；没苹果时自己巡游。"
          : "贪吃蛇未启动；在底栏启动后按物理键或点键帽放苹果，AI 会自动去吃。"
        : selectedKey !== null
          ? `已选中 ${selectedName ? selectedName.replace(/^KC_/, "") : `键位 ${selectedKey}`}；右侧检查器可改键/上色，Esc 回到全景。`
          : "点键帽打开右侧检查器；底栏色块可直接拖到键帽上色，Ctrl/⌘+1–3 切模式。";

  return (
    <div className="stage-zone stage-backdrop relative min-h-0 flex-1">
      <KeyboardStage
        layout={layout}
        selected={selectedKey}
        onSelect={handleSelect}
        colorOf={colorOf}
        live={liveActive}
        labelOf={labelOf}
        colorOfHsl={colorOfHsl}
        toneOf={toneOf}
        anchorColors={anchorColors}
        onDropPaint={handleDropPaint}
        onArrowLightClick={handleArrowLight}
        focusArrowLight={arrowLightOpen}
        arrowLightColor={arrowLightColor}
        view={viewMode}
        autoFocus={autoFocus}
        showSelection
        reducedMotion={reduceMotion}
        fitViewport={stageFit}
      />

      {!ready ? (
        <div
          className="absolute bottom-4 left-[var(--shell-inset)] z-[var(--z-stage-overlay)] rounded-pill border border-stroke bg-surface-1/90 px-3 py-1 text-xs text-ink-2"
          role="status"
        >
          正在读取设备数据… 3D 模型可先预览
        </div>
      ) : null}

      {liveActive ? <LivePreviewBadge /> : null}

      {showHints ? <StageHint key={hintKey} text={hint} /> : null}

      <StageInspector />
      <ArrowLightPanelSlot />
    </div>
  );
}

/** 装饰灯浮层只在打开时挂载，避免每块画布都跑一遍能力判断。 */
function ArrowLightPanelSlot() {
  const open = useWorkspace((state) => state.arrowLightOpen);
  return open ? <ArrowLightPanel /> : null;
}
