import { Tooltip as RadixTooltip } from "radix-ui";
import type { ReactNode } from "react";

/** 应用根节点包一层，Tooltip 才能有统一的延迟与跳过动画行为。 */
export function TooltipProvider({ children }: { children: ReactNode }) {
  return (
    <RadixTooltip.Provider delayDuration={280} skipDelayDuration={120}>
      {children}
    </RadixTooltip.Provider>
  );
}

interface Props {
  label: ReactNode;
  children: ReactNode;
  side?: "top" | "bottom" | "left" | "right";
}

/** 提示：只做补充说明，任何操作都不能只靠 hover 才能完成。 */
export function Tooltip({ label, children, side = "top" }: Props) {
  return (
    <RadixTooltip.Root>
      <RadixTooltip.Trigger asChild>{children}</RadixTooltip.Trigger>
      <RadixTooltip.Portal>
        <RadixTooltip.Content
          side={side}
          sideOffset={6}
          className="overlay z-[var(--z-toast)] px-2 py-1 text-xs text-ink"
        >
          {label}
          <RadixTooltip.Arrow className="fill-[var(--panel-3)]" />
        </RadixTooltip.Content>
      </RadixTooltip.Portal>
    </RadixTooltip.Root>
  );
}
