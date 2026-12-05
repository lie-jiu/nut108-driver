import { Collapsible as RadixCollapsible } from "radix-ui";
import { useState, type ReactNode } from "react";

import { ChevronDownIcon, ChevronRightIcon } from "./icons";

interface Props {
  title: ReactNode;
  children: ReactNode;
  defaultOpen?: boolean;
  testId?: string;
  className?: string;
}

/** 折叠块：配置坞内容超出时用它分组，不再靠栏内滚动硬压。 */
export function Collapsible({
  title,
  children,
  defaultOpen = false,
  testId,
  className = "",
}: Props) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <RadixCollapsible.Root open={open} onOpenChange={setOpen} className={className}>
      <RadixCollapsible.Trigger
        className="flex w-full items-center gap-1.5 rounded-sm px-1 py-1 text-left text-xs text-ink-2 transition-colors duration-[var(--dur-fast)] hover:text-ink"
        {...(testId ? { "data-testid": testId } : {})}
      >
        {open ? <ChevronDownIcon size={14} /> : <ChevronRightIcon size={14} />}
        {title}
      </RadixCollapsible.Trigger>
      <RadixCollapsible.Content className="pt-2">{children}</RadixCollapsible.Content>
    </RadixCollapsible.Root>
  );
}
