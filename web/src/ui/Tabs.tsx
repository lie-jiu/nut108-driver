import { Tabs as RadixTabs } from "radix-ui";
import type { ReactNode } from "react";

interface RootProps {
  value: string;
  onValueChange: (value: string) => void;
  children: ReactNode;
  className?: string;
}

/** 标签页根节点：ModeRail 用它承载 7 个一级上下文。 */
export function TabsRoot({ value, onValueChange, children, className = "" }: RootProps) {
  return (
    <RadixTabs.Root
      value={value}
      onValueChange={onValueChange}
      className={className}
      activationMode="automatic"
    >
      {children}
    </RadixTabs.Root>
  );
}

export function TabsList({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <RadixTabs.List className={`flex items-center gap-1 ${className}`}>{children}</RadixTabs.List>
  );
}

interface TriggerProps {
  value: string;
  children: ReactNode;
  testId?: string;
  className?: string;
  /** 原生提示：一级导航用它写快捷键，不必再套一层 Radix Tooltip。 */
  title?: string;
}

/** 标签项：命中区 ≥ 44×36，选中态用 accent 底 + 底部指示条，不靠颜色单独区分。 */
export function TabsTrigger({ value, children, testId, className = "", title }: TriggerProps) {
  return (
    <RadixTabs.Trigger
      value={value}
      className={`inline-flex h-9 min-w-[44px] items-center gap-1.5 rounded-sm px-3 text-sm text-ink-2 transition-colors duration-[var(--dur-fast)] hover:bg-surface-2 hover:text-ink data-[state=active]:bg-accent-soft data-[state=active]:text-accent ${className}`}
      {...(testId ? { "data-testid": testId } : {})}
      {...(title === undefined ? {} : { title })}
    >
      {children}
    </RadixTabs.Trigger>
  );
}

export function TabsContent({
  value,
  children,
  className = "",
}: {
  value: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <RadixTabs.Content value={value} className={className}>
      {children}
    </RadixTabs.Content>
  );
}
