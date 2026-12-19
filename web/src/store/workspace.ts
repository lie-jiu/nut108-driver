import { create } from "zustand";

import type { HsColor, PaintCell } from "../api/types";
import { MATRIX_CELLS } from "../lib/layout";
import { paintDraftFromCells } from "../lib/paintPreset";
import { DEFAULT_THEME_ID, isThemeId, type ThemeId } from "../lib/theme";

export type ViewMode = "3d" | "2d";

/** 一级上下文：底栏模式选择器固定 3 项（宏已迁到顶栏浮层）。 */
export type WorkspaceMode = "lighting" | "rhythm" | "snake";

export const WORKSPACE_MODES: WorkspaceMode[] = ["lighting", "rhythm", "snake"];

/** 旧版本的上下文值（含 `?ctx=` 参数）折算到新的模式。 */
const LEGACY_MODE_MAP: Record<string, WorkspaceMode> = {
  remap: "lighting",
  paint: "lighting",
  profiles: "lighting",
  device: "lighting",
  dfu: "lighting",
  macros: "lighting",
};

function fromLegacyMode(value: string | null | undefined): WorkspaceMode | null {
  if (isWorkspaceMode(value)) {
    return value;
  }
  return value ? (LEGACY_MODE_MAP[value] ?? null) : null;
}

export function isWorkspaceMode(value: unknown): value is WorkspaceMode {
  return typeof value === "string" && (WORKSPACE_MODES as string[]).includes(value);
}

export interface UiPreferences {
  viewMode: ViewMode;
  /** 界面主题；只影响本机观感，不写设备。 */
  themeId: ThemeId;
  reduceMotion: boolean;
  /** 选中键后让相机平滑拉近；关掉后仍会打开右侧功能列表。 */
  autoFocus: boolean;
  /** 画布上的操作提示。 */
  showHints: boolean;
  /** 3D 装饰灯的示意颜色；硬件无读回，只能手动选，不影响设备。 */
  arrowLightColor: string;
  /** 实时预览的显示增益（仅提亮 3D，不写设备）；暗效果下真机值常只有 10/255。 */
  previewGain: number;
  /** 保持实时预览开启：断开重连、切模式后自动恢复（不写设备）。 */
  keepLivePreview: boolean;
}

interface PersistedPreferences extends UiPreferences {
  mode?: WorkspaceMode;
  /** 灯效上下文里选中的固件效果号。 */
  effect?: number;
  /** 上色层：147 格锁定标记与颜色；主机侧持久化，连接后重推固件。 */
  paintLocked?: boolean[];
  paintEnabled?: boolean;
  rgbDraft?: HsColor[] | null;
}

const STORAGE_KEY = "nut108.workspace.v2";
const LEGACY_STORAGE_KEY = "nut108.workspace";

/**
 * 首屏主题：`main.tsx` 在 React 挂载前就要把 `data-theme` 写上去，
 * 否则会先闪一帧默认主题。这里直接读存储，不经过 store。
 */
export function readStoredTheme(): ThemeId {
  const forced = readParams()?.get("theme");
  if (isThemeId(forced)) {
    return forced;
  }
  const saved = readSaved().themeId;
  return isThemeId(saved) ? saved : DEFAULT_THEME_ID;
}

function readParams(): URLSearchParams | null {
  if (typeof window === "undefined") {
    return null;
  }
  return new URLSearchParams(window.location.search);
}

function parseStored(key: string): Partial<PersistedPreferences> {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) {
      return {};
    }
    return JSON.parse(raw) as Partial<PersistedPreferences>;
  } catch {
    // localStorage 被禁用或内容损坏时用默认值，不影响主视图
    return {};
  }
}

/** v1（单页工作台）只有 `lightingMode`，这里折算成「上下文 + 效果号」。 */
function migrateLegacy(legacy: Partial<PersistedPreferences> & { lightingMode?: string }): Partial<PersistedPreferences> {
  const { lightingMode, ...rest } = legacy;
  if (lightingMode === "paint") {
    // 上色已不是模式：旧的单键上色落到灯效，画笔与上色层仍在底栏/检查器里。
    return { ...rest, mode: "lighting" };
  }
  if (lightingMode === "rhythm") {
    return { ...rest, mode: "rhythm" };
  }
  if (typeof lightingMode === "string" && /^effect:\d+$/.test(lightingMode)) {
    return { ...rest, mode: "lighting", effect: Number(lightingMode.slice("effect:".length)) };
  }
  return rest;
}

