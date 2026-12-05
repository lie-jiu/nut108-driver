import { useCallback, useMemo } from "react";

import { KeyboardStage } from "../components/KeyboardStage";
import { KeyInspector } from "../features/remap/KeyInspector";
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
    // 上色层开启时只有锁定锚点按画笔色点亮；未锁定格与未锁定键一样熄灭，
    // 否则删除色解除锁定后灯条还会留着草稿色，和真机/键帽表现不一致。
    const color = paintEnabled
      ? paintLocked?.[cell]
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
      className="live-preview-badge absolute top-4 right-4 z-[var(--z-stage-overlay)] flex items-center gap-2 rounded-pill border border-[var(--live-line)] bg-[var(--live-bg)] px-2.5 py-1 text-xs text-live"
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
 * 中央舞台：3D/2D 键盘 + 画布浮层（启动提示、实时预览徽章、操作提示）。
 * 按键检查器只在「改键」上下文且选中键时出现，涂色时点键帽不上浮面板。
 */
export function Stage() {
  const ready = useApp((state) => state.ready);
  const connectedLayout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const rgb = useApp((state) => state.rgb);
  const snapshot = useApp((state) => state.snapshot);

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

  const layout = connectedLayout ?? FALLBACK_LAYOUT;
  const painting = mode === "paint";
  const displayRgb = painting ? (rgbDraft ?? rgb) : null;
  // 实时预览 / 律动推流期间后端停在 servicing，但设备仍然连着，不能按未连接提示。
  const deviceConnected =
    snapshot.state === "ready" || snapshot.state === "servicing";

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
      const cell = key.matrixCell;
      if (painting && paintEnabled) {
        // 上色层开启时只有锁定键被图层覆写；未锁定的键交回真机基础灯效，
        // 模型不再用记录 0（如出厂预置的绿色 WASD）或草稿残留色假装它们亮着。
        return paintLocked[cell] ? hsToCss(rgbDraft?.[cell] ?? paintColor) : IDLE_KEY_COLOR;
      }
      if (paintEnabled && paintLocked[cell]) {
        return hsToCss(rgbDraft?.[cell] ?? paintColor);
      }
      const rgbCell = displayRgb?.[cell];
      return rgbCell ? hsToCss(rgbCell) : IDLE_KEY_COLOR;
    },
    [displayRgb, painting, paintEnabled, paintLocked, rgbDraft, paintColor],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      const cell = key.matrixCell;
      if (painting && paintEnabled) {
        return paintLocked[cell] ? hsToHsl(rgbDraft?.[cell] ?? paintColor) : IDLE_KEY_HSL;
      }
      if (paintEnabled && paintLocked[cell]) {
        return hsToHsl(rgbDraft?.[cell] ?? paintColor);
      }
      const rgbCell = displayRgb?.[cell];
      return rgbCell ? hsToHsl(rgbCell) : IDLE_KEY_HSL;
    },
    [displayRgb, painting, paintEnabled, paintLocked, rgbDraft, paintColor],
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
  const liveActive = useLivePreviewActive();

  // 涂色模式下「已锁定且草稿与设备记录不同」的键加标记；未锁定的键不上色，
  // 不能再因为记录 0 里残留的颜色被打上标记（会让预置键的灰色看起来不一致）。
  const markOf = useCallback(
    (key: KeyboardKey): boolean => {
      if (!painting || !rgbDraft || !rgb) {
        return false;
      }
      const cell = key.matrixCell;
      if (!paintLocked[cell]) {
        return false;
      }
      const draft = rgbDraft[cell];
      const saved = rgb[cell];
      if (!draft || !saved) {
        return false;
      }
      return draft.h !== saved.h || draft.s !== saved.s;
    },
    [painting, rgbDraft, rgb, paintLocked],
  );

  const handleSelect = useCallback(
    (keyIndex: number) => {
      const workspace = useWorkspace.getState();
      workspace.setSelectedKey(keyIndex);
      if (workspace.mode === "paint" && workspace.rgbDraft) {
        const key = findKeyByIndex(layout, keyIndex);
        if (key) {
          // 删除色：点一个解除一个；否则按当前画笔上色。
          if (workspace.paintErase) {
            workspace.unlockKey(key.matrixCell);
          } else {
            workspace.paintKey(key.matrixCell);
          }
        }
      }
    },
    [layout],
  );

  // 前灯条按 21 个锚点寻址（矩阵格 126–146），和点键帽走同一套画笔/删除色语义。
  const handlePaintAnchor = useCallback((anchorIndex: number) => {
    const workspace = useWorkspace.getState();
    if (workspace.mode !== "paint" || !workspace.rgbDraft) {
      return;
    }
    const cell = ANCHOR_START + anchorIndex;
    if (workspace.paintErase) {
      workspace.unlockKey(cell);
    } else {
      workspace.paintKey(cell);
    }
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
    : painting
      ? "点键帽或前脸灯条即涂色并锁定；上色层实时下发，动态灯效/律动不会改掉这些位置。"
      : mode === "rhythm"
        ? "音乐律动由系统输出回环驱动；底部配置坞可启停、暂停和调参。"
        : selectedKey === null
          ? "点键帽选中，或用方向键在画布上移动；上下文在顶部切换，配置在底部。"
          : `已选中 ${selectedName ? selectedName.replace(/^KC_/, "") : `键位 ${selectedKey}`}；右侧可改功能，Esc 回到全景。`;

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
        {...(painting ? {} : { toneOf: keycapTone })}
        {...(painting ? { markOf } : {})}
        anchorColors={anchorColors}
        {...(painting ? { onPaintAnchor: handlePaintAnchor } : {})}
        arrowLightColor={arrowLightColor}
        view={viewMode}
        autoFocus={autoFocus && !painting}
        showSelection={!painting}
        reducedMotion={reduceMotion}
      />

      {!ready ? (
        <div
          className="boot-pill absolute bottom-4 left-4 z-[var(--z-stage-overlay)] rounded-pill border border-stroke bg-surface-1/90 px-3 py-1 text-xs text-ink-2"
          role="status"
        >
          正在读取设备数据… 3D 模型可先预览
        </div>
      ) : null}

      {liveActive ? <LivePreviewBadge /> : null}

      {showHints ? (
        <div className="stage-hint-bar absolute bottom-4 left-1/2 z-[var(--z-stage-overlay)] max-w-[min(680px,90%)] -translate-x-1/2 rounded-pill border border-stroke bg-surface-1/90 px-3 py-1 text-xs text-ink-2">
          {hint}
        </div>
      ) : null}

      {mode === "remap" ? <KeyInspector /> : null}
    </div>
  );
}
