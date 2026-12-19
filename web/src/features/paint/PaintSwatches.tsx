import type { HsColor } from "../../api/types";
import { hsToCss } from "../../lib/layout";
import { writePaintDrag } from "../../lib/paintDrag";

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
  /** 当前画笔是删除色（橡皮擦）。 */
  eraseActive: boolean;
  disabled?: boolean;
  /** 底栏色块可拖到键帽上色；浮层里只响应点击，不开启这个开关。 */
  draggable?: boolean;
  /** 是否显示「当前选中」外环；底栏只拖不点，传 false 避免误以为点击可选中。 */
  showActive?: boolean;
  /** 底栏单行排列，不换行。 */
  nowrap?: boolean;
  /** 底栏用更小的色块，避免挤压模式选择器。 */
  compact?: boolean;
  onPick: (color: HsColor) => void;
  onErase: () => void;
}

/** 快捷颜色：10 个预设色点 + 1 个删除色；浮层点击应用，底栏只拖不选中。 */
export function PaintSwatches({
  active,
  eraseActive,
  disabled = false,
  draggable = false,
  showActive = true,
  nowrap = false,
  compact = false,
  onPick,
  onErase,
}: Props) {
  const sizeClass = compact ? "h-5 w-5" : "h-6 w-6";
  return (
    <div
      className={`flex items-center select-none ${compact ? "gap-1" : "gap-1.5"} ${
        nowrap ? "flex-nowrap" : "flex-wrap"
      }`}
      role="group"
      aria-label="快捷颜色"
    >
      {PAINT_PRESETS.map((color) => {
        const isActive = showActive && color.h === active.h && color.s === active.s;
        return (
          <button
            key={`${color.h}-${color.s}`}
            type="button"
            aria-label={`选择颜色 H${color.h} S${color.s}`}
            aria-pressed={isActive}
            disabled={disabled}
            draggable={draggable && !disabled}
            className={`${sizeClass} shrink-0 rounded-xs border transition-colors duration-[var(--dur-fast)] select-none active:cursor-grabbing disabled:cursor-not-allowed disabled:opacity-45 ${
              draggable ? "cursor-grab" : ""
            } ${isActive ? "border-ink shadow-[0_0_0_2px_var(--selection)]" : "border-stroke-strong"}`}
            style={{ background: hsToCss(color) }}
            onDragStart={(event) => {
              if (!draggable) {
                event.preventDefault();
                return;
              }
              writePaintDrag(event.dataTransfer, color);
            }}
            onClick={() => {
              onPick(color);
            }}
          />
        );
      })}
      <button
        type="button"
        aria-label={draggable ? "删除色：拖到键帽上清除该键上色" : "删除色：点键帽逐个清除上色"}
        aria-pressed={showActive && eraseActive}
        disabled={disabled}
        draggable={draggable && !disabled}
        className={`${sizeClass} shrink-0 rounded-xs border transition-colors duration-[var(--dur-fast)] select-none active:cursor-grabbing disabled:cursor-not-allowed disabled:opacity-45 ${
          draggable ? "cursor-grab" : ""
        } ${
          showActive && eraseActive
            ? "border-ink shadow-[0_0_0_2px_var(--selection)]"
            : "border-stroke-strong"
        }`}
        style={{
          background:
            "linear-gradient(135deg, transparent 44%, var(--error) 44%, var(--error) 56%, transparent 56%), var(--surface-0)",
        }}
        onDragStart={(event) => {
          if (!draggable) {
            event.preventDefault();
            return;
          }
          writePaintDrag(event.dataTransfer, null);
        }}
        onClick={onErase}
      />
    </div>
  );
}
