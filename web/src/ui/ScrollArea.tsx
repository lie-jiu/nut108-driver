import { ScrollArea as RadixScrollArea } from "radix-ui";
import type { ReactNode } from "react";

interface Props {
  children: ReactNode;
  className?: string;
  /** 滚动方向；横向用于模式条等窄屏场景。 */
  orientation?: "vertical" | "horizontal";
}

/** 滚动区：滚动条不占内容宽度，悬停才显形。 */
export function ScrollArea({ children, className = "", orientation = "vertical" }: Props) {
  const horizontal = orientation === "horizontal";
  return (
    <RadixScrollArea.Root
      className={`overflow-hidden ${className}`}
      type="hover"
      scrollHideDelay={600}
    >
      <RadixScrollArea.Viewport className="h-full w-full">{children}</RadixScrollArea.Viewport>
      <RadixScrollArea.Scrollbar
        orientation={orientation}
        className={`flex touch-none p-0.5 transition-opacity duration-[var(--dur-fast)] ${
          horizontal ? "h-2 flex-col" : "w-2 flex-row"
        }`}
      >
        <RadixScrollArea.Thumb className="relative flex-1 rounded-pill bg-stroke-strong" />
      </RadixScrollArea.Scrollbar>
    </RadixScrollArea.Root>
  );
}
