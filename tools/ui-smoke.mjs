/**
 * 前端交互冒烟：验证「所有写设备动作先弹窗，取消时零写命令，确认后才写」。
 *
 * 必须对着**浏览器预览（mock 设备）**跑，不要指向真实 Tauri 窗口：
 *   pnpm dev &                                  # vite 在 1420
 *   chrome --headless=new --remote-debugging-port=9224 --window-size=1440,920 about:blank &
 *   node tools/ui-smoke.mjs 9224 .workbuddy
 *   kill %2                                     # 收尾按 PID 杀，别 `taskkill /IM chrome.exe`
 *
 * mock 会把每个命令的调用次数记在 `window.__nut108Mock.calls`，
 * 「零写帧」的断言就是写命令的调用次数为 0。
 *
 * Chrome 用独立的 `--user-data-dir=<临时目录>`，避免接管用户正在用的浏览器实例。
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

const text = (selector) => cdp.evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent ?? ""`);
const calls = (command) =>
  cdp.evaluate(`window.__nut108Mock?.calls?.[${JSON.stringify(command)}] ?? 0`);

try {
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  await cdp.send("Page.navigate", { url: `${base}/?view=2d` });
  await sleep(2500);

  const badge = await text('[data-testid="device-state"]');
  check("启动后自动连接（mock 设备）", /已连接/.test(badge), badge);
  const startupKeymapCalls = await calls("read_keymap");
  check("启动只刷新一次设备数据", startupKeymapCalls === 1, `read_keymap ${startupKeymapCalls} 次`);

  await cdp.evaluate(`document.querySelectorAll('.kb2d-key')[41].click()`);
  await sleep(250);
  const inspector = await text(".inspector");
  check("点键帽后出现键码选择器", /当前键码/.test(inspector));

  await cdp.evaluate(
    `[...document.querySelectorAll('.picker-item')].find((el) => el.textContent === 'KC_B').click()`,
  );
  await sleep(250);
  const draftBefore = await text('[data-testid="draft-count"]');
  check("赋值后草稿计数变为 1 处", /1 处待写入/.test(draftBefore), draftBefore);

  await cdp.evaluate(`document.querySelector('[data-testid="apply-layer"]').click()`);
  await sleep(600);
  const dialog = await text('[role="dialog"]');
  check("点「应用本层」先弹确认框", dialog.length > 0);
  check(
    "弹窗写明官方页面占用与互相覆盖风险",
    /官方网页驱动/.test(dialog) && /WebHID/.test(dialog) && /互相覆盖/.test(dialog),
  );
  check("弹窗写明本次改动范围", /1 个键位/.test(dialog));
  writeFileSync(`${outDir}/smoke-confirm.png`, await cdp.screenshot());

  await cdp.evaluate(`document.querySelector('[data-testid="confirm-cancel"]').click()`);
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

  await cdp.evaluate(`document.querySelector('[data-testid="apply-layer"]').click()`);
  await sleep(600);
  await cdp.evaluate(`document.querySelector('[data-testid="confirm-ok"]').click()`);
  await sleep(1500);
  const applyCallsAfterOk = await calls("apply_layer");
  check("确认后才下发写命令", applyCallsAfterOk === 1, `apply_layer 调用 ${applyCallsAfterOk} 次`);
  const draftAfterOk = await text('[data-testid="draft-count"]');
  check("写入成功后草稿清空", /无改动/.test(draftAfterOk), draftAfterOk);
  const toastAfterOk = await text(".toast");
  check("写入成功有读回一致提示", /读回一致/.test(toastAfterOk), toastAfterOk);
  writeFileSync(`${outDir}/smoke-applied.png`, await cdp.screenshot());

  // 换层后草稿与选中都应清空
  await cdp.evaluate(`document.querySelector('[data-testid="layer-tab-2"]').click()`);
  await sleep(400);
  const draftAfterSwitch = await text('[data-testid="draft-count"]');
  check("切层后草稿清空", /无改动/.test(draftAfterSwitch), draftAfterSwitch);

  // M7 律动页：21 段电平、启停确认、暂停保持、停止交还
  await cdp.evaluate(
    `[...document.querySelectorAll('.pane-rail-item')].find((el) => el.getAttribute('aria-label') === '律动')?.click()`,
  );
  await sleep(500);
  const bars = await cdp.evaluate(`document.querySelectorAll('.rhythm-spectrum-bar').length`);
  check("律动页渲染 21 段电平", bars === RHYTHM_BAND_COUNT, `${bars} 段`);

  // 开机自启开关：切换 → 保存；这里曾因在 setDraft updater 里读
  // event.currentTarget.checked 而在 React 19 下报 null，导致保存不生效。
  await cdp.evaluate(`document.querySelector('[aria-label="开机自启"]').click()`);
  await sleep(400);
  const dirtyBefore = await text(".pane-toolbar");
  check("切换自启后出现未保存标记", /设置未保存/.test(dirtyBefore), dirtyBefore.slice(0, 60));
  await cdp.evaluate(
    `[...document.querySelectorAll('button')].find((el) => el.textContent === '保存')?.click()`,
  );
  await sleep(500);
  const saveCalls = await calls("update_app_settings");
  check("保存设置调用后端", saveCalls === 1, `update_app_settings 调用 ${saveCalls} 次`);
  const dirtyAfter = await text(".pane-toolbar");
  check("保存后未保存标记消失", !/设置未保存/.test(dirtyAfter), dirtyAfter.slice(0, 60));

  await cdp.evaluate(`document.querySelector('[aria-label="音乐律动开关"]').click()`);
  await sleep(500);
  const rhythmDialog = await text('[role="dialog"]');
  check("开始律动前弹确认框", /开始音乐律动/.test(rhythmDialog), rhythmDialog.slice(0, 40));
  await cdp.evaluate(`document.querySelector('[data-testid="confirm-ok"]').click()`);
  await sleep(700);
  const runningStats = await text('[data-testid="rhythm-stats"]');
  check("启动后显示帧率与包/s", /fps/.test(runningStats) && /包\/s/.test(runningStats), runningStats);

  // 运行中改设置后「保存并重启」应 stop → start，让新参数立即生效
  await cdp.evaluate(`document.querySelector('[aria-label="开机自启"]').click()`);
  await sleep(300);
  await cdp.evaluate(`document.querySelector('[aria-label="保存并重启律动"]').click()`);
  await sleep(900);
  const saveRestartCalls = {
    save: await calls("update_app_settings"),
    stop: await calls("stop_rhythm"),
    start: await calls("start_rhythm"),
  };
  check(
    "保存并重启会重开律动",
    saveRestartCalls.save === 2 && saveRestartCalls.stop === 1 && saveRestartCalls.start === 2,
    JSON.stringify(saveRestartCalls),
  );
  const restartedStats = await text('[data-testid="rhythm-stats"]');
  check("重启后仍在推流", /fps/.test(restartedStats) && /包\/s/.test(restartedStats), restartedStats);

  // 恢复默认：先制造一处改动，再确认恢复
  await cdp.evaluate(`document.querySelector('[aria-label="开机自启"]').click()`);
  await sleep(300);
  await cdp.evaluate(`document.querySelector('[aria-label="恢复默认设置"]').click()`);
  await sleep(400);
  const resetDialog = await text('[role="dialog"]');
  check("恢复默认前弹确认框", /恢复默认/.test(resetDialog), resetDialog.slice(0, 40));
  await cdp.evaluate(`document.querySelector('[data-testid="confirm-ok"]').click()`);
  await sleep(900);
  const resetCalls = await calls("reset_app_settings");
  check("恢复默认调用后端", resetCalls === 1, `reset_app_settings 调用 ${resetCalls} 次`);
  const autostartChecked = await cdp.evaluate(
    `document.querySelector('[aria-label="开机自启"]').checked`,
  );
  check("恢复默认后自启关闭", autostartChecked === false, String(autostartChecked));
  const dirtyAfterReset = await text(".pane-toolbar");
  check("恢复默认后无未保存标记", !/设置未保存/.test(dirtyAfterReset), dirtyAfterReset.slice(0, 60));

  await cdp.evaluate(
    `[...document.querySelectorAll('button')].find((el) => el.textContent === '暂停')?.click()`,
  );
  await sleep(400);
  const pausedStats = await text('[data-testid="rhythm-stats"]');
  check("暂停后包/s 归零", /0 包\/s/.test(pausedStats), pausedStats);

  await cdp.evaluate(
    `[...document.querySelectorAll('button')].find((el) => el.textContent === '停止')?.click()`,
  );
  await sleep(400);
  const stoppedStats = await text('[data-testid="rhythm-stats"]');
  check("停止后回到未启动文案", /静音时 0 包\/s/.test(stoppedStats), stoppedStats);
} finally {
  cdp.close();
}

const failed = results.filter((result) => !result.ok);
console.log(`\n${results.length - failed.length}/${results.length} 通过`);
if (failed.length > 0) {
  process.exitCode = 1;
}
