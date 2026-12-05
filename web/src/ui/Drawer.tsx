import { Dialog as RadixDialog, VisuallyHidden } from "radix-ui";
import type { ReactNode } from "react";

import { CloseIcon } from "./icons";
import { IconButton } from "./IconButton";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  children: ReactNode;
  testId?: string;
  side?: "right" | "left";
  widthClass?: string;
}

/**
 * 侧滑抽屉：设置等低频内容用。它是模态（遮罩 + 焦点陷阱），
 * 不用 backdrop-filter，blur 只留给可关闭浮层。
 */
export function Drawer({
  open,
  onOpenChange,
  title,
  description,
  children,
  testId,
  side = "right",
  widthClass = "w-[min(640px,94vw)]",
}: Props) {
  return (
    <RadixDialog.Root open={open} onOpenChange={onOpenChange}>
      <RadixDialog.Portal>
        <RadixDialog.Overlay className="fixed inset-0 z-[var(--z-drawer)] bg-black/60" />
        <RadixDialog.Content
          className={`fixed top-0 z-[var(--z-drawer)] flex h-full flex-col border-stroke-strong bg-surface-1 shadow-3 ${
            side === "right" ? "right-0 border-l" : "left-0 border-r"
          } ${widthClass}`}
          {...(testId ? { "data-testid": testId } : {})}
        >
          <div className="flex shrink-0 items-start justify-between gap-3 border-b border-stroke px-5 py-3">
            <div className="min-w-0">
              <RadixDialog.Title className="text-lg text-ink">{title}</RadixDialog.Title>
              {description ? (
                <RadixDialog.Description className="text-xs text-faint">
                  {description}
                </RadixDialog.Description>
              ) : (
                <VisuallyHidden.Root>
                  <RadixDialog.Description>{title}</RadixDialog.Description>
                </VisuallyHidden.Root>
              )}
            </div>
            <RadixDialog.Close asChild>
              <IconButton label="关闭" size="sm">
                <CloseIcon size={16} />
              </IconButton>
            </RadixDialog.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  );
}