function readSaved(): Partial<PersistedPreferences> {
  const current = parseStored(STORAGE_KEY);
  if (Object.keys(current).length > 0) {
    return current;
  }
  return migrateLegacy(
    parseStored(LEGACY_STORAGE_KEY) as Partial<PersistedPreferences> & { lightingMode?: string },
  );
}

function defaultPreferences(): UiPreferences {
  const params = readParams();
  const forcedView = params?.get("view");
  // `?theme=amber` 只为截图/排障强制主题，不写回偏好。
  const forcedTheme = params?.get("theme");
  const reduced =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const saved = readSaved();
  return {
    viewMode:
      forcedView === "2d" || forcedView === "3d"
        ? forcedView
        : saved.viewMode === "2d" || saved.viewMode === "3d"
          ? saved.viewMode
          : "3d",
    themeId: isThemeId(forcedTheme)
      ? forcedTheme
      : isThemeId(saved.themeId)
        ? saved.themeId
        : DEFAULT_THEME_ID,
    reduceMotion: saved.reduceMotion ?? reduced,
    autoFocus: saved.autoFocus ?? true,
    showHints: saved.showHints ?? true,
    arrowLightColor:
      typeof saved.arrowLightColor === "string" && /^#[0-9a-fA-F]{6}$/.test(saved.arrowLightColor)
        ? saved.arrowLightColor
        : "#3ad9ef",
    previewGain:
      typeof saved.previewGain === "number" &&
      Number.isFinite(saved.previewGain) &&
      saved.previewGain >= 1 &&
      saved.previewGain <= 4
        ? saved.previewGain
        : 2.5,
    keepLivePreview: saved.keepLivePreview === true,
  };
}

/**
 * 初始上下文。`?ctx=` 是新参数；`?mode=` 是旧参数（截图与冒烟脚本还在用），
 * 两者都不写回偏好。
 */
function initialMode(): WorkspaceMode {
  const params = readParams();
  const forced = fromLegacyMode(params?.get("ctx") ?? params?.get("mode"));
  if (forced) {
    return forced;
  }
  return fromLegacyMode(readSaved().mode) ?? "lighting";
}

function initialEffect(): { effect: number; forced: boolean } {
  const params = readParams();
  const forced = params?.get("mode");
  if (forced && /^\d+$/.test(forced)) {
    return { effect: Number(forced), forced: true };
  }
  const saved = readSaved().effect;
  return {
    effect: typeof saved === "number" && Number.isInteger(saved) && saved >= 0 ? saved : 2,
    forced: false,
  };
}

function isHsColor(value: unknown): value is HsColor {
  if (!value || typeof value !== "object") {
    return false;
  }
  const color = value as Partial<HsColor>;
  return (
    typeof color.h === "number" &&
    Number.isInteger(color.h) &&
    color.h >= 0 &&
    color.h <= 255 &&
    typeof color.s === "number" &&
    Number.isInteger(color.s) &&
    color.s >= 0 &&
    color.s <= 255
  );
}

function savedPaintLocked(): boolean[] {
  const saved = readSaved().paintLocked;
  if (!Array.isArray(saved) || saved.length !== MATRIX_CELLS) {
    return new Array<boolean>(MATRIX_CELLS).fill(false);
  }
  return saved.map((value) => value === true);
}

function savedPaintEnabled(): boolean {
  return readSaved().paintEnabled !== false;
}

function savedRgbDraft(): HsColor[] | null {
  const saved = readSaved().rgbDraft;
  if (!Array.isArray(saved) || saved.length !== MATRIX_CELLS || !saved.every(isHsColor)) {
    return null;
  }
  return saved;
}

interface WorkspaceStore extends UiPreferences {
  mode: WorkspaceMode;
  /**
   * 每个一级上下文有没有未写入设备的草稿。
   *
   * 由各上下文的 Dock 用 `useDirtyMarker` 注册：改键草稿、灯效参数、上色层、律动参数都
   * 只在内存里，导航上看不出来就会以为「已经保存过了」。不持久化 —— 重启后草稿本来就没了。
   */
  dirtyModes: Record<WorkspaceMode, boolean>;
  setDirty: (mode: WorkspaceMode, dirty: boolean) => void;

  /** 综合检查器浮层是否收起（收起后只留一颗竖向标签）。 */
  inspectorCollapsed: boolean;
  setInspectorCollapsed: (collapsed: boolean) => void;
  /** 宏浮层；宏配置不占底栏，由顶栏按钮 / 模式选择器 / Ctrl+4 打开。 */
  macroOpen: boolean;
  setMacroOpen: (open: boolean) => void;
  /** 方向键装饰灯浮层。 */
  arrowLightOpen: boolean;
  setArrowLightOpen: (open: boolean) => void;

