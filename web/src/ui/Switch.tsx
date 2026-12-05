import { Switch as RadixSwitch } from "radix-ui";

interface Props {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  /** 标签是否可见；不可见时只走 aria-label。 */
  showLabel?: boolean;
  disabled?: boolean;
  testId?: string;
  className?: string;
}

/** 开关：轨道比面板亮一档，开启态用 accent，关闭态也要看得出是控件。 */
export function Switch({
  checked,
  onChange,
  label,
  showLabel = true,
  disabled = false,
  testId,
  className = "",
}: Props) {
  return (
    <label className={`inline-flex items-center gap-2 ${className}`}>
      <RadixSwitch.Root
        checked={checked}
        onCheckedChange={onChange}
        disabled={disabled}
        aria-label={label}
        className="relative h-5 w-9 shrink-0 rounded-pill border border-stroke-strong bg-surface-2 transition-colors duration-[var(--dur-fast)] data-[state=checked]:border-transparent data-[state=checked]:bg-accent disabled:cursor-not-allowed disabled:opacity-45"
        {...(testId ? { "data-testid": testId } : {})}
      >
        <RadixSwitch.Thumb className="block h-3.5 w-3.5 translate-x-0.5 rounded-pill bg-ink transition-transform duration-[var(--dur-fast)] data-[state=checked]:translate-x-4 data-[state=checked]:bg-accent-ink" />
      </RadixSwitch.Root>
      {showLabel ? <span className="text-sm text-ink-2">{label}</span> : null}
    </label>
  );
}
