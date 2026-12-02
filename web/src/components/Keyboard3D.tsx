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
  /** 装饰灯预览色；硬件无读回，仅本地示意。 */
  arrowLightColor?: string;
  /** 关闭动效（reduced-motion）。 */
  reducedMotion?: boolean;
  /** 选中键后镜头平滑拉近。 */
  autoFocus?: boolean;
  /** WebGL 上下文丢失时通知外层回退 2D。 */
  onContextLost?: (reason: string) => void;
}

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
  arrowLightColor,
  reducedMotion = false,
  autoFocus = true,
  onContextLost,
}: Props) {
  const toneMapper = toneOf
    ? (key: KeyboardKey, label: string) => {
        const tone = toneOf(key, label);
        return {
          background: tone.base,
          foreground: tone.legend,
          metal: tone.metal === true,
        };
      }
    : undefined;

  return (
    <ViaKeyboard
      layout={layout}
      selected={selected}
      onSelect={onSelect}
      colorOf={colorOf}
      labelOf={labelOf ?? ((key) => String(key.keyIndex))}
      {...(toneMapper ? { toneOf: toneMapper } : {})}
      {...(markOf ? { markOf } : {})}
      anchorColors={anchorColors}
      {...(arrowLightColor ? { arrowLightColor } : {})}
      reducedMotion={reducedMotion}
      autoFocus={autoFocus}
      {...(onContextLost ? { onContextLost } : {})}
    />
  );
}
