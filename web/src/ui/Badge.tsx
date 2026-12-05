import type { ReactNode } from "react";

export type BadgeTone = "neutral" | "accent" | "success" | "warning" | "danger" | "live";

const TONE: Record<BadgeTone, string> = {
  neutral: "bg-surface-2 text-ink-2 border-stroke",
  accent: "bg-accent-soft text-accent border-transparent",
  success: "bg-surface-2 text-success border-stroke",
  warning: "bg-surface-2 text-warning border-stroke",
  danger: "bg-surface-2 text-danger border-stroke",
  live: "bg-surface-2 text-live border-stroke",
};

interface Props {
  tone?: BadgeTone;
  children: ReactNode;
  className?: string;
  testId?: string;
}

/**
 * 状态徽章：设备状态色不随主题变化（已连接 = 绿的直觉不能失效）。
 * 内容过长时内部截断；需要整体隐藏时由调用方用容器包一层 `hidden md:flex`，
 * 不要在 className 里叠 display 工具类（顺序由样式表决定，不看类名顺序）。
 */
export function Badge({ tone = "neutral", children, className = "", testId }: Props) {
  return (
    <span
      className={`inline-flex max-w-full items-center gap-1 overflow-hidden rounded-pill border px-2 py-0.5 text-xs ${TONE[tone]} ${className}`}
      {...(testId ? { "data-testid": testId } : {})}
    >
      <span className="truncate">{children}</span>
    </span>
  );
}
