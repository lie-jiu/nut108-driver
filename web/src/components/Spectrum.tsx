import { RHYTHM_BAND_COUNT } from "../api/types";

interface Props {
  levels: number[];
  compact?: boolean;
}

/** 21 段电平条：0–255 映射到高度；暂停/停止时全 0。 */
export function Spectrum({ levels, compact = false }: Props) {
  return (
    <div
      className={compact ? "spectrum is-compact" : "spectrum"}
      aria-label={`${RHYTHM_BAND_COUNT} 段电平`}
    >
      {Array.from({ length: RHYTHM_BAND_COUNT }, (_, index) => {
        const value = levels[index] ?? 0;
        const height = Math.max(3, Math.round((value / 255) * 100));
        return (
          <span className="spectrum-slot" key={index}>
            <span className="spectrum-bar" style={{ height: `${height}%` }} />
            {compact ? null : <span className="spectrum-index">{index + 1}</span>}
          </span>
        );
      })}
    </div>
  );
}
