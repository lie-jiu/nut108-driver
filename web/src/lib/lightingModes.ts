/** 单页重构后的「灯效模式」口径。
 *
 * 设备效果（QMK effect）与音乐律动是基础层，二者互斥；「单键上色」是独立
 * 上色层，固件 69.2.0+ 下可以和任意基础层共存。UI 仍把上色作为底栏的一个
 * 编辑入口，切到它只渲染画笔控件，但已锁定的键在其它模式下继续生效。
 */
import { LIGHTING_EFFECTS } from "../api/types";

export type LightingModeKey = `effect:${number}` | "rhythm" | "paint";

export interface LightingModeOption {
  value: LightingModeKey;
  label: string;
  /** quick = 底栏最前面的常用模式；effects = 其余固件动态效果。 */
  group: "quick" | "effects";
}

const QUICK_LABELS: Partial<Record<number, string>> = {
  2: "单色常量",
  5: "单色呼吸",
};

/** 从设备读回的 effect 推出 UI 模式。 */
export function lightingModeFromEffect(effect: number): LightingModeKey {
  return `effect:${effect}`;
}

/** 取出模式里的固件效果号；音乐律动/逐键上色返回 null。 */
export function effectOfMode(mode: LightingModeKey): number | null {
  if (!mode.startsWith("effect:")) {
    return null;
  }
  const effect = Number(mode.slice("effect:".length));
  return Number.isFinite(effect) ? effect : null;
}

/** 全部模式：常用四项置顶，其余按固件效果表顺序。 */
export function allLightingModes(extraEffects: Array<number | null | undefined> = []): LightingModeOption[] {
  const quick: LightingModeOption[] = [
    { value: "effect:2", label: "单色常量", group: "quick" },
    { value: "effect:5", label: "单色呼吸", group: "quick" },
    { value: "rhythm", label: "音乐律动", group: "quick" },
    { value: "paint", label: "单键上色", group: "quick" },
  ];
  const known = new Set(LIGHTING_EFFECTS.map((item) => item.effect));
  const options = LIGHTING_EFFECTS.filter((item) => item.effect !== 2 && item.effect !== 5).map(
    (item): LightingModeOption => ({
      value: `effect:${item.effect}`,
      label: item.label,
      group: "effects",
    }),
  );
  // 设备当前效果不在官方 16 项里（例如 mock 的 45）也要能显示、能回写。
  for (const effect of extraEffects) {
    if (typeof effect !== "number" || known.has(effect)) {
      continue;
    }
    known.add(effect);
    options.push({
      value: `effect:${effect}`,
      label: `设备效果 ${effect}`,
      group: "effects",
    });
  }
  return [...quick, ...options];
}

export function lightingModeLabel(
  mode: LightingModeKey,
  options: LightingModeOption[] = allLightingModes(),
): string {
  const found = options.find((item) => item.value === mode);
  if (found) {
    return found.label;
  }
  const effect = effectOfMode(mode);
  if (effect !== null) {
    return QUICK_LABELS[effect] ?? `效果 ${effect}`;
  }
  return mode === "rhythm" ? "音乐律动" : "单键上色";
}
