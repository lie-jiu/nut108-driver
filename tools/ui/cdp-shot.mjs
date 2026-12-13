/**
 * 用 CDP 截取 Tauri WebView（或任何 Chromium 页面）的当前画面。
 *
 * 用法：
 *   1. 启动应用时带 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`
 *   2. `node tools/ui/cdp-shot.mjs <输出.png> [端口]`
 *
 * 环境变量：
 *   CDP_NAVIGATE=http://localhost:1420/?page=lighting   截图前先导航
 *   CDP_WAIT_MS=9000                                     导航/加载后等待的毫秒数
 */
import { writeFileSync } from "node:fs";

import { connect, sleep } from "./cdp.mjs";

const output = process.argv[2] ?? "webview.png";
const port = process.argv[3] ?? "9223";

const cdp = await connect(port);
try {
  await cdp.send("Page.enable");
  const navigate = process.env.CDP_NAVIGATE;
  if (navigate) {
    await cdp.send("Page.navigate", { url: navigate });
  }
  const waitMs = Number(process.env.CDP_WAIT_MS ?? 2500);
  await sleep(waitMs);
  writeFileSync(output, await cdp.screenshot());
  console.log(`wrote ${output} (${cdp.page.title} · ${cdp.page.url})`);
} finally {
  cdp.close();
}
