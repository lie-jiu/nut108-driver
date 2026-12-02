/**
 * 前端交互冒烟：验证单页工作台的验收清单。
 *
 *   pnpm dev &                                  # vite 在 1420
 *   chrome --headless=new --remote-debugging-port=9224 --window-size=1440,920 about:blank &
 *   node tools/ui-smoke.mjs 9224 .workbuddy
 *   kill %2                                     # 收尾按 PID 杀，别 `taskkill /IM chrome.exe`
 *
 * 覆盖：
 * - 启动自动连接、3D/2D 画布常驻、仅一个主视图
 * - 选中键 → 功能列表 + 小字默认键码 → 草稿/确认/零写/读回
 * - 灯效模式互斥：单色常量隐藏速度，切模式后无关配置完全消失
 * - 宏抽屉覆盖灯效栏，收起后灯效模式不变
 * - 设置抽屉五个分区、开机自启保存
 * - 音乐律动启停/暂停
 *
 * mock 会把每个命令的调用次数记在 `window.__nut108Mock.calls`，
 * 「零写帧」的断言就是写命令的调用次数为 0。
 */
import { writeFileSync } from "node:fs";

import { connect, sleep } from "./cdp.mjs";

const port = process.argv[2] ?? "9224";
const outDir = process.argv[3] ?? ".";
const base = process.env.SMOKE_BASE_URL ?? "http://localhost:1420";
const RHYTHM_BAND_COUNT = 21;

const cdp = await connect(port);
const results = [];

/**
 * @param {string} name
 * @param {boolean} ok
 * @param {string} [detail]
 */
function check(name, ok, detail = "") {
  results.push({ name, ok });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? ` — ${detail}` : ""}`);
}

const text = (selector) =>
  cdp.evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent ?? ""`);
const exists = (selector) =>
  cdp.evaluate(`Boolean(document.querySelector(${JSON.stringify(selector)}))`);
const calls = (command) =>
  cdp.evaluate(`window.__nut108Mock?.calls?.[${JSON.stringify(command)}] ?? 0`);
const clickTestId = (id) =>
  cdp.evaluate(`document.querySelector('[data-testid="${id}"]')?.click()`);
const clickText = (selector, value) =>
  cdp.evaluate(
    `[...document.querySelectorAll(${JSON.stringify(selector)})].find((el) => el.textContent === ${JSON.stringify(value)})?.click()`,
  );

