import type { ReactNode } from "react";

interface Props {
  children: ReactNode;
  className?: string;
  testId?: string;
}

/** 卡片：层级靠底色差 + 阴影，不靠描边堆叠。 */
export function Card({ children, className = "", testId }: Props) {
  return (
    <div
      className={`card p-4 ${className}`}
      {...(testId ? { "data-testid": testId } : {})}
    >
      {children}
    </div>
  );
}
