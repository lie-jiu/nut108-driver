import fixture from "@fixtures/layout/nut108-layout.json";

/** 矩阵槽位数（7 × 21）。 */
export const MATRIX_CELLS = 147;
/** 逻辑灯数：109 按键灯 + 21 锚点。 */
export const LOGICAL_LED_COUNT = 130;
/** 可渲染键帽数。 */
export const KEY_COUNT = 109;
/** 侧灯锚点数。 */
export const ANCHOR_COUNT = 21;

/** 一颗键帽的展示数据。Rust 侧 `KeyLayoutItem` 的镜像。 */
export interface KeyLayoutItem {
  keyIndex: number;
  matrixCell: number;
  logicalLed: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Nut108Layout {
  keys: KeyLayoutItem[];
  anchors: Array<{ anchorIndex: number; matrixCell: number; x: number; y: number }>;
  width: number;
  height: number;
}

interface FixtureKey {
  key_index: number;
  logical_led: number;
  matrix_cell: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface FixtureAnchor {
  anchor_index: number;
  logical_led: number;
  matrix_cell: number;
  x: number;
  y: number;
}

interface Fixture {
  keys: FixtureKey[];
  anchors: FixtureAnchor[];
}

/** 从 fixture 读布局；Rust 侧有同一份校验，这里只做形状转换。 */
export function loadLayout(): Nut108Layout {
  const source = fixture as Fixture;
  if (source.keys.length !== KEY_COUNT || source.anchors.length !== ANCHOR_COUNT) {
    throw new Error(
      `布局 fixture 数量不对：${source.keys.length} 键 / ${source.anchors.length} 锚点`,
    );
  }

  const keys: KeyLayoutItem[] = source.keys.map((key) => ({
    keyIndex: key.key_index,
    matrixCell: key.matrix_cell,
    logicalLed: key.logical_led,
    x: key.x,
    y: key.y,
    w: key.w,
    h: key.h,
  }));

  const width = keys.reduce((max, key) => Math.max(max, key.x + key.w), 0);
  const height = keys.reduce((max, key) => Math.max(max, key.y + key.h), 0);

  return {
    keys,
    anchors: source.anchors.map((anchor) => ({
      anchorIndex: anchor.anchor_index,
      matrixCell: anchor.matrix_cell,
      x: anchor.x,
      y: anchor.y,
    })),
    width,
    height,
  };
}

/** 设备口径的 HS（0–255）。亮度由全局亮度决定，UI 预览用固定 V。 */
export interface Hs {
  h: number;
  s: number;
}

/**
 * 与固件 `signalrgb_key_anchor` 同源的简化色带：按 x 落桶，按 y 衰减饱和度。
 * 只是占位预览，真实颜色来自设备。
 */
export function keyHs(key: KeyLayoutItem, layout: Nut108Layout): Hs {
  const span = layout.width > 0 ? layout.width : 1;
  const rowFade = 1 - key.y / (layout.height + 1);
  return {
    h: Math.round((key.x / span) * 255),
    s: Math.round(Math.max(0.15, rowFade) * 255),
  };
}

/** HS → CSS。2D 视图用。 */
export function hsToCss(hs: Hs): string {
  return `hsl(${Math.round((hs.h / 255) * 360)} ${Math.round((hs.s / 255) * 100)}% 55%)`;
}

/** HS → three 的 HSL 参数（0–1）。3D 视图用；`Color.set()` 不认空格分隔的 CSS hsl()。 */
export function hsToHsl(hs: Hs): [number, number, number] {
  return [hs.h / 255, Math.max(0.2, hs.s / 255), 0.58];
}

/** 2D 视图直接用 CSS 字符串。 */
export function keyColor(key: KeyLayoutItem, layout: Nut108Layout): string {
  return hsToCss(keyHs(key, layout));
}
