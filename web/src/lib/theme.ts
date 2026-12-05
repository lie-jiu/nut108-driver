/**
 * 主题 token 的单一数据源。
 *
 * 两处消费方必须从这里取值，不要各写一份 hex：
 * 1. `styles/tokens.css` 的 `:root` / `[data-theme="amber"]`（纯 CSS 首屏即刻生效）；
 * 2. `components/keyboard3d/*` 的外壳与灯光（3D 拿不到 CSS 变量，用这里的值）。
 *
 * `theme.test.ts` 会读 `styles/tokens.css` 校验两边没有漂移，并逐主题算 WCAG 对比度。
 */

export type ThemeId = "graphite" | "amber";

export const THEME_IDS = ["graphite", "amber"] as const;

export const DEFAULT_THEME_ID: ThemeId = "graphite";

export interface ThemePalette {
  /** 舞台底（最暗一层，键盘展台的背景）。 */
  surface0: string;
  /** 页面底。 */
  bg: string;
  bg2: string;
  /** 面板 / 卡片底，正文对比度按这一层算。 */
  panel: string;
  panel2: string;
  panel3: string;
  line: string;
  lineStrong: string;
  text: string;
  text2: string;
  /** 次要正文，仍需 ≥4.5:1（12px 也是正文）。 */
  muted: string;
  /** 三级说明，允许比 muted 再低一档，但不得低于 4.5:1。 */
  faint: string;
  accent: string;
  /** accent 底上的文字色。 */
  accentInk: string;
  accentSoft: string;
  /** 选中态专用色：不承担品牌语义，只表达「这一个被选中」。 */
  selection: string;
  selectionSoft: string;
  /** 3D 外壳铝色 / 高光 / 内胆。 */
  caseBase: string;
  caseSpecular: string;
  caseInner: string;
  /** 3D 点光源冷暖。 */
  lightWarm: string;
  lightCool: string;
  /** 未连接时前灯条的克制色阶（替代原七色彩虹）。 */
  barIdle: [string, string, string];
}

export interface ThemeDefinition {
  id: ThemeId;
  label: string;
  hint: string;
  /** 选择器里的 4 色预览。 */
  swatches: [string, string, string, string];
  palette: ThemePalette;
}

