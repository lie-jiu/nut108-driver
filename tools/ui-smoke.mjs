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
} finally {
  cdp.close();
}

const failed = results.filter((result) => !result.ok);
console.log(`\n${results.length - failed.length}/${results.length} 通过`);
if (failed.length > 0) {
  process.exitCode = 1;
}
