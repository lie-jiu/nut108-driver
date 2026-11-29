import { useEffect } from "react";

import { useApp } from "../store/app";

/** 右下角提示，4.5 秒自动消失。 */
export function Toast() {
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
    <div className={`toast toast-${toast.kind}`} role="status">
      <span>{toast.text}</span>
      <button type="button" aria-label="关闭提示" onClick={clearToast}>
        ×
      </button>
    </div>
  );
}
