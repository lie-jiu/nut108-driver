/** 灯效效果目录：16 个官方效果分成「单色静态 / 动态效果」两组。
 *
 * 设备读回但不在官方 16 项内的效果号不丢弃：按实际效果号命名（如「效果 45」），
 * 追加到动态组尾部，保证能显示也能回写。
 */
import { LIGHTING_EFFECTS } from "../api/types";

export interface LightingEffectItem {
  effect: number;
  label: string;
}

export interface LightingEffectGroup {
  key: "static" | "dynamic";
  label: string;
  items: LightingEffectItem[];
}

const STATIC_EFFECTS = new Set([2, 5]);

/** 单色静态：单色常亮 / 单色呼吸。 */
export const STATIC_LIGHTING_EFFECTS: LightingEffectItem[] = [
  { effect: 2, label: "单色常亮" },
  { effect: 5, label: "单色呼吸" },
];

/** 动态效果：其余 14 个官方效果，顺序沿用固件效果表。 */
export const DYNAMIC_LIGHTING_EFFECTS: LightingEffectItem[] = LIGHTING_EFFECTS.filter(
  (item) => !STATIC_EFFECTS.has(item.effect),
).map((item) => ({ effect: item.effect, label: item.label }));

export function isOfficialLightingEffect(effect: number): boolean {
  return LIGHTING_EFFECTS.some((item) => item.effect === effect);
}

/**
 * 两级菜单的数据源。`extraEffects` 里是设备读回的效果号；不在官方 16 项内的
 * 追加到动态组尾部，命名口径固定为「效果 N」。
 */
export function lightingEffectGroups(
  extraEffects: Array<number | null | undefined> = [],
): LightingEffectGroup[] {
  const known = new Set(LIGHTING_EFFECTS.map((item) => item.effect));
  const dynamic = [...DYNAMIC_LIGHTING_EFFECTS];
  for (const effect of extraEffects) {
    if (typeof effect !== "number" || !Number.isInteger(effect) || effect < 0 || known.has(effect)) {
      continue;
    }
    known.add(effect);
    dynamic.push({ effect, label: `效果 ${effect}` });
  }
  return [
    { key: "static", label: "单色静态", items: STATIC_LIGHTING_EFFECTS },
    { key: "dynamic", label: "动态效果", items: dynamic },
  ];
}

/** 效果号 → UI 名称；未知效果号按「效果 N」显示。 */
export function lightingEffectLabel(effect: number): string {
  return (
    LIGHTING_EFFECTS.find((item) => item.effect === effect)?.label ??
    `效果 ${effect}`
  );
}
