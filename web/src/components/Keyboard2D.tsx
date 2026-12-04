import type { KeycapTone } from "../lib/keycapTheme";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import { liveLedIndex, useLiveKeyColors } from "../store/liveFrame";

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
  /** 实时预览期间键帽底色改吃实时帧色，不用物理配色。 */
  live?: boolean;
}

const UNIT = 34;

/**
 * 2D 精确编辑视图。WebGL 不可用、上下文丢失或用户主动切换时用它，
 * 功能与 3D 完全一致；配色口径也与 3D 对齐（有物理配色时用物理配色）。
 */
export function Keyboard2D(props: Props) {
  // 只有实时预览才挂载取帧组件：非预览状态下不跑 10 Hz 轮询。
  return props.live ? <LiveKeyboard2D {...props} /> : <KeyGrid {...props} />;
}

/**
 * 2D 实时预览。自己按 10 fps 取帧色，不把 10 Hz 状态抬到 App：
 * 全黑帧当作「这一格没有灯」，回退到记录色/草稿，与旧版 liveColorOf 同义。
 */
function LiveKeyboard2D(props: Props) {
  const liveColors = useLiveKeyColors();
  const colorOf = (key: KeyboardKey): string => {
    // Esc 的孤儿灯不在 130 颗逻辑灯里，固件把它镜像到逻辑灯 0（`~` 键），
    // 读 0 号灯就是真机上 Esc 的颜色 —— 与 3D 光晕同一口径。
    const rgb = liveColors?.[liveLedIndex(key.keyIndex, key.logicalLed)];
    if (!rgb || (rgb[0] === 0 && rgb[1] === 0 && rgb[2] === 0)) {
      return props.colorOf(key);
    }
    return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]})`;
  };
  return <KeyGrid {...props} colorOf={colorOf} live />;
}

function KeyGrid({ layout, selected, onSelect, colorOf, labelOf, toneOf, live = false }: Props) {
  return (
    <div
      className="kb2d"
      style={{ width: layout.width * UNIT, height: layout.height * UNIT }}
    >
      {layout.keys.map((key) => {
        const label = labelOf?.(key);
        const tone = live ? undefined : toneOf?.(key, label ?? "");
        const liveColor = colorOf(key);
        const rgb = live && /^rgb\(/.test(liveColor)
          ? liveColor.match(/\d+/g)?.slice(0, 3).map(Number) ?? []
          : [];
        const [red = 0, green = 0, blue = 0] = rgb;
        const brightness =
          rgb.length === 3 ? (red * 299 + green * 587 + blue * 114) / 1000 : 0;
        return (
          <button
            type="button"
            key={key.keyIndex}
            aria-pressed={key.keyIndex === selected}
            aria-label={`键位 ${key.keyIndex}，矩阵槽位 ${key.matrixCell}${label ? `，${label}` : ""}`}
            className={[
              "kb2d-key",
              key.keyIndex === selected ? "is-selected" : "",
              tone?.metal ? "is-metal" : "",
            ]
              .filter(Boolean)
              .join(" ")}
            title={`键位 ${key.keyIndex} · 矩阵槽位 ${key.matrixCell}${label ? ` · ${label}` : ""}`}
            onClick={() => {
              onSelect(key.keyIndex);
            }}
            style={{
              left: key.x * UNIT,
              top: key.y * UNIT,
              width: key.w * UNIT - 3,
              height: key.h * UNIT - 3,
              background: tone?.base ?? liveColor,
              ...(tone ? { color: tone.legend } : {}),
              ...(live && rgb.length === 3
                ? { color: brightness > 140 ? "#141414" : "#f4f4f2" }
                : {}),
            }}
          >
            {label ? <span className="kb2d-label">{label}</span> : null}
          </button>
        );
      })}
    </div>
  );
}
