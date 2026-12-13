/**
 * 字体子集覆盖检查：确认「界面上出现的每一个字，要么在子集里，要么来自运行时数据」。
 *
 *   cd web && pnpm dev                                   # vite 在 1420
 *   chrome --headless=new --disable-gpu \
 *     --remote-debugging-port=9224 --window-size=1440,920 about:blank &
 *   node tools/ui/font-coverage.mjs 9224                     # 顺带截图到 .screenshots/font-coverage.png
 *
 * 判定逻辑：
 * - 子集字符集来自 `web/src/fonts/static-glyphs.txt`（构建字体时用的同一份清单）；
 * - 运行时数据字符集来自 `web/src/api/mock.ts` + `fixtures/**\/*.json`（mock 设备/方案名等，
 *   按设计不进子集，靠 Microsoft YaHei UI 回退）；
 * - 遍历 8 个模式 + 设置抽屉各页，收集 DOM 文本；
 * - 只要出现「既不在子集、也不在运行时数据源」的字，就说明静态文案漏采集了 → 退出码 1。
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { connect, sleep } from "./cdp.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "..", "..");
const port = process.argv[2] ?? "9224";
const base = process.env.SMOKE_BASE_URL ?? "http://localhost:1420";
const shotPath = path.join(ROOT, ".screenshots", "font-coverage.png");

const MODES = ["remap", "lighting", "paint", "rhythm", "macros", "profiles", "device", "dfu"];

const subset = new Set(readFileSync(path.join(ROOT, "web/src/fonts/static-glyphs.txt"), "utf8"));

function walk(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full, out);
    } else if (entry.name.endsWith(".json")) {
      out.push(full);
    }
  }
  return out;
}

const runtime = new Set();
for (const file of [path.join(ROOT, "web/src/api/mock.ts"), ...walk(path.join(ROOT, "fixtures"))]) {
  for (const ch of readFileSync(file, "utf8")) {
    runtime.add(ch);
  }
}

const cdp = await connect(port);
await cdp.send("Page.enable");
await cdp.send("Runtime.enable");

const collect = () =>
  cdp.evaluate(`(() => {
    const nodes = document.body?.innerText ?? "";
    return nodes;
  })()`);

const seen = new Map();
const record = (text) => {
  for (const ch of text) {
    if (ch.trim() === "") {
      continue;
    }
    seen.set(ch, (seen.get(ch) ?? 0) + 1);
  }
};

try {
  await cdp.send("Page.navigate", { url: `${base}/?view=2d&ctx=remap` });
  await sleep(2400);
  await cdp.evaluate("document.fonts.ready.then(() => true)");

  const faces = await cdp.evaluate(
    `[...document.fonts].filter((f) => f.family.includes("Noto Sans SC Subset")).map((f) => f.weight + ":" + f.status).join(",")`,
  );
  const bodyFamily = await cdp.evaluate("getComputedStyle(document.body).fontFamily");

  record(await collect());
  for (const mode of MODES) {
    await cdp.evaluate(`document.querySelector('[data-testid="mode-${mode}"]')?.click()`);
    await sleep(700);
    record(await collect());
  }

  // 设置抽屉：每个导航页的文案也要覆盖
  await cdp.evaluate(`document.querySelector('[data-testid="open-settings"]')?.click()`);
  await sleep(800);
  record(await collect());
  const navs = await cdp.evaluate(
    `[...document.querySelectorAll('[data-testid^="settings-nav-"]')].map((el) => el.dataset.testid)`,
  );
  for (const nav of navs ?? []) {
    await cdp.evaluate(`document.querySelector('[data-testid="${nav}"]')?.click()`);
    await sleep(400);
    record(await collect());
  }

  const shot = await cdp.screenshot();
  mkdirSync(path.dirname(shotPath), { recursive: true });
  writeFileSync(shotPath, shot);

  const missing = [...seen.entries()]
    .filter(([ch]) => !subset.has(ch))
    .sort((a, b) => b[1] - a[1]);
  const unexpected = missing.filter(([ch]) => !runtime.has(ch));

  console.log(`已加载字体面：${faces}`);
  console.log(`body font-family：${bodyFamily}`);
  console.log(`DOM 文本去重字符 ${seen.size} 个；子集未覆盖 ${missing.length} 个`);
  if (missing.length > 0) {
    console.log(
      `  回退渲染（预期来自 mock/运行时数据）：${missing.map(([ch, n]) => `${ch}×${n}`).join(" ")}`,
    );
  }
  if (unexpected.length > 0) {
    console.log(`  ⚠ 既不在子集也不在运行时数据源：${unexpected.map(([ch]) => ch).join("")}`);
    process.exitCode = 1;
  } else {
    console.log("  ✓ 静态文案 100% 命中子集，未覆盖的字全部来自运行时数据");
  }
  console.log(`截图：${path.relative(ROOT, shotPath)}`);
} finally {
  cdp.close();
}
