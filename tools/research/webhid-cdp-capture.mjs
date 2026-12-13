// 通过 CDP 在真实 Chrome 里跑官方 WebHID 抓包。
// 用法：node tools/research/webhid-cdp-capture.mjs <ws-url> <out-file>
// 只读：只发查询命令（0x01/0x11/0x0C/0x0D/0x28/0x21 + 0x12 分块），不写设备。

import { writeFileSync } from "node:fs";

const [, , wsUrl, outFile] = process.argv;
if (!wsUrl || !outFile) {
  console.error("用法：node webhid-cdp-capture.mjs <ws-url> <out-file>");
  process.exit(2);
}

const socket = new WebSocket(wsUrl);
let nextId = 1;
const pending = new Map();

socket.addEventListener("message", (event) => {
  const message = JSON.parse(event.data);
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message);
    pending.delete(message.id);
  }
});

const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    socket.send(JSON.stringify({ id, method, params }));
  });

const expression = String.raw`
(async () => {
  const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(" ");

  // 同一 VID:PID 下可能有键盘/鼠标/raw HID 多个接口，必须按 usagePage 0xFF60 选
  const isRawHid = (candidate) =>
    candidate.collections.some(
      (collection) => collection.usagePage === 0xff60 && collection.usage === 0x61,
    );
  let device = (await navigator.hid.getDevices()).find(isRawHid);
  if (!device) {
    const picked = await navigator.hid.requestDevice({
      filters: [{ vendorId: 0x342d, productId: 0xe554, usagePage: 0xff60, usage: 0x61 }],
    });
    device = picked && picked.find(isRawHid);
  }
  if (!device) return JSON.stringify({ error: "no-device" });
  if (!device.opened) await device.open();

  const frames = [];
  const cap = (direction, payload, note) =>
    frames.push({ direction, note, hex: hex(payload), len: payload.length });

  async function send(payload, note, timeoutMs = 400) {
    const frame = new Uint8Array(32);
    frame.set(payload.slice(0, 32));
    const full = new Uint8Array(33);
    full.set(frame, 1);
    cap("tx", full, note);

    const answer = await new Promise((resolve) => {
      const onReport = (event) => {
        const data = new Uint8Array(event.data.buffer, event.data.byteOffset, event.data.byteLength);
        device.removeEventListener("inputreport", onReport);
        resolve(data);
      };
      device.addEventListener("inputreport", onReport);
      device.sendReport(0, frame).catch(() => resolve(null));
      setTimeout(() => {
        device.removeEventListener("inputreport", onReport);
        resolve(null);
      }, timeoutMs);
    });

    if (answer) cap("rx", answer, note);
    return answer;
  }

  const probe = [
    [[0x01], "GET_PROTOCOL_VERSION"],
    [[0x11], "GET_LAYER_COUNT"],
    [[0x0c], "MACRO_GET_COUNT"],
    [[0x0d], "MACRO_GET_BUFFER_SIZE"],
    [[0x28], "GET_FIRMWARE_TYPE"],
    [[0x21, 0x00], "VENDOR_0x21_PROBE"],
  ];
  for (const [payload, note] of probe) await send(payload, note);

  const layerBytes = 7 * 21 * 2;
  for (let offset = 0; offset < layerBytes; offset += 28) {
    const len = Math.min(28, layerBytes - offset);
    await send([0x12, (offset >> 8) & 0xff, offset & 0xff, len], "GET_KEYMAP offset=" + offset);
  }

  return JSON.stringify({
    device: {
      vendorId: device.vendorId,
      productId: device.productId,
      productName: device.productName,
    },
    frames,
  });
})()
`;

socket.addEventListener("open", async () => {
  await send("Runtime.enable");
  // 尽力而为：部分 Chrome 版本支持直接授予 hid 权限，失败就等选择框
  await send("Browser.setPermission", {
    permission: { name: "hid" },
    setting: "granted",
    origin: "http://localhost:4317",
  });

  const result = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
    timeout: 180000,
  });

  if (result.result?.exceptionDetails) {
    console.error(JSON.stringify(result.result.exceptionDetails, null, 2));
    process.exit(1);
  }
  const value = result.result?.result?.value;
  if (typeof value !== "string") {
    console.error("Unexpected result:", JSON.stringify(result));
    process.exit(1);
  }

  const parsed = JSON.parse(value);
  if (parsed.error) {
    console.error("capture failed:", parsed.error);
    process.exit(1);
  }

  const meta = {
    type: "meta",
    schema_version: 1,
    created_at: new Date().toISOString(),
    source: "official-webhid-capture",
    device: {
      vendor_id: parsed.device.vendorId,
      product_id: parsed.device.productId,
      product_name: parsed.device.productName,
      usage_page: 0xff60,
      usage: 0x61,
      interface: 1,
      report_size: 32,
      no_report_id: true,
    },
    firmware: { kind: "signalrgb", note: "probe 结果见帧 0x28" },
    captured_by: "chrome + webhid (CDP)",
    notes: "官方 WebHID 侧：sendReport(0, 32 字节)；tx 记录为 33 字节（首字节 0x00 即 report id）",
  };

  const lines = [JSON.stringify(meta)];
  parsed.frames.forEach((frame, index) => {
    lines.push(
      JSON.stringify({
        type: "frame",
        seq: index + 1,
        dir: frame.direction,
        // tx 帧首字节是 report id，命令号在第二个字节
        cmd: parseInt(frame.hex.split(" ")[frame.direction === "tx" ? 1 : 0], 16),
        hex: frame.hex,
        note: frame.note,
        expect_source: "measured",
      }),
    );
  });

  writeFileSync(outFile, lines.join("\n") + "\n", "utf8");
  console.log(`写入 ${outFile}：${parsed.frames.length} 帧`);
  socket.close();
});
