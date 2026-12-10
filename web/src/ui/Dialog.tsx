import { Dialog as RadixDialog, VisuallyHidden } from "radix-ui";
import type { ReactNode } from "react";

import { CloseIcon } from "./icons";
import { IconButton } from "./IconButton";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  /** 没有可见描述时给一句，避免 aria-describedby 悬空。 */
  description?: string;
  children?: ReactNode;
  footer?: ReactNode;
  testId?: string;
  size?: "md" | "lg";
}

const SIZE = {
  md: "w-[min(520px,92vw)]",
  lg: "w-[min(720px,94vw)]",
} as const;

/** 模态框：焦点陷阱、Esc 关闭、遮罩点击关闭都由 Radix 负责。 */
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  children,
  footer,
  testId,
  size = "md",
}: Props) {
  return (
    <RadixDialog.Root open={open} onOpenChange={onOpenChange}>
      <RadixDialog.Portal>
        <RadixDialog.Overlay className="fixed inset-0 z-[var(--z-dialog)] bg-black/60" />
        <RadixDialog.Content
          className={`overlay fixed top-1/2 left-1/2 z-[var(--z-dialog)] max-h-[88vh] -translate-x-1/2 -translate-y-1/2 overflow-y-auto p-5 ${SIZE[size]}`}
          // 标记模态框：全局快捷键（`Ctrl/⌘+1…8`）靠它判断「确认框开着，别换页」。
          // 不用 `role="dialog"`——Radix 的 Popover 也用那个 role，会把普通弹层当成模态。
          data-modal=""
          {...(testId ? { "data-testid": testId } : {})}
        >
          <div className="mb-3 flex items-start justify-between gap-3">
            <RadixDialog.Title className="text-lg text-ink">{title}</RadixDialog.Title>
            <RadixDialog.Close asChild>
              <IconButton label="关闭" size="sm">
                <CloseIcon size={16} />
              </IconButton>
            </RadixDialog.Close>
          </div>
          {description ? (
            <RadixDialog.Description className="mb-3 text-sm whitespace-pre-wrap text-ink-2">
              {description}
            </RadixDialog.Description>
          ) : (
            <VisuallyHidden.Root>
              <RadixDialog.Description>{title}</RadixDialog.Description>
            </VisuallyHidden.Root>
          )}
          {children}
          {footer === undefined ? null : <div className="mt-5 flex justify-end gap-2">{footer}</div>}
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  );
}
