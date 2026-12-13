/**
 * 最小 CDP 客户端：连到第一个 page target，发命令、执行 JS、截图。
 *
 * 只依赖 Node 22+ 内置的 fetch 与 WebSocket，不引第三方包。
 */

/**
 * @param {string | number} port
 */
export async function connect(port = 9223) {
  const numeric = Number(port);
  const targets = await (await fetch(`http://127.0.0.1:${numeric}/json/list`)).json();
  const page = targets.find((target) => target.type === "page");
  if (!page) {
    throw new Error(`CDP 端口 ${numeric} 没有找到 page target`);
  }

  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", reject, { once: true });
  });

  let nextId = 1;

  function send(method, params = {}) {
    const id = nextId++;
    return new Promise((resolve, reject) => {
      const onMessage = (event) => {
        const message = JSON.parse(event.data);
        if (message.id !== id) {
          return;
        }
        socket.removeEventListener("message", onMessage);
        if (message.error) {
          reject(new Error(`${method}: ${JSON.stringify(message.error)}`));
        } else {
          resolve(message.result);
        }
      };
      socket.addEventListener("message", onMessage);
      socket.send(JSON.stringify({ id, method, params }));
    });
  }

  /** 在页面里执行表达式并取回返回值。 */
  async function evaluate(expression) {
    const result = await send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (result.exceptionDetails) {
      throw new Error(
        `页面脚本出错：${result.exceptionDetails.exception?.description ?? "未知"}`,
      );
    }
    return result.result.value;
  }

  /** 截图，返回 PNG 的 Buffer。 */
  async function screenshot() {
    const shot = await send("Page.captureScreenshot", { format: "png" });
    return Buffer.from(shot.data, "base64");
  }

  function close() {
    socket.close();
  }

  return { page, send, evaluate, screenshot, close };
}

/** @param {number} ms */
export function sleep(ms) {
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}
