/**
 * 前端交互冒烟：验证现行工作台（顶栏 + 3D 舞台 + 底栏折叠模式选择器 + 设置抽屉）。
 * 2026-12-11 `61c2695` 后：模式只有 lighting / rhythm / snake；宏在顶栏浮层，
 * 上色预设 / 设备 / 刷机在设置抽屉，DfuPage 以 embedded 方式内嵌在「刷机」分区。
 *
 *   cd web && pnpm dev                                   # vite 在 1420
 *   chrome --headless=new --disable-gpu \
 *     --remote-debugging-port=9224 --window-size=1440,920 about:blank &
 *   node tools/ui/ui-smoke.mjs 9224 .workbuddy
 *   kill %2                                               # 按 PID 收尾，别 taskkill /IM chrome.exe
 *
 * 覆盖分组：启动 / 导航 / 改键 / 灯效 / 上色 / 律动 / 宏 / 上色预设 / 设备 / 刷机 / 设置 / 断开。
 *
 * 安全断言（**不允许删减**）：
 * - 每个写设备动作都先弹确认框，弹窗写明官方网页驱动风险与本次改动范围；
 * - 取消路径零写命令（mock 把每个命令的调用次数记在 `window.__nut108Mock.calls`）。
 */
import { writeFileSync } from "node:fs";

import { connect, sleep } from "./cdp.mjs";

const port = process.argv[2] ?? "9224";
const outDir = process.argv[3] ?? ".";
const base = process.env.SMOKE_BASE_URL ?? "http://localhost:1420";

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
const disabled = (selector) =>
  cdp.evaluate(`document.querySelector(${JSON.stringify(selector)})?.disabled === true`);
const calls = (command) =>
  cdp.evaluate(`window.__nut108Mock?.calls?.[${JSON.stringify(command)}] ?? 0`);
const clickTestId = (id) =>
  cdp.evaluate(`document.querySelector('[data-testid="${id}"]')?.click()`);
const clickText = (selector, value) =>
  cdp.evaluate(
    `[...document.querySelectorAll(${JSON.stringify(selector)})].find((el) => el.textContent === ${JSON.stringify(value)})?.click()`,
  );
const count = (selector) => cdp.evaluate(`document.querySelectorAll(${JSON.stringify(selector)}).length`);
const setInput = (testId, value) =>
  cdp.evaluate(`(() => {
    const input = document.querySelector('[data-testid="${testId}"]');
    if (!input) return false;
    const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
    setter.call(input, ${JSON.stringify(value)});
    input.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  })()`);

async function waitFor(selector, timeout = 4000) {
  const started = Date.now();
  while (Date.now() - started < timeout) {
    if (await exists(selector)) {
      return true;
    }
    await sleep(120);
  }
  return false;
}

async function go(query) {
  await cdp.send("Page.navigate", { url: `${base}/?${query}` });
  await sleep(2200);
}

async function openSettingsSection(key) {
  await clickTestId("open-settings");
  await sleep(400);
  await clickTestId(`settings-nav-${key}`);
  await sleep(400);
}

async function closeSettings() {
  await cdp.evaluate(`document.querySelector('[data-testid="settings-drawer"] button[aria-label="关闭"]')?.click()`);
  await sleep(300);
}

async function confirmDialog(expectOk = true) {
  const opened = await waitFor('[role="dialog"]', 3000);
  if (!opened) {
    return { opened: false, body: "" };
  }
  const body = await text('[role="dialog"]');
  if (expectOk) {
    await clickTestId("confirm-ok");
  } else {
    await clickTestId("confirm-cancel");
  }
  await sleep(600);
  return { opened: true, body };
}

