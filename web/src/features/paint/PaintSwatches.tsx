import type { HsColor } from "../../api/types";
import { hsToCss } from "../../lib/layout";

export const PAINT_PRESETS: HsColor[] = [
  { h: 0, s: 235 },
  { h: 20, s: 235 },
  { h: 36, s: 235 },
  { h: 56, s: 235 },
  { h: 90, s: 230 },
  { h: 128, s: 225 },
  { h: 168, s: 225 },
  { h: 196, s: 230 },
  { h: 222, s: 230 },
  { h: 246, s: 220 },
];

interface Props {
  active: HsColor;
  disabled?: boolean;
  onPick: (color: HsColor) => void;
}

/** 快捷颜色：10 个预设色点，选中态用外环标记，不靠颜色单独区分。 */
export function PaintSwatches({ active, disabled = false, onPick }: Props) {
  return (
    <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="快捷颜色">
      {PAINT_PRESETS.map((color) => {
        const isActive = color.h === active.h && color.s === active.s;
        return (
          <button
            key={`${color.h}-${color.s}`}
            type="button"
            aria-label={`选择颜色 H${color.h} S${color.s}`}
            aria-pressed={isActive}
            disabled={disabled}
            className={`h-6 w-6 rounded-xs border transition-transform duration-[var(--dur-fast)] hover:scale-110 disabled:cursor-not-allowed disabled:opacity-45 ${
              isActive ? "border-ink shadow-[0_0_0_2px_var(--selection)]" : "border-stroke-strong"
            }`}
            style={{ background: hsToCss(color) }}
            onClick={() => {
              onPick(color);
            }}
          />
        );
      })}
    </div>
  );
}
