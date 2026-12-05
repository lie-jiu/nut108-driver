import { Select as RadixSelect } from "radix-ui";

import { CheckIcon, ChevronDownIcon } from "./icons";

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

interface Props {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  disabled?: boolean;
  testId?: string;
  className?: string;
}

/**
 * 下拉选择。Radix 的 Select 不接受空字符串 value，
 * 需要「未选择」时由调用方给一个哨兵值（例如 `__none__`）。
 */
export function Select({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
  testId,
  className = "",
}: Props) {
  return (
    <RadixSelect.Root value={value} onValueChange={onChange} disabled={disabled}>
      <RadixSelect.Trigger
        aria-label={ariaLabel}
        className={`inline-flex h-9 w-full items-center justify-between gap-2 rounded-sm border border-stroke-strong bg-surface-0 px-3 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent disabled:cursor-not-allowed disabled:opacity-45 ${className}`}
        {...(testId ? { "data-testid": testId } : {})}
      >
        <RadixSelect.Value />
        <RadixSelect.Icon className="text-faint">
          <ChevronDownIcon size={14} />
        </RadixSelect.Icon>
      </RadixSelect.Trigger>
      <RadixSelect.Portal>
        <RadixSelect.Content
          position="popper"
          sideOffset={4}
          className="overlay z-[var(--z-dialog)] max-h-[min(60vh,420px)] min-w-[var(--radix-select-trigger-width)] overflow-hidden"
        >
          <RadixSelect.Viewport className="max-h-[min(60vh,420px)] overflow-y-auto p-1">
            {options.map((option) => (
              <RadixSelect.Item
                key={option.value}
                value={option.value}
                disabled={option.disabled ?? false}
                className="relative flex cursor-pointer items-center gap-2 rounded-xs px-2 py-1.5 text-sm text-ink outline-none select-none data-[disabled]:cursor-not-allowed data-[highlighted]:bg-surface-2 data-[state=checked]:text-accent"
              >
                <RadixSelect.ItemIndicator className="text-accent">
                  <CheckIcon size={14} />
                </RadixSelect.ItemIndicator>
                <RadixSelect.ItemText>{option.label}</RadixSelect.ItemText>
              </RadixSelect.Item>
            ))}
          </RadixSelect.Viewport>
        </RadixSelect.Content>
      </RadixSelect.Portal>
    </RadixSelect.Root>
  );
}
