/**
 * 按指定视口截取页面，并顺带报告有没有横向溢出。
 *
 * `cdp-shot.mjs` 只能按窗口当前大小截图；Windows 上 Chrome 窗口最小宽度约 500，
 * `--window-size=375` 会按 500 布局再裁图，看上去像「按钮被裁掉 / 横向溢出」，
 * 很容易误判。这里走 CDP 的设备模拟（`Emulation.setDeviceMetricsOverride`），
 * 375 / 768 这类窄视口才是真的。
 *
 * 用法（先让页面带着调试端口跑起来，例如
 * `chrome --headless=new --remote-debugging-port=9223 http://127.0.0.1:5178/`）：
 *   node tools/ui/ui-shot.mjs 1440x900 out/1440.png
 *   node tools/ui/ui-shot.mjs 375x820 out/375.png "http://127.0.0.1:5178/?theme=amber"
 *
 * 环境变量：
 *   CDP_WAIT_MS=4000   导航后等待的毫秒数（默认 2500，3D 首帧建议 4000）
 */
import { writeFileSync } from "node:fs";

import { connect, sleep } from "./cdp.mjs";

const [size, output = "shot.png", url, port = "9223"] = process.argv.slice(2);
if (!size) {
  console.error("用法：node tools/ui/ui-shot.mjs <宽>x<高> <输出.png> [url] [端口]");
  process.exit(1);
}
const [width, height] = size.split("x").map(Number);
if (!Number.isFinite(width) || !Number.isFinite(height)) {
  console.error(`视口格式不对：${size}，应形如 1440x900`);
  process.exit(1);
}

const cdp = await connect(port);
try {
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: width < 700,
  });
  await cdp.send("Page.enable");
  if (url) {
    await cdp.send("Page.navigate", { url });
  }
  await sleep(Number(process.env.CDP_WAIT_MS ?? 2500));

  const raw = await cdp.evaluate(
    `JSON.stringify({
      vw: window.innerWidth,
      doc: document.documentElement.scrollWidth,
      body: document.body.scrollWidth,
    })`,
  );
  const layout = JSON.parse(raw);
  writeFileSync(output, await cdp.screenshot());
  console.log(`${width}x${height} → ${output} · vw=${layout.vw} doc=${layout.doc}`);
  if (layout.doc > layout.vw) {
    console.log("⚠ 页面比视口宽：存在横向溢出");
  }
} finally {
  cdp.close();
}
