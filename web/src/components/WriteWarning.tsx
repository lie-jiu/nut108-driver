import { WEBHID_WARNING } from "../api/types";

/**
 * 写设备前的官方页面占用提示。
 *
 * 这段文字每个写操作确认框都要有，但整段铺开会把确认框撑得很长、读多了会疲劳。
 * 默认收成一行，需要时再展开；`textContent` 仍然包含全文，冒烟与读屏都能拿到。
 */
export function WriteWarning() {
  return (
    <details className="write-warning mt-3 rounded-sm border border-stroke bg-surface-2 px-3 py-2">
      <summary className="cursor-pointer text-xs text-ink-2">写入前请关闭官方网页驱动</summary>
      <p className="mt-2 text-xs leading-relaxed text-faint">{WEBHID_WARNING}</p>
    </details>
  );
}
