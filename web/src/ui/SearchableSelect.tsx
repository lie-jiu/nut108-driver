import { Popover } from "radix-ui";
import { useMemo, useState } from "react";

import { CheckIcon, ChevronDownIcon } from "./icons";
import { ScrollArea } from "./ScrollArea";
import { SearchInput } from "./SearchInput";
import type { SelectOption } from "./Select";

interface Props {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  disabled?: boolean;
  testId?: string;
  className?: string;
  placeholder?: string;
}

/**
 * 可搜索下拉：选项上百条时用（键码目录 111 项）。
 * Radix Select 没有内置搜索，这里用 Popover + 过滤列表实现，键盘与读屏行为保持可用。
 */
export function SearchableSelect({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
  testId,
  className = "",
  placeholder = "搜索…",
}: Props) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");

  const current = options.find((option) => option.value === value);
  const filtered = useMemo(() => {
    const needle = query.trim().toUpperCase();
    if (!needle) {
      return options;
    }
    return options.filter(
      (option) =>
        option.label.toUpperCase().includes(needle) || option.value.toUpperCase().includes(needle),
    );
  }, [options, query]);

  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) {
          setQuery("");
        }
      }}
    >
      <Popover.Trigger asChild>
        <button
          type="button"
          aria-label={ariaLabel}
          aria-haspopup="listbox"
          aria-expanded={open}
          disabled={disabled}
          className={`inline-flex h-9 w-full items-center justify-between gap-2 rounded-sm border border-stroke-strong bg-surface-0 px-3 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent disabled:cursor-not-allowed disabled:opacity-45 ${className}`}
          {...(testId ? { "data-testid": testId } : {})}
        >
          <span className="truncate">{current?.label ?? value}</span>
          <ChevronDownIcon size={14} className="shrink-0 text-faint" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={4}
          className="overlay z-[var(--z-dialog)] flex w-[var(--radix-popover-trigger-width)] min-w-[220px] flex-col gap-2 p-2"
        >
          <SearchInput value={query} onChange={setQuery} ariaLabel={placeholder} placeholder={placeholder} />
          <ScrollArea className="max-h-[min(50vh,320px)]">
            <div role="listbox" aria-label={ariaLabel} className="flex flex-col">
              {filtered.map((option) => (
                <button
                  key={option.value}
                  type="button"
                  role="option"
                  aria-selected={option.value === value}
                  disabled={option.disabled ?? false}
                  className={`flex items-center gap-2 rounded-xs px-2 py-1.5 text-left text-sm transition-colors duration-[var(--dur-fast)] disabled:cursor-not-allowed disabled:opacity-45 ${
                    option.value === value
                      ? "bg-accent-soft text-accent"
                      : "text-ink hover:bg-surface-2"
                  }`}
                  onClick={() => {
                    onChange(option.value);
                    setOpen(false);
                    setQuery("");
                  }}
                >
                  <span className="w-4 shrink-0">
                    {option.value === value ? <CheckIcon size={14} /> : null}
                  </span>
                  <span className="truncate">{option.label}</span>
                </button>
              ))}
              {filtered.length === 0 ? (
                <span className="px-2 py-1.5 text-xs text-faint">没有匹配项</span>
              ) : null}
            </div>
          </ScrollArea>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
