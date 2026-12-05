import type { ButtonHTMLAttributes, ReactNode } from "react";

export type ButtonVariant = "primary" | "ghost" | "subtle" | "danger";
export type ButtonSize = "sm" | "md" | "lg";

const VARIANT: Record<ButtonVariant, string> = {
  /* 主 CTA：每屏只允许一个，用实心 accent 承担「这一屏最重要的动作」 */
  primary:
    "bg-accent text-accent-ink border border-transparent shadow-1 hover:brightness-110 active:brightness-95",
  ghost: "bg-surface-2 text-ink border border-stroke-strong hover:bg-surface-3",
  subtle: "bg-transparent text-ink-2 border border-transparent hover:bg-surface-2 hover:text-ink",
  danger: "bg-danger text-black border border-transparent hover:brightness-110",
};

const SIZE: Record<ButtonSize, string> = {
  sm: "h-8 px-3 text-xs",
  md: "h-9 px-4 text-sm",
  /* 主 CTA 命中区 ≥ 40px */
  lg: "h-10 px-5 text-base",
};

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  children: ReactNode;
}

/** 按钮：强调色只给 primary，危险操作走 danger，其余一律描边或无底。 */
export function Button({
  variant = "ghost",
  size = "md",
  className = "",
  children,
  type = "button",
  ...rest
}: Props) {
  return (
    <button
      type={type}
      className={`inline-flex items-center justify-center gap-2 rounded-sm font-medium whitespace-nowrap transition-[background-color,border-color,filter] duration-[var(--dur-fast)] disabled:cursor-not-allowed disabled:opacity-45 ${VARIANT[variant]} ${SIZE[size]} ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}
