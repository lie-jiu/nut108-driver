import { RHYTHM_BAND_COUNT } from "../../api/types";

interface Props {
  levels: number[];
  compact?: boolean;
}

/** 21 段电平条：0–255 映射到高度；暂停/停止时全 0。底下一条淡轨道，静音时也不像虚线。 */
export function Spectrum({ levels, compact = false }: Props) {
  return (
    <div
      className={`spectrum flex w-full items-end gap-[2px] ${compact ? "is-compact h-16" : "h-24"}`}
      aria-label={`${RHYTHM_BAND_COUNT} 段电平`}
    >
      {Array.from({ length: RHYTHM_BAND_COUNT }, (_, index) => {
        const value = levels[index] ?? 0;
        const height = Math.max(3, Math.round((value / 255) * 100));
        return (
          <span
            className="spectrum-slot relative flex h-full flex-1 flex-col justify-end rounded-xs bg-surface-2"
            key={index}
          >
            <span
              className="spectrum-bar w-full rounded-xs bg-accent transition-[height] duration-75"
              style={{ height: `${height}%` }}
            />
            {compact ? null : (
              <span className="spectrum-index absolute -bottom-4 left-1/2 -translate-x-1/2 text-[9px] text-faint">
                {index + 1}
              </span>
            )}
          </span>
        );
      })}
    </div>
  );
}
