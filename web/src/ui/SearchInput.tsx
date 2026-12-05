import { SearchIcon } from "./icons";

interface Props {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  ariaLabel: string;
  testId?: string;
  className?: string;
}

/** 搜索框：标签走 aria-label，占位符只做提示，不当标签用。 */
export function SearchInput({
  value,
  onChange,
  placeholder,
  ariaLabel,
  testId,
  className = "",
}: Props) {
  return (
    <div className={`relative flex items-center ${className}`}>
      <SearchIcon size={14} className="pointer-events-none absolute left-2.5 text-faint" />
      <input
        type="search"
        value={value}
        aria-label={ariaLabel}
        placeholder={placeholder}
        onChange={(event) => {
          onChange(event.target.value);
        }}
        className="h-8 w-full rounded-sm border border-stroke-strong bg-surface-0 pr-2 pl-8 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent"
        {...(testId ? { "data-testid": testId } : {})}
      />
    </div>
  );
}
