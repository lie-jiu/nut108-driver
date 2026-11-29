// 诊断：确认 WebHID 的 inputreport 是否真的会触发。
import { writeFileSync } from "node:fs";

const [, , wsUrl] = process.argv;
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
  const devices = await navigator.hid.getDevices();
  const info = devices.map((d) => ({ vid: d.vendorId, pid: d.productId, name: d.productName, opened: d.opened, collections: d.collections?.length }));
  const isRawHid = (candidate) =>
    candidate.collections.some((collection) => collection.usagePage === 0xff60 && collection.usage === 0x61);
  const device = devices.find(isRawHid);
  if (!device) return JSON.stringify({ devices: info, error: "no-device" });
  if (!device.opened) await device.open();

  const got = [];
  const onReport = (event) => {
    got.push({ reportId: event.reportId, length: event.data.byteLength, bytes: Array.from(new Uint8Array(event.data.buffer)) });
  };
  device.addEventListener("inputreport", onReport);

  const frame = new Uint8Array(32);
  frame[0] = 0x01;
  let sentError = null;
  try {
    await device.sendReport(0, frame);
  } catch (error) {
    sentError = String(error);
  }
  await new Promise((resolve) => setTimeout(resolve, 1500));

  device.removeEventListener("inputreport", onReport);
  return JSON.stringify({ devices: info, sentError, received: got });
})()
`;

socket.addEventListener("open", async () => {
  await send("Runtime.enable");
  const result = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
  });
  writeFileSync(
    process.argv[3] ?? "webhid-diagnose.json",
    JSON.stringify(result.result?.result?.value ?? result, null, 2),
  );
  console.log(result.result?.result?.value ?? JSON.stringify(result.rest));
  socket.close();
});
