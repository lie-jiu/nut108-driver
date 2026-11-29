import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { mockInvoke, mockListen } from "./mock";
import type { ApiError } from "./types";

/** 是否运行在 Tauri 宿主里；浏览器预览走 mock。 */
export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** 调一个后端命令。 */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) {
    return invoke<T>(command, args);
  }
  return mockInvoke<T>(command, args);
}

/** 订阅后端事件，返回取消订阅函数。 */
export async function subscribe<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  if (isTauri) {
    return listen<T>(event, (message) => {
      handler(message.payload);
    });
  }
  return Promise.resolve(mockListen(event, (payload) => handler(payload as T)));
}

/** 把任意异常规整成后端错误形状。 */
export function asApiError(error: unknown): ApiError {
  if (typeof error === "object" && error !== null && "message" in error) {
    const shaped = error as { code?: unknown; message?: unknown };
    return {
      code: typeof shaped.code === "string" ? shaped.code : "unknown",
      message:
        typeof shaped.message === "string" ? shaped.message : JSON.stringify(error),
    };
  }
  return { code: "unknown", message: String(error) };
}
