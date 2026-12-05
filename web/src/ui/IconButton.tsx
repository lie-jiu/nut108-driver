import type { ButtonHTMLAttributes, ReactNode } from "react";

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** 图标按钮没有可见文字，必须给出可访问名称。 */
  label: string;
  children: ReactNode;
  size?: "sm" | "md";
}

const SIZE = {
  sm: "h-8 w-8",
  md: "h-9 w-9",
} as const;

/** 纯图标按钮：命中区不小于 32×32，`aria-label` 必填。 */
export function IconButton({ label, children, size = "md", className = "", ...rest }: Props) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`inline-flex items-center justify-center rounded-sm text-ink-2 transition-colors duration-[var(--dur-fast)] hover:bg-surface-3 hover:text-ink disabled:cursor-not-allowed disabled:opacity-45 ${SIZE[size]} ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}
