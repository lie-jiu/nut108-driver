import { Component, Suspense, lazy, useEffect, useState, type ReactNode } from "react";

import type { KeycapTone } from "../lib/keycapTheme";
import type { HsColor } from "../api/types";
import { hasWebgl } from "../lib/webgl";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import type { ViewMode } from "../store/workspace";
import { Button } from "../ui/Button";
import { Keyboard2D } from "./Keyboard2D";

const Keyboard3D = lazy(async () => {
  const module = await import("./Keyboard3D");
  return { default: module.Keyboard3D };
});

class StageBoundary extends Component<
  { onFail: () => void; children: ReactNode },
  { failed: boolean }
> {
  override state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  override componentDidCatch(): void {
    this.props.onFail();
  }

  override render(): ReactNode {
    return this.state.failed ? null : this.props.children;
  }
}

interface Props {
  layout: KeyboardLayout;
  selected: number | null;
  onSelect: (keyIndex: number) => void;
  colorOf: (key: KeyboardKey) => string;
  /** 2D 回退时开实时灯色；3D 光晕直接读 liveFrame store，不走 React。 */
  live?: boolean;
  labelOf?: (key: KeyboardKey) => string;
  /** 3D 需要 HSL 三元组。 */
  colorOfHsl: (key: KeyboardKey) => [number, number, number];
  /** 物理键帽配色（改键上下文）；灯效上下文不传，按 RGB 预览。 */
  toneOf?: (key: KeyboardKey, label: string) => KeycapTone;
  markOf?: (key: KeyboardKey) => boolean;
  /** 前灯条颜色（RGB 锚点），空数组用默认彩虹。 */
  anchorColors?: string[];
  /** 底栏色块拖到键帽：color 为 null 表示删除色（解除该格上色）。 */
  onDropPaint?: (keyIndex: number, color: HsColor | null) => void;
  /** 点击方向键区右上角方灯，打开装饰灯浮层。 */
  onArrowLightClick?: () => void;
  /** 装饰灯浮层打开时，3D 相机聚焦方灯。 */
  focusArrowLight?: boolean;
  /** 装饰灯预览色；硬件无读回，仅本地示意。 */
  arrowLightColor?: string;
  /** 3D/2D 偏好由顶栏控制。 */
  view: ViewMode;
  /** 选中键后镜头聚焦；2D 下不生效。 */
  autoFocus?: boolean;
  /** 是否在画布上渲染选中态；上色模式传 false（键帽颜色本身就是反馈）。 */
  showSelection?: boolean;
  reducedMotion?: boolean;
  /** 取景基准视口（窗口宽 × 常规坞高时的舞台高）；不传时 3D 按画布自身尺寸取景。 */
  fitViewport?: { width: number; height: number };
}

/**
 * 3D/2D 主画布：3D 懒加载，失败或不支持自动退回 2D，功能不丢。
 * 3D/2D 切换在顶栏，这里只负责渲染、回退与方向键导航。
 */
