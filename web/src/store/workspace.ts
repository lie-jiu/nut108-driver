import { create } from "zustand";

import type { HsColor } from "../api/types";
import { MATRIX_CELLS } from "../lib/layout";
import type { LightingModeKey } from "../lib/lightingModes";
import { DEFAULT_THEME_ID, isThemeId, type ThemeId } from "../lib/theme";

export type ViewMode = "3d" | "2d";

export interface UiPreferences {
  viewMode: ViewMode;
  /** 界面主题；只影响本机观感，不写设备。 */
  themeId: ThemeId;
  reduceMotion: boolean;
  /** 选中键后让相机平滑拉近；关掉后仍会打开右侧功能列表。 */
  autoFocus: boolean;
  /** 画布上的操作提示。 */
  showHints: boolean;
  /** 底栏「动态」灯效列表是否展开；默认折叠，减少常驻按钮数量。 */
  effectsExpanded: boolean;
  /** 3D 装饰灯的示意颜色；硬件无读回，只能手动选，不影响设备。 */
  arrowLightColor: string;
  /** 实时预览的显示增益（仅提亮 3D，不写设备）；暗效果下真机值常只有 10/255。 */
  previewGain: number;
}

interface PersistedPreferences extends UiPreferences {
  lightingMode?: LightingModeKey;
  /** 上色层：147 格锁定标记与颜色；主机侧持久化，连接后重推固件。 */
  paintLocked?: boolean[];
  paintEnabled?: boolean;
  rgbDraft?: HsColor[] | null;
}

const STORAGE_KEY = "nut108.workspace";

/**
 * 首屏主题：`main.tsx` 在 React 挂载前就要把 `data-theme` 写上去，
 * 否则会先闪一帧默认主题。这里直接读同一个 key，不经过 store。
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

function readSaved(): Partial<PersistedPreferences> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      return {};
    }
    return JSON.parse(raw) as Partial<PersistedPreferences>;
  } catch {
    // localStorage 被禁用或内容损坏时用默认值，不影响主视图
    return {};
  }
}

function defaultPreferences(): UiPreferences {
  const params = readParams();
  const forcedView = params?.get("view");
  const forcedEffects = params?.get("effects");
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
    effectsExpanded:
      forcedEffects === "0"
        ? false
        : forcedEffects === "1"
          ? true
          : (saved.effectsExpanded ?? false),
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
  };
}

function initialMode(): LightingModeKey {
  const params = readParams();
  const forced = params?.get("mode");
  if (forced === "rhythm" || forced === "paint") {
    return forced;
  }
  if (forced && /^\d+$/.test(forced)) {
    return `effect:${Number(forced)}`;
  }
  const saved = readSaved().lightingMode;
  if (saved === "rhythm" || saved === "paint") {
    return saved;
  }
  if (typeof saved === "string" && /^effect:\d+$/.test(saved)) {
    return saved;
  }
  return "effect:2";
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
  lightingMode: LightingModeKey;
  selectedKey: number | null;
  /** 逐键上色草稿；null 表示还没读过记录 0。 */
  rgbDraft: HsColor[] | null;
  /** 上色层锁定标记：true = 该矩阵格在动态灯效/律动下保持固定。 */
  paintLocked: boolean[];
  /** 上色层总开关。 */
  paintEnabled: boolean;
  paintColor: HsColor;
  /** 当前预览的记录号；只有 0 可写。 */
  rgbRecord: number;

  setViewMode: (mode: ViewMode) => void;
  setThemeId: (id: ThemeId) => void;
  setReduceMotion: (value: boolean) => void;
  setAutoFocus: (value: boolean) => void;
  setShowHints: (value: boolean) => void;
  setEffectsExpanded: (value: boolean) => void;
  setArrowLightColor: (value: string) => void;
  setPreviewGain: (value: number) => void;
  setLightingMode: (mode: LightingModeKey) => void;
  setSelectedKey: (keyIndex: number | null) => void;
  setRgbDraft: (next: HsColor[] | null | ((current: HsColor[] | null) => HsColor[] | null)) => void;
  setPaintColor: (color: HsColor) => void;
  setRgbRecord: (record: number) => void;
  paintKey: (matrixCell: number, color?: HsColor) => void;
  /** 解除单格锁定（颜色保留）。 */
  unlockKey: (matrixCell: number) => void;
  setPaintEnabled: (enabled: boolean) => void;
  fillRgb: (color: HsColor) => void;
  clearRgb: () => void;
  resetPreferences: () => void;
}

function emptyRgb(): HsColor[] {
  return new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 });
}

const initialPrefs = defaultPreferences();

export const useWorkspace = create<WorkspaceStore>((set, get) => ({
  ...initialPrefs,
  lightingMode: initialMode(),
  selectedKey: null,
  rgbDraft: savedRgbDraft(),
  paintLocked: savedPaintLocked(),
  paintEnabled: savedPaintEnabled(),
  paintColor: { h: 8, s: 220 },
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
  setEffectsExpanded: (value) => {
    set({ effectsExpanded: value });
  },
  setArrowLightColor: (value) => {
    set({ arrowLightColor: value });
  },
  setPreviewGain: (value) => {
    set({ previewGain: Math.min(4, Math.max(1, value)) });
  },
  setLightingMode: (mode) => {
    set({ lightingMode: mode });
  },
  setSelectedKey: (keyIndex) => {
    set({ selectedKey: keyIndex });
  },
  setRgbDraft: (next) => {
    set((state) => ({
      rgbDraft:
        typeof next === "function"
          ? next(state.rgbDraft)
          : next,
    }));
  },
  setPaintColor: (color) => {
    set({ paintColor: color });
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
    });
    try {
      window.localStorage.removeItem(STORAGE_KEY);
    } catch {
      // 忽略存储失败
    }
  },
}));

// 偏好即时落盘；灯效模式与上色层也一起记住，下次启动保持同一套配置。
// 上色层是主机侧真相：连接后重推固件，所以必须持久化。
/** 逐项比对：全等就不用 stringify，更不用写盘。 */
function samePreferences(a: PersistedPreferences, b: PersistedPreferences): boolean {
  return (
    a.viewMode === b.viewMode &&
    a.themeId === b.themeId &&
    a.reduceMotion === b.reduceMotion &&
    a.autoFocus === b.autoFocus &&
    a.showHints === b.showHints &&
    a.effectsExpanded === b.effectsExpanded &&
    a.arrowLightColor === b.arrowLightColor &&
    a.previewGain === b.previewGain &&
    a.lightingMode === b.lightingMode &&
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
    effectsExpanded: state.effectsExpanded,
    arrowLightColor: state.arrowLightColor,
    previewGain: state.previewGain,
    lightingMode: state.lightingMode,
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
