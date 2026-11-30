/**
 * 原生文件选择/保存对话框。
 *
 * Tauri 宿主里走 `@tauri-apps/plugin-dialog`（Windows 原生对话框）；
 * 浏览器预览没有原生对话框，返回 `null`，调用方退回「输入路径」的旧路径，
 * 这样 mock 环境和 `ui-smoke` 不受影响。
 */
import { isTauri } from "../api/client";

export interface FileFilter {
  name: string;
  extensions: string[];
}

const PLAN_FILE: FileFilter[] = [
  { name: "NUT108 方案 / 官方键位配置", extensions: ["json"] },
  { name: "所有文件", extensions: ["*"] },
];

/** 选择要读取的单个文件；取消或非 Tauri 环境返回 `null`。 */
export async function pickOpenFile(filters: FileFilter[] = PLAN_FILE): Promise<string | null> {
  if (!isTauri) {
    return null;
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ multiple: false, directory: false, filters });
  return typeof picked === "string" ? picked : null;
}

/** 选择保存路径；取消或非 Tauri 环境返回 `null`。 */
export async function pickSaveFile(
  defaultPath: string,
  filters: FileFilter[] = PLAN_FILE,
): Promise<string | null> {
  if (!isTauri) {
    return null;
  }
  const { save } = await import("@tauri-apps/plugin-dialog");
  return await save({ defaultPath, filters });
}
