import type { DragEvent } from "react";

import type { HsColor } from "../api/types";
import { findArrowCluster } from "../lib/arrowCluster";
import type { KeycapTone } from "../lib/keycapTheme";
import { PAINT_MIME, isEraseDrag, parsePaintDrag } from "../lib/paintDrag";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import { liveLedIndex, useLiveAnchorColors, useLiveKeyColors } from "../store/liveFrame";
import { useWorkspace } from "../store/workspace";

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  /** 键帽背景色（CSS 颜色）。传了 `toneOf` 时被真机配色覆盖。 */
  colorOf: (key: KeyboardKey) => string;
  /** 键帽文字；不传则不画。 */
  labelOf?: (key: KeyboardKey) => string;
  /** 真机键帽配色（底色 + 字色）；改键上下文传，灯效上下文按 RGB 预览不传。 */
  toneOf?: (key: KeyboardKey, label: string) => KeycapTone;
  /** 实时预览期间键帽底色改吃实时帧色，不用物理配色。 */
  live?: boolean;
  /** 前灯条 21 个锚点的颜色；为空时不渲染灯条。 */
  anchorColors?: string[];
  /** 底栏色块拖到 2D 键帽：null 表示删除色。 */
  onDropPaint?: (keyIndex: number, color: HsColor | null) => void;
  /** 点击方向键区右上角方灯。 */
  onArrowLightClick?: () => void;
}

const UNIT = 34;
const BAR_HEIGHT = 12;
const BAR_GAP_Y = 10;
const BAR_IDLE_COLOR = "#1a1a1a";
/** 21 个锚点（cell 126–146）均分给 4 段，断点与 3D 灯条一致（约 23%/46%/70%）。 */
const BAR_SEGMENT_BOUNDS: ReadonlyArray<readonly [number, number]> = [
  [0, 5],
  [5, 10],
  [10, 15],
  [15, 21],
] as const;
const BAR_SEGMENT_WIDTHS = [0.23, 0.23, 0.24, 0.3] as const;

/**
 * 2D 精确编辑视图。WebGL 不可用、上下文丢失或用户主动切换时用它，
 * 功能与 3D 完全一致；配色口径也与 3D 对齐（有物理配色时用物理配色）。
 */
export function Keyboard2D(props: Props) {
  // 只有实时预览才挂载取帧组件：非预览状态下不跑 10 Hz 轮询。
  return props.live ? <LiveKeyboard2D {...props} /> : <KeyGrid {...props} />;
}

/**
 * 2D 实时预览。自己按 10 fps 取帧色，不把 10 Hz 状态抬到上层：
 * 全黑帧当作「这一格没有灯」，回退到记录色/草稿。
 */
