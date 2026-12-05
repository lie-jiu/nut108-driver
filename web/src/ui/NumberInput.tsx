import type { InputHTMLAttributes } from "react";

interface Props extends Omit<InputHTMLAttributes<HTMLInputElement>, "onChange" | "value"> {
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
  /** 右侧单位，例如「分钟」。 */
  suffix?: string;
}

/** 数字输入：底色比面板更深 + 明显描边，一眼能看出是可输入控件。 */
export function NumberInput({
  value,
  onChange,
  min,
  max,
  suffix,
  className = "",
  ...rest
}: Props) {
  return (
    <span className={`inline-flex items-center gap-1.5 ${className}`}>
      <input
        type="number"
        value={Number.isFinite(value) ? value : ""}
        min={min}
        max={max}
        onChange={(event) => {
          const next = Number(event.target.value);
          if (Number.isFinite(next)) {
            onChange(next);
          }
        }}
        className="num h-8 w-20 rounded-sm border border-stroke-strong bg-surface-0 px-2 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent disabled:opacity-45"
        {...rest}
      />
      {suffix === undefined ? null : <span className="text-xs text-faint">{suffix}</span>}
    </span>
  );
}
