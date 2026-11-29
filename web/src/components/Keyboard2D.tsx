import type { KeyboardKey, KeyboardLayout } from "../store/app";

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  /** 键帽背景色（CSS 颜色）。 */
  colorOf: (key: KeyboardKey) => string;
  /** 键帽文字；不传则不画。 */
  labelOf?: (key: KeyboardKey) => string;
}

const UNIT = 34;

/**
 * 2D 精确编辑视图。WebGL 不可用、上下文丢失或用户主动切换时用它，
 * 功能与 3D 完全一致。
 */
export function Keyboard2D({ layout, selected, onSelect, colorOf, labelOf }: Props) {
  return (
    <div
      className="kb2d"
      style={{ width: layout.width * UNIT, height: layout.height * UNIT }}
    >
      {layout.keys.map((key) => {
        const label = labelOf?.(key);
        return (
          <button
            type="button"
            key={key.keyIndex}
            aria-pressed={key.keyIndex === selected}
            aria-label={`键 ${key.keyIndex}，矩阵槽位 ${key.matrixCell}${label ? `，${label}` : ""}`}
            className={key.keyIndex === selected ? "kb2d-key is-selected" : "kb2d-key"}
            title={`键 ${key.keyIndex} · 矩阵 ${key.matrixCell}${label ? ` · ${label}` : ""}`}
            onClick={() => {
              onSelect(key.keyIndex);
            }}
            style={{
              left: key.x * UNIT,
              top: key.y * UNIT,
              width: key.w * UNIT - 3,
              height: key.h * UNIT - 3,
              background: colorOf(key),
            }}
          >
            {label ? <span className="kb2d-label">{label}</span> : null}
          </button>
        );
      })}
    </div>
  );
}
