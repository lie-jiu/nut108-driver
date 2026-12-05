import type { ReactNode } from "react";

interface Props {
  label: string;
  /** 右侧的读数或状态，例如滑条当前值。 */
  value?: ReactNode;
  hint?: ReactNode;
  children: ReactNode;
  className?: string;
  testId?: string;
}

/** 配置坞里的一组控件：标题 + 读数 + 控件 + 可选说明。 */
export function Field({ label, value, hint, children, className = "", testId }: Props) {
  return (
    <div
      className={`flex min-w-0 flex-col gap-1.5 ${className}`}
      {...(testId ? { "data-testid": testId } : {})}
    >
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-xs text-ink-2">{label}</span>
        {value === undefined ? null : <span className="num text-xs text-ink">{value}</span>}
      </div>
      {children}
      {hint === undefined ? null : <span className="text-xs text-faint">{hint}</span>}
    </div>
  );
}
