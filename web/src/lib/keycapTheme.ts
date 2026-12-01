/**
 * 3D/2D 键帽默认配色：统一中性灰。
 *
 * 每个人的键盘键帽配色都不一样，主机侧驱动不应把某套具体键帽配色
 * （如 "Chocolate" 主题）固化进视图里，否则会误导用户以为自己的键盘
 * 就是这些颜色。因此默认视图一律用中性灰呈现，仅保留选中/标记等
 * 交互态高亮；真正有颜色含义的只有灯效页的 RGB 分区渲染。
 */
import type { KeyboardKey } from "../store/app";

export interface KeycapTone {
  /** 键帽底色。 */
  base: string;
  /** 字色。 */
  legend: string;
  /** 金属材质（历史上用于空格，现已统一中性灰，不再启用）。 */
  metal?: boolean;
}

/** 统一中性灰键帽。深灰底 + 浅灰字，和 VIA 的 Default 配色接近。 */
const NEUTRAL: KeycapTone = {
  base: "#3a3d44",
  legend: "#d7d9de",
};

/**
 * 所有键帽返回同一中性灰调色板。
 *
 * 保留 `label` 参数是为了和调用方的签名兼容（未来若要按标签做结构区分，
 * 也仍可在此处扩展），当前不据此改变颜色。
 */
export function keycapTone(_key: KeyboardKey, _label: string): KeycapTone {
  return NEUTRAL;
}

/** 键帽底色 + 字色，供 3D 纹理使用。 */
export function toneColors(tone: KeycapTone): { background: string; foreground: string } {
  return { background: tone.base, foreground: tone.legend };
}

export const KEYCAP_PALETTE = { neutral: NEUTRAL } as const;