  /** 灯效上下文里选中的固件效果号；只有点「应用并保存」才写设备。 */
  effect: number;
  /** `?mode=<n>` 强制的效果号：此时不被设备读回覆盖（截图与冒烟用）。 */
  effectForced: boolean;
  selectedKey: number | null;
  /** 逐键上色草稿；null 表示还没读过记录 0。 */
  rgbDraft: HsColor[] | null;
  /** 上色层锁定标记：true = 该矩阵格在动态灯效/律动下保持固定。 */
  paintLocked: boolean[];
  /** 上色层总开关。 */
  paintEnabled: boolean;
  paintColor: HsColor;
  /** 画笔处于「删除色」状态：点键帽逐个解除上色。 */
  paintErase: boolean;
  /** 当前预览的记录号；只有 0 可写。 */
  rgbRecord: number;

  setViewMode: (mode: ViewMode) => void;
  setThemeId: (id: ThemeId) => void;
  setReduceMotion: (value: boolean) => void;
  setAutoFocus: (value: boolean) => void;
  setShowHints: (value: boolean) => void;
  setArrowLightColor: (value: string) => void;
  setPreviewGain: (value: number) => void;
  setKeepLivePreview: (value: boolean) => void;
  setMode: (mode: WorkspaceMode) => void;
  setEffect: (effect: number) => void;
  setSelectedKey: (keyIndex: number | null) => void;
  setRgbDraft: (next: HsColor[] | null | ((current: HsColor[] | null) => HsColor[] | null)) => void;
  setPaintColor: (color: HsColor) => void;
  setPaintErase: (erase: boolean) => void;
  setRgbRecord: (record: number) => void;
  paintKey: (matrixCell: number, color?: HsColor) => void;
  /** 解除单格锁定（颜色保留；模型按未锁定处理，不再点亮该键）。 */
  unlockKey: (matrixCell: number) => void;
  setPaintEnabled: (enabled: boolean) => void;
  /** 载入一份上色预设到草稿（只替换锁定格与颜色，并打开上色层开关）。 */
  applyPaintPreset: (cells: PaintCell[]) => void;
  fillRgb: (color: HsColor) => void;
  clearRgb: () => void;
  resetPreferences: () => void;
}

function emptyRgb(): HsColor[] {
  return new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 });
}

const initialPrefs = defaultPreferences();
const initialEffectState = initialEffect();

