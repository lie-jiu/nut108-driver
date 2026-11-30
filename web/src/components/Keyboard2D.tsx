import type { KeycapTone } from "../lib/keycapTheme";
import type { KeyboardKey, KeyboardLayout } from "../store/app";

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  /** 键帽背景色（CSS 颜色）。传了 `toneOf` 时被真机配色覆盖。 */
  colorOf: (key: KeyboardKey) => string;
  /** 键帽文字；不传则不画。 */
  labelOf?: (key: KeyboardKey) => string;
  /** 真机键帽配色（底色 + 字色）；改键页传，灯效页按 RGB 预览不传。 */
  toneOf?: (key: KeyboardKey, label: string) => KeycapTone;
}

const UNIT = 34;

/**
 * 2D 精确编辑视图。WebGL 不可用、上下文丢失或用户主动切换时用它，
 * 功能与 3D 完全一致；配色口径也与 3D 对齐（有物理配色时用物理配色）。
 */
export function Keyboard2D({
  layout,
  selected,
  onSelect,
  colorOf,
  labelOf,
  toneOf,
}: Props) {
  return (
    <div
      className="kb2d"
      style={{ width: layout.width * UNIT, height: layout.height * UNIT }}
    >
      {layout.keys.map((key) => {
        const label = labelOf?.(key);
        const tone = toneOf?.(key, label ?? "");
        return (
          <button
            type="button"
            key={key.keyIndex}
            aria-pressed={key.keyIndex === selected}
            aria-label={`键 ${key.keyIndex}，矩阵槽位 ${key.matrixCell}${label ? `，${label}` : ""}`}
            className={[
              "kb2d-key",
              key.keyIndex === selected ? "is-selected" : "",
              tone?.metal ? "is-metal" : "",
            ]
              .filter(Boolean)
              .join(" ")}
            title={`键 ${key.keyIndex} · 矩阵 ${key.matrixCell}${label ? ` · ${label}` : ""}`}
            onClick={() => {
              onSelect(key.keyIndex);
            }}
            style={{
              left: key.x * UNIT,
              top: key.y * UNIT,
              width: key.w * UNIT - 3,
              height: key.h * UNIT - 3,
              background: tone?.base ?? colorOf(key),
              ...(tone ? { color: tone.legend } : {}),
            }}
          >
            {label ? <span className="kb2d-label">{label}</span> : null}
          </button>
        );
      })}
    </div>
  );
}
