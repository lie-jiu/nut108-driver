import { useEffect } from "react";

import { useApp } from "../store/app";
import { CloseIcon } from "./icons";

const TONE = {
  info: "border-stroke-strong text-ink",
  success: "border-success text-ink",
  error: "border-danger text-ink",
} as const;

/**
 * 全局提示：4.5 秒自动消失。
 *
 * 停靠在右下角但位于配置坞之上（`bottom` 由 `--toast-offset` 控制，
 * AppShell 在 Dock 高度变化时更新这个变量），不再压住页脚与主 CTA。
 */
export function ToastHost() {
  const toast = useApp((state) => state.toast);
  const clearToast = useApp((state) => state.clearToast);

  useEffect(() => {
    if (!toast) {
      return;
    }
    const timer = window.setTimeout(clearToast, 4500);
    return () => {
      window.clearTimeout(timer);
    };
  }, [toast, clearToast]);

  if (!toast) {
    return null;
  }
  return (
    <div
      className={`toast overlay fixed right-[var(--shell-inset)] z-[var(--z-toast)] flex max-w-[420px] items-start gap-3 border-l-2 px-3 py-2 text-sm ${TONE[toast.kind]}`}
      style={{ bottom: "var(--toast-offset, 24px)" }}
      role="status"
    >
      <span className="min-w-0 flex-1">{toast.text}</span>
      <button
        type="button"
        aria-label="关闭提示"
        className="shrink-0 rounded-xs text-faint transition-colors duration-[var(--dur-fast)] hover:text-ink"
        onClick={clearToast}
      >
        <CloseIcon size={14} />
      </button>
    </div>
  );
}
