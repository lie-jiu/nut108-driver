import type { ReactNode } from "react";

import { InfoIcon } from "./icons";
import { Tooltip } from "./Tooltip";

interface Props {
  label: string;
  /** 右侧的读数或状态，例如滑条当前值。 */
  value?: ReactNode;
  /** 常显的一行说明：只放「不写会误操作」的约束，其余走 `help`。 */
  hint?: ReactNode;
  /** 长说明：收进标签旁的 ⓘ，hover / 聚焦才出现，不再每屏常显两行灰字。 */
  help?: ReactNode;
  children: ReactNode;
  className?: string;
  testId?: string;
  /** 紧凑版：控件间距 6px → 3px，给「多组滑条挤在一列」的上下文用。 */
  dense?: boolean;
}

/** 配置坞里的一组控件：标题 + 读数 + 控件 + 可选说明。 */
export function Field({
  label,
  value,
  hint,
  help,
  children,
  className = "",
  testId,
  dense = false,
}: Props) {
  return (
    <div
      className={`flex min-w-0 flex-col ${dense ? "gap-[3px]" : "gap-1.5"} ${className}`}
      {...(testId ? { "data-testid": testId } : {})}
    >
      <div className="flex items-baseline justify-between gap-2">
        <span className="flex min-w-0 items-center gap-1 text-xs text-ink-2">
          <span className="truncate">{label}</span>
          {help === undefined ? null : (
            <Tooltip label={help} side="top">
              <button
                type="button"
                aria-label={`${label} 说明`}
                className="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-pill text-faint transition-colors duration-[var(--dur-fast)] hover:text-ink"
              >
                <InfoIcon size={13} />
              </button>
            </Tooltip>
          )}
        </span>
        {value === undefined ? null : <span className="num text-xs text-ink">{value}</span>}
      </div>
      {children}
      {hint === undefined ? null : <span className="text-xs text-faint">{hint}</span>}
    </div>
  );
}