try {
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");

  /* ------------------------------ 启动 ------------------------------ */
  await go("view=2d");
  const badge = await text('[data-testid="device-state"]');
  check("启动后自动连接（mock 设备）", /已连接/.test(badge), badge);
  const startupKeymapCalls = await calls("read_keymap");
  check("启动只刷新一次设备数据", startupKeymapCalls === 1, `read_keymap ${startupKeymapCalls} 次`);
  const statusBadge = await text('[data-testid="device-status-badge"]');
  check("顶栏显示连接方式徽章", /USB 有线/.test(statusBadge), statusBadge);
  const canvases = await cdp.evaluate(
    `document.querySelectorAll('.stage-canvas').length + '/' + document.querySelectorAll('.kb2d-key').length`,
  );
  check("主视图常驻：只有一个画布且键帽已渲染", canvases === "1/109", canvases);
  check("底部配置坞常驻", await exists('[data-testid="dock"]'));
  check("不再有旧的多页侧栏", !(await exists(".pane-rail")));

  /* ------------------------------ 导航 ------------------------------ */
  await clickTestId("mode-picker-trigger");
  await sleep(300);
  const modeCount = await count('[data-testid="mode-picker-menu"] [data-testid^="mode-"]');
  check("底栏折叠选择器有 3 个模式", modeCount === 3, String(modeCount));
  await clickTestId("mode-picker-trigger");
  await sleep(200);

  /* ------------------------------ 改键 ------------------------------ */
  await cdp.evaluate(`document.querySelectorAll('.kb2d-key')[41].click()`);
  await sleep(400);
  check("点键帽后按键检查器就位", await exists('[data-testid="key-inspector"].is-open'));
  const defaultInfo = await text('[data-testid="default-keycode"]');
  check("面板标注默认键码与第 0 层", /默认键码/.test(defaultInfo) && /第 0 层/.test(defaultInfo), defaultInfo.slice(0, 60));

  await cdp.evaluate(
    `[...document.querySelectorAll('.ki-item')].find((el) => el.firstElementChild?.textContent === 'KC_B')?.click()`,
  );
  await sleep(300);
  const draftBefore = await text('[data-testid="draft-count"]');
  check("赋值后草稿计数变为 1 处", /1 处待写入/.test(draftBefore), draftBefore);

  await clickTestId("apply-layer");
  const cancelled = await confirmDialog(false);
  check("点「应用本层」先弹确认框", cancelled.opened);
  check(
    "弹窗写明官方页面占用与互相覆盖风险",
    /官方网页驱动/.test(cancelled.body) && /WebHID/.test(cancelled.body) && /互相覆盖/.test(cancelled.body),
  );
  check("弹窗写明本次改动范围", /1 个键位/.test(cancelled.body));
  const applyCallsAfterCancel = await calls("apply_layer");
  check("取消路径零写命令", applyCallsAfterCancel === 0, `apply_layer 调用 ${applyCallsAfterCancel} 次`);
  const draftAfterCancel = await text('[data-testid="draft-count"]');
  check("取消后草稿保留", /1 处待写入/.test(draftAfterCancel), draftAfterCancel);
  const toastAfterCancel = await text(".toast");
  check("取消后没有「读回一致」成功提示", !/读回一致/.test(toastAfterCancel), toastAfterCancel);
  writeFileSync(`${outDir}/smoke-confirm.png`, await cdp.screenshot());

  await clickTestId("apply-layer");
  await confirmDialog(true);
  await sleep(1200);
  const applyCallsAfterOk = await calls("apply_layer");
  check("确认后才下发写命令", applyCallsAfterOk === 1, `apply_layer 调用 ${applyCallsAfterOk} 次`);
  const draftAfterOk = await text('[data-testid="draft-count"]');
  check("写入成功后草稿清空", /无改动/.test(draftAfterOk), draftAfterOk);
  const toastAfterOk = await text(".toast");
  check("写入成功有读回一致提示", /读回一致/.test(toastAfterOk), toastAfterOk);

  /* ------------------------------ 灯效 ------------------------------ */
  await go("view=2d&ctx=lighting&mode=2");
  check("单色常亮不渲染速度项", !(await exists('[data-testid="lighting-speed"]')));
  check("灯效上下文有效果选择", await exists('[data-testid="lighting-effect-select"]'));
  await go("view=2d&ctx=lighting");
  check("动态效果渲染速度项", await exists('[data-testid="lighting-speed"]'));
  await clickTestId("lighting-apply");
  const lightingConfirmed = await confirmDialog(true);
  check("灯效写入先弹确认框", lightingConfirmed.opened);
  await sleep(900);
  const lightingCalls = await calls("apply_lighting");
  check("确认后写入灯效一次", lightingCalls === 1, `apply_lighting ${lightingCalls} 次`);

  /* ------------------------------ 上色 ------------------------------ */
  await go("view=2d&ctx=paint");
  check("上色上下文有画笔与上色层开关", (await exists('[data-testid="paint-color"]')) && (await exists('[data-testid="paint-layer-switch"]')));
  check("上色上下文有快捷颜色", await exists('[data-testid="paint-presets"]'));
  await cdp.evaluate(`document.querySelectorAll('.kb2d-key')[10].click()`);
  await sleep(400);
  check("涂色模式点键帽不弹改键面板", !(await exists('[data-testid="key-inspector"]')));
  check("上色层实时下发命令已调用", (await calls("apply_paint_layer")) >= 1, `apply_paint_layer ${await calls("apply_paint_layer")} 次`);

  /* ------------------------------ 律动 ------------------------------ */
  await go("view=2d&ctx=rhythm");
  const bars = await count(".spectrum-slot");
  check("律动面板有 21 段频谱", bars === 21, String(bars));
  await clickTestId("rhythm-switch");
  const rhythmStarted = await confirmDialog(true);
  check("开始律动先弹确认框", rhythmStarted.opened);
  await sleep(1200);
  const statsRunning = await text('[data-testid="rhythm-stats"]');
  check("律动运行中有帧率与包/s", /fps/.test(statsRunning) && /包\/s/.test(statsRunning), statsRunning);
  await clickTestId("rhythm-pause");
  await sleep(700);
  const statsPaused = await text('[data-testid="rhythm-stats"]');
  check("暂停后保留最后一帧并标注已暂停", /已暂停/.test(statsPaused), statsPaused);
  await clickTestId("rhythm-stop");
  await sleep(600);
  check("停止律动交还固件", (await calls("stop_rhythm")) >= 1);

  /* ------------------------------ 宏（顶栏浮层） ------------------------------ */
  await go("view=2d");
  await clickTestId("open-macros");
  await sleep(400);
  check("宏浮层有槽位", (await count('[data-testid^="macro-slot-"]')) > 0);
  const usedBefore = await text('[data-testid="macro-used"]');
  await clickTestId("macro-add-action");
  await sleep(300);
  const usedAfter = await text('[data-testid="macro-used"]');
  check("加动作后缓冲占用变化", usedBefore !== usedAfter, `${usedBefore} → ${usedAfter}`);
  await clickTestId("macro-write");
  const macroConfirmed = await confirmDialog(true);
  check("写入宏先弹确认框", macroConfirmed.opened);
  await sleep(800);
  check("确认后写入宏一次", (await calls("write_macros")) === 1);

  /* ------------------------------ 上色预设（底栏色盘旁） ------------------------------ */
  await go("view=2d&ctx=lighting");
  await cdp.evaluate(`document.querySelector('.kb2d-key')?.click()`);
  await sleep(300);
  await cdp.evaluate(
    `document.querySelector('[data-testid="key-inspector"] button[aria-label^="选择颜色"]')?.click()`,
  );
  await sleep(400);
  check("底栏色盘旁有预设入口", await exists('[data-testid="paint-preset-trigger"]'));
  await clickTestId("paint-preset-trigger");
  await sleep(400);
  check("点击预设入口展开浮层列表", await exists('[data-testid="paint-preset-popover"]'));
  await clickTestId("paint-preset-add");
  await waitFor('[data-testid="paint-preset-prompt-dialog"]', 3000);
  await clickTestId("paint-preset-prompt-confirm");
  await sleep(800);
  check("＋保存上色预设调用一次", (await calls("paint_preset_save")) === 1);
  await clickTestId("paint-preset-trigger");
  await sleep(400);
  check("预设列表出现新预设", (await count('[data-testid^="paint-preset-option-"]')) >= 1);
  await cdp.evaluate(`document.querySelector('[data-testid^="paint-preset-option-"]')?.click()`);
  await sleep(400);
  check("选中预设后自动关闭列表", !(await exists('[data-testid="paint-preset-popover"]')));
  const presetToast = await text(".toast");
  check("应用上色预设给出提示", /已应用上色预设/.test(presetToast), presetToast);
  await openSettingsSection("presets");
  check("设置抽屉也有上色预设管理面板", await exists('[data-testid="paint-presets-panel"]'));
  await closeSettings();

  /* ------------------------------ 设备（设置抽屉） ------------------------------ */
  await go("view=2d");
  await openSettingsSection("device");
  await clickTestId("read-device-colors");
  await sleep(700);
  check("读取灯色后显示 130 颗色条", (await count('[data-testid="device-color-strip"] > span')) === 130);
  check("有实时预览开关", await exists('[data-testid="led-preview-switch"]'));
  check("有装饰灯预览色板", (await count('[data-testid^="arrow-swatch-"]')) === 7);
  check("有休眠输入", await exists('[data-testid="sleep-input"]'));
  check("设备分区不挂 DFU 面板（在刷机分区）", !(await exists('[data-testid="dfu-panel"]')));
  await closeSettings();

  /* ------------------------------ 刷机（设置抽屉的「刷机」分区） ------------------------------ */
  await go("view=2d");
  await openSettingsSection("flash");
  check("刷机页内嵌在设置抽屉", await exists('[data-testid="dfu-page"]'));
  check("刷机不顶掉 3D 舞台", (await count(".stage-canvas")) === 1);
  check("设置抽屉有刷机分区入口", await exists('[data-testid="settings-nav-flash"]'));
  const enterGuide = await text('[data-testid="dfu-guide-enter"]');
  check(
    "引导写明按键组合且不用拔电",
    /右 Shift \+ Esc/.test(enterGuide) && /不用拔线/.test(enterGuide),
    enterGuide.slice(0, 90),
  );
  const winGuide = await text('[data-testid="dfu-guide-win"]');
  check("引导说明 Windows 认不出 DFU 键盘是正常的", /未知设备/.test(winGuide), winGuide.slice(0, 60));
  check("引导给出 Zadig + WinUSB 绑定步骤", /Zadig/.test(winGuide) && /WinUSB/.test(winGuide));
  check("DFU 面板存在", await exists('[data-testid="dfu-panel"]'));
  check(
    "面板显示当前固件与可更新提示",
    /当前固件 69\.1\.0/.test(await text('[data-testid="dfu-fw-state"]')) &&
      /可更新到 69\.2\.1/.test(await text('[data-testid="dfu-fw-outdated"]')),
    await text('[data-testid="dfu-fw-state"]'),
  );
  check("一键更新是主操作", await exists('[data-testid="dfu-update-run"]'));
  check("一键还原官方固件是主操作", await exists('[data-testid="dfu-stock-run"]'));
  check("DFU 就绪时一键更新可用", !(await disabled('[data-testid="dfu-update-run"]')));
  await clickTestId("dfu-update-run");
  const updateConfirmed = await confirmDialog(true);
  check("一键更新先弹确认框并写明不可撤销", updateConfirmed.opened && /不可撤销/.test(updateConfirmed.body));
  await sleep(1500);
  check("确认后一键刷写一次", (await calls("dfu_install")) === 1);
  check("刷完给出结果行", await exists('[data-testid="dfu-result"]'));
  check("高级选项默认折叠（自定义刷写不暴露）", !(await exists('[data-testid="dfu-firmware-path"]')));
  await clickTestId("dfu-advanced");
  await sleep(400);
  check("展开高级选项后才有自定义刷写", await exists('[data-testid="dfu-firmware-path"]'));
  check("未解锁时刷写按钮禁用", await disabled('[data-testid="dfu-flash-run"]'));
  await clickTestId("dfu-unlock-switch");
  await setInput("dfu-firmware-path", "C:/fw/nut108.bin");
  await sleep(300);
  check("解锁并给出固件路径后刷写按钮可用", !(await disabled('[data-testid="dfu-flash-run"]')));
  await clickTestId("dfu-flash-run");
  await waitFor('[data-testid="dfu-typed-dialog"]', 3000);
  check("自定义刷写要求原样输入确认词", await disabled('[data-testid="dfu-typed-ok"]'));
  await setInput("dfu-typed-input", "刷写");
  await sleep(200);
  check("输入正确确认词后才放行", !(await disabled('[data-testid="dfu-typed-ok"]')));
  await clickTestId("dfu-typed-ok");
  await sleep(1500);
  check("确认词通过后刷写一次", (await calls("dfu_flash")) === 1);

  // 回到有画布的上下文：后面的断开断言仍要看 109 个键帽。
  await closeSettings();
  await go("view=2d");

  /* ------------------------------ 设置 ------------------------------ */
  await clickTestId("open-settings");
  await sleep(500);
  check("设置抽屉打开", await exists('[data-testid="settings-drawer"]'));
  const navCount = await count('[data-testid^="settings-nav-"]');
  check("设置抽屉有 7 个分区", navCount === 7, String(navCount));
  await clickTestId("settings-theme-amber");
  await sleep(400);
  const themeAttr = await cdp.evaluate(`document.documentElement.dataset.theme`);
  check("切换主题写 data-theme", themeAttr === "amber", String(themeAttr));
  await clickTestId("settings-theme-graphite");
  await clickTestId("settings-nav-startup");
  await sleep(300);
  await clickTestId("startup-autostart");
  await sleep(200);
  await clickTestId("startup-save");
  await sleep(600);
  check("开机自启保存一次", (await calls("update_app_settings")) === 1);
  await cdp.evaluate(`document.querySelector('[data-testid="settings-drawer"] button[aria-label="关闭"]')?.click()`);
  await sleep(400);

  /* ------------------------------ 断开 ------------------------------ */
  await cdp.evaluate(
    `[...document.querySelectorAll('header button')].find((el) => el.textContent === '断开')?.click()`,
  );
  await sleep(900);
  const disconnected = await text('[data-testid="device-state"]');
  check("断开后顶栏显示未连接", /未连接/.test(disconnected), disconnected);
  check("断开后主视图不空白", (await count(".kb2d-key")) === 109);
  writeFileSync(`${outDir}/smoke-disconnected.png`, await cdp.screenshot());
} catch (error) {
  check("冒烟脚本执行", false, String(error));
} finally {
  cdp.close();
}

const failed = results.filter((item) => !item.ok);
console.log(`\n${results.length - failed.length}/${results.length} 通过`);
if (failed.length > 0) {
  process.exitCode = 1;
}
