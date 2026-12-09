import { Popover as RadixPopover } from "radix-ui";
import type { ReactNode } from "react";

interface Props {
  /** 触发器：必须是可聚焦元素（按钮），由调用方负责 aria-label。 */
  trigger: ReactNode;
  children: ReactNode;
  side?: "top" | "bottom" | "left" | "right";
  align?: "start" | "center" | "end";
}

/**
 * 弹出面板：装「常显会占满顶栏、但偶尔要看」的信息，比如设备身份、固件与 VID:PID。
 * 内容必须能纯靠键盘打开（触发器是按钮），Esc 由 Radix 处理。
 */
export function Popover({ trigger, children, side = "bottom", align = "end" }: Props) {
  return (
    <RadixPopover.Root>
      <RadixPopover.Trigger asChild>{trigger}</RadixPopover.Trigger>
      <RadixPopover.Portal>
        <RadixPopover.Content
          side={side}
          align={align}
          sideOffset={8}
          className="overlay z-[var(--z-drawer)] w-[286px] px-3 py-3 text-xs text-ink-2 outline-none"
        >
          {children}
          <RadixPopover.Arrow className="fill-[var(--panel-3)]" />
        </RadixPopover.Content>
      </RadixPopover.Portal>
    </RadixPopover.Root>
  );
}