function LiveKeyboard2D(props: Props) {
  const liveColors = useLiveKeyColors();
  const gain = useWorkspace((state) => state.previewGain);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const liveAnchors = useLiveAnchorColors(gain);
  const colorOf = (key: KeyboardKey): string => {
    // 上色层开启时锁定键保持画笔色：未锁定键才跟随实时帧，否则读回帧里
    // 记录 0 的预置色会盖掉用户刚上的颜色。
    if (paintEnabled && paintLocked[key.matrixCell]) {
      return props.colorOf(key);
    }
    // Esc 的孤儿灯不在 130 颗逻辑灯里，固件把它镜像到逻辑灯 0（`~` 键），
    // 读 0 号灯就是真机上 Esc 的颜色 —— 与 3D 光晕同一口径。
    const rgb = liveColors?.[liveLedIndex(key.keyIndex, key.logicalLed)];
    if (!rgb || (rgb[0] === 0 && rgb[1] === 0 && rgb[2] === 0)) {
      return props.colorOf(key);
    }
    return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]})`;
  };
  const anchors = liveAnchors ?? props.anchorColors;
  return (
    <KeyGrid
      {...props}
      {...(anchors ? { anchorColors: anchors } : {})}
      colorOf={colorOf}
      live
    />
  );
}

function KeyGrid({
  layout,
  selected,
  onSelect,
  colorOf,
  labelOf,
  toneOf,
  live = false,
  anchorColors = [],
  onDropPaint,
  onArrowLightClick,
}: Props) {
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);
  const arrowLightOpen = useWorkspace((state) => state.arrowLightOpen);
  const width = layout.width * UNIT;
  const totalBar = width * 0.94;
  const segmentGap = totalBar * 0.012;
  const usableBar = totalBar - segmentGap * 3;
  const showBar = anchorColors.length > 0;
  const arrow = findArrowCluster(layout.keys);
  const squareSize = 0.55 * UNIT;

  function handleDrop(event: DragEvent, keyIndex: number): void {
    if (!onDropPaint) {
      return;
    }
    event.preventDefault();
    const raw = event.dataTransfer.getData(PAINT_MIME);
    if (!raw) {
      return;
    }
    const color = parsePaintDrag(raw);
    if (color === null && !isEraseDrag(raw)) {
      return;
    }
    onDropPaint(keyIndex, color);
  }

  return (
    <div
      className="kb2d relative m-auto shrink-0"
      style={{
        width,
        height: layout.height * UNIT + (showBar ? BAR_GAP_Y + BAR_HEIGHT : 0),
      }}
    >
      {layout.keys.map((key) => {
        const label = labelOf?.(key);
        const tone = live ? undefined : toneOf?.(key, label ?? "");
        const liveColor = colorOf(key);
        const rgb =
          live && /^rgb\(/.test(liveColor)
            ? (liveColor.match(/\d+/g)?.slice(0, 3).map(Number) ?? [])
            : [];
        const [red = 0, green = 0, blue = 0] = rgb;
        const brightness = rgb.length === 3 ? (red * 299 + green * 587 + blue * 114) / 1000 : 0;
        const isSelected = key.keyIndex === selected;
        return (
          <button
            type="button"
            key={key.keyIndex}
            aria-pressed={isSelected}
            aria-label={`键位 ${key.keyIndex}，矩阵槽位 ${key.matrixCell}${label ? `，${label}` : ""}`}
            className={[
              "kb2d-key absolute grid place-items-center rounded-xs border border-white/7 px-[3px] text-[11px] leading-tight tracking-[-0.01em]",
              "shadow-[inset_0_1px_0_rgba(255,255,255,0.06),0_3px_7px_rgba(0,0,0,0.35)]",
              "transition-[transform,border-color,box-shadow] duration-[var(--dur-fast)]",
              "hover:z-[var(--z-key)] hover:-translate-y-px hover:border-white/25",
              isSelected
                ? "is-selected z-[var(--z-key-selected)] -translate-y-0.5 scale-[1.04] border-selection shadow-[0_0_0_2px_var(--selection),0_0_0_4px_var(--selection-soft),0_12px_20px_rgba(0,0,0,0.45)]"
                : "",
            ]
              .filter(Boolean)
              .join(" ")}
            title={`键位 ${key.keyIndex} · 矩阵槽位 ${key.matrixCell}${label ? ` · ${label}` : ""}`}
            onDragOver={(event) => {
              if (onDropPaint && event.dataTransfer.types.includes(PAINT_MIME)) {
                event.preventDefault();
                event.dataTransfer.dropEffect = "copy";
              }
            }}
            onDrop={(event) => {
              handleDrop(event, key.keyIndex);
            }}
            onClick={() => {
              onSelect(key.keyIndex);
            }}
            style={{
              left: key.x * UNIT,
              top: key.y * UNIT,
              width: key.w * UNIT - 3,
              height: key.h * UNIT - 3,
              background: tone?.base ?? liveColor,
              // 键帽字色是中性的，和主题无关：真机键帽不是主题的一部分
              color:
                live && rgb.length === 3
                  ? brightness > 140
                    ? "#141414"
                    : "#f4f4f2"
                  : (tone?.legend ?? "#d7d9de"),
            }}
          >
            {label ? <span className="kb2d-label">{label}</span> : null}
          </button>
        );
      })}

      {/* 方向键区右上角方灯：点开独立装饰灯浮层，和点键帽打开检查器同一条路径。 */}
      {arrow && onArrowLightClick ? (
        <button
          type="button"
          aria-label="打开方向键装饰灯"
          title="方向键装饰灯"
          data-testid="arrow-light-hotspot"
          className={`absolute grid place-items-center rounded-xs border ${
            arrowLightOpen
              ? "border-selection shadow-[0_0_0_2px_var(--selection),0_0_12px_var(--selection-soft)]"
              : "border-stroke-strong"
          }`}
          style={{
            left: (arrow.right + 0.07) * UNIT - squareSize,
            top: (arrow.top - 0.5) * UNIT,
            width: squareSize,
            height: squareSize,
            background: "var(--panel-3)",
          }}
          onClick={onArrowLightClick}
        >
          <span
            className="h-1/2 w-1/2 rounded-full"
            style={{ background: arrowLightColor, boxShadow: `0 0 8px ${arrowLightColor}` }}
          />
        </button>
      ) : null}

      {showBar ? (
        <div
          className="absolute flex items-stretch"
          aria-label="前灯条"
          style={{
            left: (width - totalBar) / 2,
            top: layout.height * UNIT + BAR_GAP_Y,
            width: totalBar,
            height: BAR_HEIGHT,
            gap: segmentGap,
          }}
        >
          {BAR_SEGMENT_BOUNDS.map(([start, end], segmentIndex) => (
            <div
              key={segmentIndex}
              className="flex min-w-0 overflow-hidden rounded-[2px]"
              style={{ width: usableBar * (BAR_SEGMENT_WIDTHS[segmentIndex] ?? 0) }}
            >
              {Array.from({ length: end - start }, (_, offset) => {
                const anchor = start + offset;
                return (
                  <span
                    key={anchor}
                    aria-label={`前灯条锚点 ${anchor}`}
                    className="h-full min-w-0 flex-1"
                    style={{ background: anchorColors[anchor] ?? BAR_IDLE_COLOR }}
                  />
                );
              })}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}
