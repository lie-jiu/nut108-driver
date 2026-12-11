import { useMemo } from "react";

import type { HsColor } from "../api/types";
import type { KeycapTone } from "../lib/keycapTheme";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import { ViaKeyboard } from "./keyboard3d/via-keyboard";

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  /** 返回 `[h, s, l]`（0–1）。没有物理配色时用它上色（灯效预览）。 */
  colorOf: (key: KeyboardKey) => [number, number, number];
  /** 键帽文字；不传则用键位号。 */
  labelOf?: (key: KeyboardKey) => string;
  /** 物理键帽配色（真机三视图）。传了就不再按 RGB 上色。 */
  toneOf?: (key: KeyboardKey, label: string) => KeycapTone;
  /** 草稿键标记。 */
  markOf?: (key: KeyboardKey) => boolean;
  /** 前灯条颜色（RGB 锚点 cell 126–146），空数组用默认彩虹。 */
  anchorColors?: string[];
  /** 底栏色块拖到键帽：null 表示删除色。 */
  onDropPaint?: (keyIndex: number, color: HsColor | null) => void;
  /** 点击方向键区右上角方灯。 */
  onArrowLightClick?: () => void;
  /** 装饰灯预览色；硬件无读回，仅本地示意。 */
  arrowLightColor?: string;
  /** 方向键装饰灯浮层打开时聚焦方灯。 */
  focusArrowLight?: boolean;
  /** 关闭动效（reduced-motion）。 */
  reducedMotion?: boolean;
  /** 选中键后镜头平滑拉近。 */
  autoFocus?: boolean;
  /** 取景基准视口（窗口宽 × 常规坞高时的舞台高），避免坞高变化导致键盘缩放。 */
  fitViewport?: { width: number; height: number };
  /** WebGL 上下文丢失时通知外层回退 2D。 */
  onContextLost?: (reason: string) => void;
}

/** 没传 `labelOf` 时的键帽文字：键位号。模块常量，避免每次 render 新函数击穿下层 memo。 */
const FALLBACK_LABEL = (key: KeyboardKey): string => String(key.keyIndex);

/** 3D 键盘：VIA 移植的挤出外壳 + GLB 键帽，按真机配色/灯效上色。 */
export function Keyboard3D({
  layout,
  selected,
  onSelect,
  colorOf,
  labelOf,
  toneOf,
  markOf,
  anchorColors = [],
  onDropPaint,
  onArrowLightClick,
  arrowLightColor,
  focusArrowLight = false,
  reducedMotion = false,
  autoFocus = true,
  fitViewport,
  onContextLost,
}: Props) {
  // 只有 toneOf 变了才重建：它是 Board.entries 的依赖，每次 render 新闭包会让
  // 109 颗键的 tone/label/mark 全部重算（还带一次 gltf 场景查找）。
  const toneMapper = useMemo(
    () =>
      toneOf
        ? (key: KeyboardKey, label: string) => {
            const tone = toneOf(key, label);
            return {
              background: tone.base,
              foreground: tone.legend,
              metal: tone.metal === true,
            };
          }
        : undefined,
    [toneOf],
  );

  return (
    <ViaKeyboard
      layout={layout}
      selected={selected}
      onSelect={onSelect}
      colorOf={colorOf}
      labelOf={labelOf ?? FALLBACK_LABEL}
      {...(toneMapper ? { toneOf: toneMapper } : {})}
      {...(markOf ? { markOf } : {})}
      anchorColors={anchorColors}
      {...(onDropPaint ? { onDropPaint } : {})}
      {...(onArrowLightClick ? { onArrowLightClick } : {})}
      {...(arrowLightColor ? { arrowLightColor } : {})}
      focusArrowLight={focusArrowLight}
      reducedMotion={reducedMotion}
      autoFocus={autoFocus}
      {...(fitViewport !== undefined ? { fitViewport } : {})}
      {...(onContextLost ? { onContextLost } : {})}
    />
  );
}