export const useWorkspace = create<WorkspaceStore>((set, get) => ({
  ...initialPrefs,
  mode: initialMode(),
  dirtyModes: {
    lighting: false,
    rhythm: false,
    snake: false,
  },
  setDirty: (mode, dirty) => {
    if (get().dirtyModes[mode] === dirty) {
      return;
    }
    set((state) => ({ dirtyModes: { ...state.dirtyModes, [mode]: dirty } }));
  },
  inspectorCollapsed: false,
  setInspectorCollapsed: (collapsed) => {
    set({ inspectorCollapsed: collapsed });
  },
  macroOpen: false,
  setMacroOpen: (open) => {
    set({ macroOpen: open });
  },
  arrowLightOpen: false,
  setArrowLightOpen: (open) => {
    set({ arrowLightOpen: open });
  },
  effect: initialEffectState.effect,
  effectForced: initialEffectState.forced,
  selectedKey: null,
  rgbDraft: savedRgbDraft(),
  paintLocked: savedPaintLocked(),
  paintEnabled: savedPaintEnabled(),
  paintColor: { h: 8, s: 220 },
  paintErase: false,
  rgbRecord: 0,

  setViewMode: (mode) => {
    set({ viewMode: mode });
  },
  setThemeId: (id) => {
    set({ themeId: isThemeId(id) ? id : DEFAULT_THEME_ID });
  },
  setReduceMotion: (value) => {
    set({ reduceMotion: value });
  },
  setAutoFocus: (value) => {
    set({ autoFocus: value });
  },
  setShowHints: (value) => {
    set({ showHints: value });
  },
  setArrowLightColor: (value) => {
    set({ arrowLightColor: value });
  },
  setPreviewGain: (value) => {
    set({ previewGain: Math.min(4, Math.max(1, value)) });
  },
  setKeepLivePreview: (value) => {
    set({ keepLivePreview: value });
  },
  setMode: (mode) => {
    set({ mode });
  },
  setEffect: (effect) => {
    set({ effect: Math.max(0, Math.round(effect)) });
  },
  setSelectedKey: (keyIndex) => {
    set({ selectedKey: keyIndex });
  },
  setRgbDraft: (next) => {
    set((state) => ({
      rgbDraft: typeof next === "function" ? next(state.rgbDraft) : next,
    }));
  },
  setPaintColor: (color) => {
    // 选任何颜色都退出删除色，回到正常画笔。
    set({ paintColor: color, paintErase: false });
  },
  setPaintErase: (erase) => {
    set({ paintErase: erase });
  },
  setRgbRecord: (record) => {
    set({ rgbRecord: record });
  },
  paintKey: (matrixCell, color) => {
    const paint = color ?? get().paintColor;
    set((state) => {
      const next = state.rgbDraft ? [...state.rgbDraft] : emptyRgb();
      next[matrixCell] = paint;
      const locked = [...state.paintLocked];
      locked[matrixCell] = true;
      return { rgbDraft: next, paintLocked: locked };
    });
  },
  unlockKey: (matrixCell) => {
    set((state) => {
      const locked = [...state.paintLocked];
      locked[matrixCell] = false;
      return { paintLocked: locked };
    });
  },
  setPaintEnabled: (enabled) => {
    set({ paintEnabled: enabled });
  },
  applyPaintPreset: (cells) => {
    const { colors, locked } = paintDraftFromCells(cells);
    set({ rgbDraft: colors, paintLocked: locked, paintEnabled: true, paintErase: false });
  },
  fillRgb: (color) => {
    set({
      rgbDraft: new Array<HsColor>(MATRIX_CELLS).fill(color),
      paintLocked: new Array<boolean>(MATRIX_CELLS).fill(true),
    });
  },
  clearRgb: () => {
    set({
      rgbDraft: emptyRgb(),
      paintLocked: new Array<boolean>(MATRIX_CELLS).fill(false),
    });
  },
  resetPreferences: () => {
    const prefs = defaultPreferences();
    set({
      ...prefs,
      rgbDraft: null,
      paintLocked: new Array<boolean>(MATRIX_CELLS).fill(false),
      paintEnabled: true,
      paintErase: false,
      keepLivePreview: false,
    });
    try {
      window.localStorage.removeItem(STORAGE_KEY);
    } catch {
      // 忽略存储失败
    }
  },
}));

// 偏好即时落盘；上下文、效果号与上色层也一起记住，下次启动保持同一套配置。
// 上色层是主机侧真相：连接后重推固件，所以必须持久化。
/** 逐项比对：全等就不用 stringify，更不用写盘。 */
function samePreferences(a: PersistedPreferences, b: PersistedPreferences): boolean {
  return (
    a.viewMode === b.viewMode &&
    a.themeId === b.themeId &&
    a.reduceMotion === b.reduceMotion &&
    a.autoFocus === b.autoFocus &&
    a.showHints === b.showHints &&
    a.arrowLightColor === b.arrowLightColor &&
    a.previewGain === b.previewGain &&
    a.keepLivePreview === b.keepLivePreview &&
    a.mode === b.mode &&
    a.effect === b.effect &&
    a.paintEnabled === b.paintEnabled &&
    JSON.stringify(a.paintLocked) === JSON.stringify(b.paintLocked) &&
    JSON.stringify(a.rgbDraft) === JSON.stringify(b.rgbDraft)
  );
}

let lastPersisted: PersistedPreferences | null = null;
useWorkspace.subscribe((state) => {
  const payload: PersistedPreferences = {
    viewMode: state.viewMode,
    themeId: state.themeId,
    reduceMotion: state.reduceMotion,
    autoFocus: state.autoFocus,
    showHints: state.showHints,
    arrowLightColor: state.arrowLightColor,
    previewGain: state.previewGain,
    keepLivePreview: state.keepLivePreview,
    mode: state.mode,
    effect: state.effect,
    paintLocked: state.paintLocked,
    paintEnabled: state.paintEnabled,
    rgbDraft: state.rgbDraft,
  };
  if (lastPersisted && samePreferences(lastPersisted, payload)) {
    return;
  }
  lastPersisted = payload;
  const serialized = JSON.stringify(payload);
  try {
    window.localStorage.setItem(STORAGE_KEY, serialized);
  } catch {
    // localStorage 不可用时只是不记忆偏好
  }
});