try {
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  // ?view=2d 绕开 WebGL；?mode=2 固定灯效模式；?effects=0 固定动态列表折叠，
  // 避免上一次留下的 localStorage 影响断言。单页 UI 本身与查询参数无关。
  await cdp.send("Page.navigate", { url: `${base}/?view=2d&mode=2&effects=0` });
  await sleep(2600);

  const badge = await text('[data-testid="device-state"]');
  check("启动后自动连接（mock 设备）", /已连接/.test(badge), badge);
  const startupKeymapCalls = await calls("read_keymap");
  check("启动只刷新一次设备数据", startupKeymapCalls === 1, `read_keymap ${startupKeymapCalls} 次`);
  const statusBadge = await text('[data-testid="device-status-badge"]');
  check("顶栏显示连接方式徽章", /USB 有线/.test(statusBadge), statusBadge);

  const canvases = await cdp.evaluate(
    `document.querySelectorAll('.stage-canvas').length + '/' + document.querySelectorAll('.kb2d-key').length`,
  );
  check(
    "主视图常驻：只有一个画布且键帽已渲染",
    canvases === "1/109",
    canvases,
  );
  const hasOldNav = await exists(".pane-rail");
  check("不再有旧的多页侧栏", !hasOldNav);
  const barExists = await exists('[data-testid="lighting-bar"]');
  check("底部灯效栏常驻", barExists);

  await cdp.evaluate(`document.querySelectorAll('.kb2d-key')[41].click()`);
  await sleep(350);
  const inspectorOpen = await cdp.evaluate(
    `document.querySelector('[data-testid="key-inspector"]')?.classList.contains('is-open')`,
  );
  check("点键帽后按键检查器就位", inspectorOpen === true, String(inspectorOpen));
  const defaultInfo = await text('[data-testid="default-keycode"]');
  check(
    "面板以小字标注默认键码与第 0 层",
    /默认键码/.test(defaultInfo) && /第 0 层/.test(defaultInfo),
    defaultInfo.slice(0, 60),
  );

  await cdp.evaluate(
    `[...document.querySelectorAll('.ki-item')].find((el) => el.firstElementChild?.textContent === 'KC_B')?.click()`,
  );
  await sleep(300);
  const draftBefore = await text('[data-testid="draft-count"]');
  check("赋值后草稿计数变为 1 处", /1 处待写入/.test(draftBefore), draftBefore);

  await clickTestId("apply-layer");
  await sleep(650);
  const dialog = await text('[role="dialog"]');
  check("点「应用本层」先弹确认框", dialog.length > 0);
  check(
    "弹窗写明官方页面占用与互相覆盖风险",
    /官方网页驱动/.test(dialog) && /WebHID/.test(dialog) && /互相覆盖/.test(dialog),
  );
  check("弹窗写明本次改动范围", /1 个键位/.test(dialog));
  writeFileSync(`${outDir}/smoke-confirm.png`, await cdp.screenshot());

  await clickTestId("confirm-cancel");
  await sleep(700);
  const dialogAfterCancel = await text('[role="dialog"]');
  check("点「取消」后弹窗关闭", dialogAfterCancel === "", dialogAfterCancel.slice(0, 40));
  const applyCallsAfterCancel = await calls("apply_layer");
  check("取消路径零写命令", applyCallsAfterCancel === 0, `apply_layer 调用 ${applyCallsAfterCancel} 次`);
  const draftAfterCancel = await text('[data-testid="draft-count"]');
  check("取消后草稿保留", /1 处待写入/.test(draftAfterCancel), draftAfterCancel);
  const toastAfterCancel = await text(".toast");
  check("取消后没有「读回一致」成功提示", !/读回一致/.test(toastAfterCancel), toastAfterCancel);
  writeFileSync(`${outDir}/smoke-cancelled.png`, await cdp.screenshot());

  await clickTestId("apply-layer");
  await sleep(650);
  await clickTestId("confirm-ok");
  await sleep(1500);
  const applyCallsAfterOk = await calls("apply_layer");
  check("确认后才下发写命令", applyCallsAfterOk === 1, `apply_layer 调用 ${applyCallsAfterOk} 次`);
  const draftAfterOk = await text('[data-testid="draft-count"]');
  check("写入成功后草稿清空", /无改动/.test(draftAfterOk), draftAfterOk);
  const toastAfterOk = await text(".toast");
  check("写入成功有读回一致提示", /读回一致/.test(toastAfterOk), toastAfterOk);
  writeFileSync(`${outDir}/smoke-applied.png`, await cdp.screenshot());

  await clickTestId("layer-tab-2");
  await sleep(400);
  const draftAfterSwitch = await text('[data-testid="draft-count"]');
  check("切层后草稿清空", /无改动/.test(draftAfterSwitch), draftAfterSwitch);

  // ---------- 灯效栏：模式互斥 ----------
  const solidConfig = await cdp.evaluate(
    `JSON.stringify({
      effect: Boolean(document.querySelector('[data-testid="lighting-config-effect"]')),
      speed: Boolean(document.querySelector('[data-testid="lighting-speed"]')),
      rhythm: Boolean(document.querySelector('[data-testid="lighting-config-rhythm"]')),
      paint: Boolean(document.querySelector('[data-testid="lighting-config-paint"]')),
    })`,
  );
  check(
    "单色常量只显示颜色/亮度，隐藏速度",
    solidConfig === JSON.stringify({ effect: true, speed: false, rhythm: false, paint: false }),
    solidConfig,
  );

  // 动态效果默认折叠，展开/收起都由底栏开关控制。
  const dynamicHidden = await cdp.evaluate(
    `!document.querySelector('[data-testid="lighting-mode-effect-13"]') && document.querySelector('[data-testid="toggle-dynamic-effects"]')?.getAttribute('aria-expanded') === 'false'`,
  );
  check("动态灯效默认折叠", dynamicHidden === true, String(dynamicHidden));
  await clickTestId("toggle-dynamic-effects");
  await sleep(250);
  const dynamicShown = await cdp.evaluate(
    `Boolean(document.querySelector('[data-testid="lighting-mode-effect-13"]')) && document.querySelector('[data-testid="toggle-dynamic-effects"]')?.getAttribute('aria-expanded') === 'true'`,
  );
  check("展开后显示动态效果", dynamicShown === true, String(dynamicShown));
  writeFileSync(`${outDir}/smoke-dynamic.png`, await cdp.screenshot());
  await clickTestId("toggle-dynamic-effects");
  await sleep(250);
  const dynamicCollapsed = await cdp.evaluate(
    `!document.querySelector('[data-testid="lighting-mode-effect-13"]')`,
  );
  check("动态灯效可再次收起", dynamicCollapsed === true, String(dynamicCollapsed));

  // ---------- 单键上色：读设备当前灯色（只读预览） ----------
  await clickTestId("lighting-mode-paint");
  await sleep(400);
  const paintPanel = await exists('[data-testid="lighting-config-paint"]');
  check("单键上色分区渲染", paintPanel);
  await clickTestId("open-device-colors");
  await sleep(300);
  await clickText("button", "读取灯色");
  await sleep(700);
  const swatches = await cdp.evaluate(
    `document.querySelectorAll('[data-testid="device-color-strip"] span').length`,
  );
  check("读取设备当前灯色得到 130 颗", swatches === 130, `${swatches} 颗`);
  const colorCalls = await calls("read_led_colors");
  check("读色走只读命令", colorCalls === 1, `read_led_colors ${colorCalls} 次`);
  writeFileSync(`${outDir}/smoke-device-colors.png`, await cdp.screenshot());
  // 弹层是 portal 里的 role=dialog，验完收起，后面的「无阻断弹窗」断言才成立
  await clickTestId("open-device-colors");
  await sleep(250);

  await clickTestId("lighting-mode-rhythm");
  await sleep(400);
  const rhythmOnly = await cdp.evaluate(
    `JSON.stringify({
      effect: Boolean(document.querySelector('[data-testid="lighting-config-effect"]')),
      speed: Boolean(document.querySelector('[data-testid="lighting-speed"]')),
      rhythm: Boolean(document.querySelector('[data-testid="lighting-config-rhythm"]')),
      paint: Boolean(document.querySelector('[data-testid="lighting-config-paint"]')),
    })`,
  );
  check(
    "切到音乐律动后单色/上色控件完全消失",
    rhythmOnly === JSON.stringify({ effect: false, speed: false, rhythm: true, paint: false }),
    rhythmOnly,
  );

  // ---------- 宏抽屉覆盖灯效栏 ----------
  // 先切到单色呼吸，验证抽屉开合不会改动底栏模式。
  await clickTestId("lighting-mode-effect-5");
  await sleep(300);
  await clickTestId("macro-toggle");
  await sleep(450);
  const macroState = await cdp.evaluate(
    `(() => {
      const lb = document.querySelector('[data-testid="lighting-bar"]')?.getBoundingClientRect();
      const panel = document.querySelector('.macro-drawer-panel')?.getBoundingClientRect();
      return JSON.stringify({
        panel: Boolean(panel),
        bar: Boolean(lb),
        covers: Boolean(lb && panel && panel.top <= lb.top + 1 && panel.bottom >= lb.bottom - 1),
        used: document.querySelector('[data-testid="macro-used"]')?.textContent ?? '',
        mode: document.querySelector('[data-testid="lighting-mode-effect-5"]')?.getAttribute('aria-selected'),
      });
    })()`,
  );
  const macro = JSON.parse(macroState);
  check("宏抽屉展开后是覆盖层且灯效栏仍在 DOM", macro.panel && macro.bar, macroState);
  check("宏抽屉真正盖住灯效栏", macro.covers === true, macroState);
  check("宏抽屉读取了宏缓冲", /缓冲/.test(macro.used), macro.used);
  await clickTestId("macro-toggle");
  await sleep(350);
  const macroClosed = await cdp.evaluate(
    `JSON.stringify({
      panel: Boolean(document.querySelector('.macro-drawer-panel')),
      mode: document.querySelector('[data-testid="lighting-mode-effect-5"]')?.getAttribute('aria-selected'),
    })`,
  );
  check(
    "宏抽屉收起后灯效模式原样保留",
    macroClosed === JSON.stringify({ panel: false, mode: "true" }),
    macroClosed,
  );

  // ---------- 设置抽屉五个分区 ----------
  await clickTestId("open-settings");
  await sleep(450);
  const settingsOpen = await cdp.evaluate(
    `document.querySelector('[data-testid="settings-drawer"]')?.closest('.settings-overlay')?.classList.contains('is-open')`,
  );
  check("设置入口打开统一设置抽屉", settingsOpen === true, String(settingsOpen));
  const navCount = await cdp.evaluate(`document.querySelectorAll('.settings-nav-item').length`);
  check("设置包含五个分区", navCount === 5, `${navCount} 个`);

  const sections = ["general", "profiles", "startup", "about", "license"];
  const missing = [];
  for (const key of sections) {
    await clickTestId(`settings-nav-${key}`);
    await sleep(160);
    if (!(await exists(`[data-testid="settings-section-${key}"]`))) {
      missing.push(key);
    }
  }
  check("五个分区都能打开", missing.length === 0, missing.join(","));

  await clickTestId("settings-nav-about");
  await sleep(200);
  const aboutText = await text('[data-testid="settings-section-about"]');
  check(
    "关于分区含版本与致谢",
    /NUT108 Driver/.test(aboutText) && /致谢/.test(aboutText) && /v0\.0\.0-mock/.test(aboutText),
    aboutText.slice(0, 80),
  );
  await clickTestId("settings-nav-license");
  await sleep(200);
  const licenseText = await text('[data-testid="settings-section-license"]');
  check(
    "开源说明含许可证、源码与使用条款",
    /GPL-3\.0-or-later/.test(licenseText) &&
      /github\.com\/lie-jiu\/nut108-driver/.test(licenseText) &&
      /使用条款/.test(licenseText),
    licenseText.slice(0, 80),
  );

  await clickTestId("settings-nav-startup");
  await sleep(200);
  await cdp.evaluate(`document.querySelector('[aria-label="开机自启"]').click()`);
  await sleep(200);
  const startupDirty = await text('[data-testid="settings-section-startup"]');
  check("切换自启后出现未保存标记", /未保存/.test(startupDirty), startupDirty.slice(0, 50));
  await clickTestId("startup-save");
  await sleep(600);
  const startupCalls = await calls("update_app_settings");
  check("保存开机自启调用后端", startupCalls === 1, `update_app_settings 调用 ${startupCalls} 次`);
  const startupSaved = await text('[data-testid="settings-section-startup"]');
  check("保存后回到已同步", /已同步/.test(startupSaved) && !/未保存/.test(startupSaved));
  writeFileSync(`${outDir}/smoke-settings.png`, await cdp.screenshot());
  await clickTestId("settings-close");
  await sleep(350);
  const settingsClosed = await cdp.evaluate(
    `document.querySelector('[data-testid="settings-drawer"]')?.closest('.settings-overlay')?.classList.contains('is-open')`,
  );
  check("设置抽屉可关闭", settingsClosed === false, String(settingsClosed));

  // ---------- 装饰灯预览色（硬件无读回，本地示意） ----------
  await clickText("button", "装饰灯");
  await sleep(300);
  await clickTestId("arrow-swatch-ff4d4f");
  await sleep(200);
  const swatchOn = await cdp.evaluate(
    `document.querySelector('[data-testid="arrow-swatch-ff4d4f"]')?.getAttribute('aria-pressed')`,
  );
  check("装饰灯预览色可切换", swatchOn === "true", String(swatchOn));
  await clickTestId("arrow-swatch-3ad9ef");
  await clickText("button", "装饰灯");
  await sleep(250);

  // ---------- 音乐律动 ----------
  await clickTestId("lighting-mode-rhythm");
  await sleep(450);
  const bars = await cdp.evaluate(`document.querySelectorAll('.spectrum-bar').length`);
  check("律动模式渲染 21 段电平", bars === RHYTHM_BAND_COUNT, `${bars} 段`);

  await cdp.evaluate(`document.querySelector('[aria-label="音乐律动开关"]').click()`);
  await sleep(500);
  const rhythmDialog = await text('[role="dialog"]');
  check("开始律动前弹确认框", /开始音乐律动/.test(rhythmDialog), rhythmDialog.slice(0, 40));
  await clickTestId("confirm-ok");
  await sleep(800);
  const runningStats = await text('[data-testid="rhythm-stats"]');
  check("启动后显示帧率与包/s", /fps/.test(runningStats) && /包\/s/.test(runningStats), runningStats);
  const liveBadge = await text('[data-testid="live-preview-badge"]');
  check("律动中出现实时预览徽章", /律动镜像/.test(liveBadge) && /fps/.test(liveBadge), liveBadge);
  const liveKeys = await cdp.evaluate(
    `[...document.querySelectorAll('.kb2d-key')].filter((el) => el.style.background.startsWith('rgb')).length`,
  );
  check("2D 键帽吃到实时灯色", liveKeys > 0, `${liveKeys} 颗`);

  await clickText("button", "暂停");
  await sleep(450);
  const pausedStats = await text('[data-testid="rhythm-stats"]');
  check("暂停后包/s 归零", /0 包\/s/.test(pausedStats), pausedStats);

  await clickText("button", "停止");
  await sleep(450);
  const stoppedStats = await text('[data-testid="rhythm-stats"]');
  check("停止后回到未启动文案", /静音时 0 包\/s/.test(stoppedStats), stoppedStats);
  let badgeAfterStop = true;
  for (let attempt = 0; attempt < 5; attempt += 1) {
    await sleep(200);
    badgeAfterStop = await exists('[data-testid="live-preview-badge"]');
    if (!badgeAfterStop) {
      break;
    }
  }
  check("停止后实时预览消失", badgeAfterStop === false, String(badgeAfterStop));

  // ---------- 固件效果回读预览 ----------
  await clickTestId("open-device-colors");
  await sleep(300);
  const previewSwitch = await exists('[data-testid="led-preview-switch"]');
  check("灯色弹层提供实时预览开关", previewSwitch === true, String(previewSwitch));
  await clickTestId("led-preview-switch");
  await sleep(500);
  const readbackBadge = await text('[data-testid="live-preview-badge"]');
  check("固件回读出现实时预览徽章", /固件回读/.test(readbackBadge), readbackBadge);
  await clickTestId("led-preview-switch");
  await sleep(350);
  const badgeAfterPreviewOff = await exists('[data-testid="live-preview-badge"]');
  check("关闭回读后预览消失", badgeAfterPreviewOff === false, String(badgeAfterPreviewOff));
  // 收起弹层，后面的「断开后无阻断弹窗」才不会把 Popover 当成对话框。
  await clickTestId("open-device-colors");
  await sleep(250);

  // ---------- 断开后主视图不空白 ----------
  await clickText("button", "断开");
  await sleep(700);
  const disconnected = await text('[data-testid="device-state"]');
  const stageAlive = await cdp.evaluate(
    `Boolean(document.querySelector('.stage-canvas .kb2d') || document.querySelector('.stage-canvas canvas'))`,
  );
  check("断开设备后仍是未连接状态", /未连接/.test(disconnected), disconnected);
  check("断开设备后 3D/2D 主视图不空白", stageAlive === true, String(stageAlive));
  const blockingDialog = await text('[role="dialog"]');
  check("断开后没有阻断弹窗", blockingDialog === "", blockingDialog.slice(0, 40));
  writeFileSync(`${outDir}/smoke-disconnected.png`, await cdp.screenshot());

  // ---------- 3D：未连接也常驻，画布上没有快捷灯效按钮 ----------
  // 先按 Esc 清掉选中键，确保相机回到全景（也是「Esc 回到全屏」的验收）。
  await cdp.evaluate(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  await sleep(500);
  const clearedSelection = await cdp.evaluate(
    `!document.querySelector('[data-testid="key-inspector"]')?.classList.contains('is-open')`,
  );
  check("Esc 清除选中键并回到全景", clearedSelection === true, String(clearedSelection));

  await cdp.evaluate(
    `[...document.querySelectorAll('.stage-toolbar .mantine-SegmentedControl-label')].find((el) => el.textContent === '3D')?.click()`,
  );
  await sleep(600);
  const view3d = await cdp.evaluate(
    `JSON.stringify({
      canvas: Boolean(document.querySelector('.stage-canvas canvas')),
      keys2d: document.querySelectorAll('.kb2d-key').length,
    })`,
  );
  check("未连接时切到 3D 仍有画布", view3d === JSON.stringify({ canvas: true, keys2d: 0 }), view3d);
  const noShortcut = await cdp.evaluate(
    `!document.querySelector('[data-testid="arrow-light-hotspot"]') && !document.querySelector('.arrow-quick-menu')`,
  );
  check("画布里不再有快捷灯效按钮", noShortcut === true, String(noShortcut));
  writeFileSync(`${outDir}/smoke-3d.png`, await cdp.screenshot());
} finally {
  cdp.close();
}

const failed = results.filter((result) => !result.ok);
console.log(`\n${results.length - failed.length}/${results.length} 通过`);
if (failed.length > 0) {
  process.exitCode = 1;
}
