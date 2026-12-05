import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import {
  CSS_BAR_IDLE_TOKENS,
  CSS_TOKEN_MAP,
  DEFAULT_THEME_ID,
  THEMES,
  THEME_IDS,
  accentShades,
  contrastRatio,
  hexToRgb,
  isThemeId,
  mixHex,
  relativeLuminance,
  themeOf,
  type CssColorKey,
} from "./theme";

/** 读 tokens.css 里某个选择器的整块声明，用来核对 TS 与 CSS 没有漂移。 */
function cssBlock(selector: string): string {
  const start = styles.indexOf(`${selector} {`);
  if (start < 0) {
    throw new Error(`tokens.css 里找不到 ${selector}`);
  }
  const open = styles.indexOf("{", start);
  let depth = 0;
  for (let index = open; index < styles.length; index += 1) {
    const char = styles[index];
    if (char === "{") {
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0) {
        return styles.slice(open + 1, index);
      }
    }
  }
  throw new Error(`${selector} 的大括号没有闭合`);
}

// 直接读源文件：vitest 里 `?raw` 对 CSS 返回空串，只能走 fs。
const styles = readFileSync(new URL("../styles/tokens.css", import.meta.url), "utf8");

const PALETTE_KEYS = Object.keys(CSS_TOKEN_MAP) as CssColorKey[];

describe("主题 token", () => {
  it("两套主题给出同一批字段，且都是合法颜色", () => {
    for (const id of THEME_IDS) {
      const palette = THEMES[id].palette;
      expect(Object.keys(palette).sort()).toEqual(
        [...PALETTE_KEYS, "barIdle"].sort(),
      );
      for (const key of PALETTE_KEYS) {
        // line / soft 层是 rgba()，其余必须是 6 位 hex
        expect(palette[key]).toMatch(/^(#[0-9a-f]{6}|rgba\([\d ,.]+\))$/);
      }
      expect(palette.barIdle).toHaveLength(3);
      for (const stop of palette.barIdle) {
        expect(stop).toMatch(/^#[0-9a-f]{6}$/);
      }
      expect(THEMES[id].swatches).toHaveLength(4);
      expect(THEMES[id].label.length).toBeGreaterThan(0);
    }
  });

  it("正文与三级说明在面板底色上都过 AA 4.5:1", () => {
    for (const id of THEME_IDS) {
      const { palette } = THEMES[id];
      for (const layer of [palette.panel, palette.panel2]) {
        for (const key of ["text", "text2", "muted", "faint"] as const) {
          const ratio = contrastRatio(palette[key], layer);
          expect(ratio, `${id}.${key} on ${layer}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    }
  });

  it("accent / selection / 焦点环满足控件 3:1", () => {
    for (const id of THEME_IDS) {
      const { palette } = THEMES[id];
      expect(contrastRatio(palette.accent, palette.panel)).toBeGreaterThanOrEqual(3);
      expect(contrastRatio(palette.accent, palette.bg)).toBeGreaterThanOrEqual(3);
      expect(contrastRatio(palette.selection, palette.panel)).toBeGreaterThanOrEqual(3);
      // 实心按钮：ink 压在 accent 上要能读
      expect(contrastRatio(palette.accentInk, palette.accent)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("tokens.css 与 theme.ts 逐条一致（不让两套色漂移）", () => {
    const graphite = cssBlock(":root");
    for (const key of PALETTE_KEYS) {
      expect(graphite).toContain(`${CSS_TOKEN_MAP[key]}: ${THEMES.graphite.palette[key]};`);
    }
    THEMES.graphite.palette.barIdle.forEach((stop, index) => {
      expect(graphite).toContain(`${CSS_BAR_IDLE_TOKENS[index]}: ${stop};`);
    });

    const amber = cssBlock('[data-theme="amber"]');
    for (const key of PALETTE_KEYS) {
      expect(amber).toContain(`${CSS_TOKEN_MAP[key]}: ${THEMES.amber.palette[key]};`);
    }
    THEMES.amber.palette.barIdle.forEach((stop, index) => {
      expect(amber).toContain(`${CSS_BAR_IDLE_TOKENS[index]}: ${stop};`);
    });
  });
});

describe("主题回退", () => {
  it("只认两套已知主题", () => {
    expect(THEME_IDS).toEqual(["graphite", "amber"]);
    expect(isThemeId("graphite")).toBe(true);
    expect(isThemeId("amber")).toBe(true);
    expect(isThemeId("neon")).toBe(false);
    expect(isThemeId(null)).toBe(false);
    expect(isThemeId(2)).toBe(false);
  });

  it("非法/旧存值回退默认主题，不抛错", () => {
    expect(themeOf("neon").id).toBe(DEFAULT_THEME_ID);
    expect(themeOf(undefined).id).toBe(DEFAULT_THEME_ID);
    expect(themeOf("amber").id).toBe("amber");
  });
});

describe("颜色工具", () => {
  it("对比度符合 WCAG 已知值", () => {
    expect(contrastRatio("#ffffff", "#000000")).toBeCloseTo(21, 1);
    expect(contrastRatio("#000000", "#000000")).toBeCloseTo(1, 5);
    // 石墨主题正文在面板上的实测值，作为回归基线
    expect(contrastRatio(THEMES.graphite.palette.text, THEMES.graphite.palette.panel)).toBeCloseTo(
      14.77,
      1,
    );
  });

  it("相对亮度对纯白/纯黑分别取 1 和 0", () => {
    expect(relativeLuminance("#ffffff")).toBeCloseTo(1, 5);
    expect(relativeLuminance("#000000")).toBeCloseTo(0, 5);
  });

  it("mixHex 两端与中间值", () => {
    expect(mixHex("#000000", "#ffffff", 0)).toBe("#000000");
    expect(mixHex("#000000", "#ffffff", 1)).toBe("#ffffff");
    expect(mixHex("#000000", "#ffffff", 0.5)).toBe("#808080");
  });

  it("hex 解析拒绝非法输入", () => {
    expect(hexToRgb("#5eead4")).toEqual({ r: 94, g: 234, b: 212 });
    expect(() => hexToRgb("teal")).toThrow();
  });

  it("Mantine 10 阶由 accent 派生，第 6 阶就是 accent", () => {
    for (const id of THEME_IDS) {
      const accent = THEMES[id].palette.accent;
      const shades = accentShades(accent);
      expect(shades).toHaveLength(10);
      expect(shades[6]).toBe(accent);
      expect(new Set(shades).size).toBeGreaterThan(6);
    }
  });
});