/** 把 hex 转成带透明度的 rgba()，保证 soft 色永远由主色派生。 */
function withAlpha(hex: string, alpha: number): string {
  const { r, g, b } = hexToRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

const GRAPHITE: ThemePalette = {
  surface0: "#0b0d10",
  bg: "#101216",
  bg2: "#14171c",
  panel: "#1a1e24",
  panel2: "#20252c",
  panel3: "#262c34",
  line: "rgba(255, 255, 255, 0.10)",
  lineStrong: "rgba(255, 255, 255, 0.20)",
  text: "#eef1f5",
  text2: "#c6cdd6",
  muted: "#9aa4b0",
  faint: "#8b95a1",
  accent: "#5eead4",
  accentInk: "#04211c",
  accentSoft: withAlpha("#5eead4", 0.14),
  selection: "#99f6e4",
  selectionSoft: withAlpha("#99f6e4", 0.22),
  caseBase: "#8b929c",
  caseSpecular: "#e9f1ff",
  caseInner: "#1b2026",
  lightWarm: "#ffd9bf",
  lightCool: "#cfe3ff",
  barIdle: ["#26343c", "#364c56", "#47636d"],
};

const AMBER: ThemePalette = {
  surface0: "#0a0705",
  bg: "#100c08",
  bg2: "#14100b",
  panel: "#1c150e",
  panel2: "#241b12",
  panel3: "#2d2216",
  line: "rgba(255, 226, 178, 0.11)",
  lineStrong: "rgba(255, 226, 178, 0.22)",
  text: "#f5e6c8",
  text2: "#d9c8a7",
  muted: "#baa887",
  faint: "#a9967a",
  accent: "#ffb347",
  accentInk: "#201208",
  accentSoft: withAlpha("#ffb347", 0.15),
  selection: "#ffd08a",
  selectionSoft: withAlpha("#ffd08a", 0.22),
  caseBase: "#8f8678",
  caseSpecular: "#f7ebd6",
  caseInner: "#1d1710",
  lightWarm: "#ffcf9e",
  lightCool: "#bdd2f0",
  barIdle: ["#2a2118", "#3f3122", "#57432c"],
};

export const THEMES: Record<ThemeId, ThemeDefinition> = {
  graphite: {
    id: "graphite",
    label: "石墨冷光",
    hint: "冷灰铝壳 + 青绿高光，长时间改键不刺眼",
    swatches: [GRAPHITE.bg, GRAPHITE.panel, GRAPHITE.accent, GRAPHITE.text],
    palette: GRAPHITE,
  },
  amber: {
    id: "amber",
    label: "琥珀终端",
    hint: "暖棕底 + 琥珀高光，像老式终端屏",
    swatches: [AMBER.bg, AMBER.panel, AMBER.accent, AMBER.text],
    palette: AMBER,
  },
};

export function isThemeId(value: unknown): value is ThemeId {
  return value === "graphite" || value === "amber";
}

/** 非法/旧版存值一律回退默认主题，不抛错、不留半套 token。 */
export function themeOf(value: unknown): ThemeDefinition {
  return isThemeId(value) ? THEMES[value] : THEMES[DEFAULT_THEME_ID];
}

/* ------------------------------ 颜色计算 ------------------------------ */

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export function hexToRgb(hex: string): Rgb {
  const value = hex.trim().replace(/^#/, "");
  const full =
    value.length === 3
      ? value
          .split("")
          .map((char) => char + char)
          .join("")
      : value;
  if (!/^[0-9a-fA-F]{6}$/.test(full)) {
    throw new Error(`不是合法的 6 位 hex 颜色：${hex}`);
  }
  return {
    r: Number.parseInt(full.slice(0, 2), 16),
    g: Number.parseInt(full.slice(2, 4), 16),
    b: Number.parseInt(full.slice(4, 6), 16),
  };
}

function channelLuminance(channel: number): number {
  const value = channel / 255;
  return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

/** WCAG 2.x 相对亮度。 */
export function relativeLuminance(hex: string): number {
  const { r, g, b } = hexToRgb(hex);
  return (
    0.2126 * channelLuminance(r) + 0.7152 * channelLuminance(g) + 0.0722 * channelLuminance(b)
  );
}

/** WCAG 对比度，返回值 1–21。 */
export function contrastRatio(a: string, b: string): number {
  const la = relativeLuminance(a);
  const lb = relativeLuminance(b);
  const [light, dark] = la >= lb ? [la, lb] : [lb, la];
  return (light + 0.05) / (dark + 0.05);
}

/** 线性混色：t=0 取 a，t=1 取 b。 */
export function mixHex(a: string, b: string, t: number): string {
  const from = hexToRgb(a);
  const to = hexToRgb(b);
  const clamp = Math.min(1, Math.max(0, t));
  const channel = (start: number, end: number): string =>
    Math.round(start + (end - start) * clamp)
      .toString(16)
      .padStart(2, "0");
  return `#${channel(from.r, to.r)}${channel(from.g, to.g)}${channel(from.b, to.b)}`;
}

/** Mantine primaryColor 需要的 10 阶（0 浅 → 9 深）。 */
export type ShadeSet = [
  string,
  string,
  string,
  string,
  string,
  string,
  string,
  string,
  string,
  string,
];

/**
 * 10 阶全部由 accent 派生，第 6 阶就是 accent 本身，
 * 避免「按钮色」和「选中色」差一档。
 */
export function accentShades(accent: string): ShadeSet {
  const tints = [0.88, 0.74, 0.6, 0.46, 0.32, 0.16];
  const shades = [0.12, 0.3, 0.48];
  return [
    ...tints.map((t) => mixHex(accent, "#ffffff", t)),
    accent,
    ...shades.map((t) => mixHex(accent, "#000000", t)),
  ] as ShadeSet;
}

/* ------------------------------ CSS 落盘表 ------------------------------ */

/**
 * palette 字段 → CSS 变量名。`styles/tokens.css` 必须逐条对齐，单测会核对。
 * 不在这里的（如字号、间距）属于尺度 token，两套主题共用；
 * `barIdle` 是三段数组，单列在 CSS_BAR_IDLE_TOKENS。
 */
export type CssColorKey = Exclude<keyof ThemePalette, "barIdle">;

export const CSS_TOKEN_MAP: Readonly<Record<CssColorKey, string>> = {
  surface0: "--surface-0",
  bg: "--bg",
  bg2: "--bg-2",
  panel: "--panel",
  panel2: "--panel-2",
  panel3: "--panel-3",
  line: "--line",
  lineStrong: "--line-strong",
  text: "--text",
  text2: "--text-2",
  muted: "--muted",
  faint: "--faint",
  accent: "--accent",
  accentInk: "--accent-ink",
  accentSoft: "--accent-soft",
  selection: "--selection",
  selectionSoft: "--selection-soft",
  caseBase: "--case-base",
  caseSpecular: "--case-specular",
  caseInner: "--case-inner",
  lightWarm: "--light-warm",
  lightCool: "--light-cool",
};

export const CSS_BAR_IDLE_TOKENS = ["--bar-idle-1", "--bar-idle-2", "--bar-idle-3"] as const;