export function KeyboardStage({
  layout,
  selected,
  onSelect,
  colorOf,
  live = false,
  labelOf,
  colorOfHsl,
  toneOf,
  markOf,
  anchorColors = [],
  onDropPaint,
  onArrowLightClick,
  focusArrowLight,
  arrowLightColor,
  view,
  autoFocus = true,
  showSelection = true,
  reducedMotion = false,
  fitViewport,
}: Props) {
  const webgl = hasWebgl();
  // 渲染失败（运行时）与能力探测分开：失败后仍允许重试 3D。
  const [renderFailed, setRenderFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [fallbackReason, setFallbackReason] = useState<string | null>(
    webgl ? null : "当前环境不支持 WebGL",
  );

  function fallBack(reason: string): void {
    setRenderFailed(true);
    setFallbackReason(reason);
  }

  // 顶栏切回 3D：复位失败态并递增 attempt，让 StageBoundary 重新挂载后真正重试渲染。
  useEffect(() => {
    if (view === "3d") {
      setFallbackReason(webgl ? null : "当前环境不支持 WebGL");
      setRenderFailed(false);
      setAttempt((value) => value + 1);
    }
  }, [view, webgl]);

  const effective: ViewMode = webgl && !renderFailed && view === "3d" ? "3d" : "2d";
  // 方向键导航仍用真实 selected；上色模式只是不把选中态交给画布渲染。
  const canvasSelected = showSelection ? selected : null;

  /**
   * 方向键在键位之间移动选中。3D 里的键帽是 WebGL 网格，DOM 里没有对应控件，
   * 没有这条路径的话「选中某个键」就只能在 2D 或用鼠标完成。
   *
   * 选法：只看前进方向上的键，主轴位移 + 1.6 × 横向偏移 取最小，
   * 于是从空格上按 ↑ 落到 B，而不是斜着跳到远处的键。
   */
  function moveSelection(dx: number, dy: number): void {
    const keys = layout.keys;
    const current = keys.find((key) => key.keyIndex === selected);
    if (!current) {
      const first = keys[0];
      if (first) {
        onSelect(first.keyIndex);
      }
      return;
    }
    const cx = current.x + current.w / 2;
    const cy = current.y + current.h / 2;
    let best: KeyboardKey | null = null;
    let bestScore = Number.POSITIVE_INFINITY;
    for (const key of keys) {
      if (key.keyIndex === current.keyIndex) {
        continue;
      }
      const kx = key.x + key.w / 2;
      const ky = key.y + key.h / 2;
      const along = (kx - cx) * dx + (ky - cy) * dy;
      if (along <= 0.15) {
        continue;
      }
      const cross = Math.abs((kx - cx) * dy - (ky - cy) * dx);
      const score = along + cross * 1.6;
      if (score < bestScore) {
        bestScore = score;
        best = key;
      }
    }
    if (best) {
      onSelect(best.keyIndex);
    }
  }

  const arrows: Record<string, readonly [number, number]> = {
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
  };

  return (
    <div
      className="stage relative h-full w-full overflow-hidden focus-visible:outline-offset-[-3px]"
      role="group"
      aria-label="键盘画布：方向键切换选中键，Esc 取消选中"
      tabIndex={0}
      onKeyDown={(event) => {
        // 2D 模式下焦点在键帽按钮上时，方向键交给按钮自己（不抢）
        if (event.target !== event.currentTarget) {
          return;
        }
        const dir = arrows[event.key];
        if (!dir) {
          return;
        }
        event.preventDefault();
        moveSelection(dir[0], dir[1]);
      }}
    >
      <div className="stage-canvas absolute inset-0">
        {effective === "3d" ? (
          <StageBoundary key={attempt} onFail={() => fallBack("3D 渲染出错")}>
            <Suspense
              fallback={
                <div className="stage-loading absolute inset-0 grid place-items-center text-xs tracking-[0.08em] text-muted">
                  正在加载 3D 场景…
                </div>
              }
            >
              <Keyboard3D
                layout={layout}
                selected={canvasSelected}
                onSelect={onSelect}
                colorOf={colorOfHsl}
                {...(labelOf ? { labelOf } : {})}
                {...(toneOf ? { toneOf } : {})}
                {...(markOf ? { markOf } : {})}
                anchorColors={anchorColors}
                {...(onDropPaint ? { onDropPaint } : {})}
                {...(onArrowLightClick ? { onArrowLightClick } : {})}
                {...(focusArrowLight ? { focusArrowLight } : {})}
                {...(arrowLightColor ? { arrowLightColor } : {})}
                reducedMotion={reducedMotion}
                autoFocus={autoFocus}
                {...(fitViewport !== undefined ? { fitViewport } : {})}
                onContextLost={fallBack}
              />
            </Suspense>
          </StageBoundary>
        ) : (
          <div className="kb2d-wrap flex h-full overflow-auto px-8 pt-16 pb-8">
            <Keyboard2D
              layout={layout}
              selected={canvasSelected}
              onSelect={onSelect}
              colorOf={colorOf}
              live={live}
              anchorColors={anchorColors}
              {...(onDropPaint ? { onDropPaint } : {})}
              {...(onArrowLightClick ? { onArrowLightClick } : {})}
              {...(labelOf ? { labelOf } : {})}
              {...(toneOf ? { toneOf } : {})}
            />
          </div>
        )}
      </div>

      {fallbackReason ? (
        <div className="absolute top-4 left-[var(--shell-inset)] z-[var(--z-stage-overlay)] flex items-center gap-2">
          <span className="text-xs text-warning">{fallbackReason}</span>
          {webgl && view === "3d" ? (
            <Button
              size="sm"
              variant="subtle"
              onClick={() => {
                setFallbackReason(null);
                setRenderFailed(false);
                setAttempt((value) => value + 1);
              }}
            >
              重试 3D
            </Button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
