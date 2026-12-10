import { useEffect, useRef, type ReactNode } from "react";

import { DockDevice } from "../features/device/DockDevice";
import { DockLighting } from "../features/lighting/DockLighting";
import { DockMacros } from "../features/macros/DockMacros";
import { DockPaint } from "../features/paint/DockPaint";
import { DockProfiles } from "../features/profiles/DockProfiles";
import { DockRemap } from "../features/remap/DockRemap";
import { DockRhythm } from "../features/rhythm/DockRhythm";
import { DockSnake } from "../features/snake/DockSnake";
import { useWorkspace } from "../store/workspace";

interface RowProps {
  children: ReactNode;
  /** 右侧动作区：状态 + 次要动作 + 唯一主 CTA，竖向堆叠、底部对齐。 */
  actions?: ReactNode;
  /**
   * 整行按内容宽度居中，而不是铺满内容区。
   *
   * 给「控件列少、但横向会被拉开」的上下文用（律动只有三列 + 动作列）。开了以后
   * 这一行会收在 3D 键盘的横向轮廓之内，中间不再留一大段空档；需要靠剩余空间撑开的
   * 上下文（宏的编辑器、设备的多列）保持默认的铺满行为。
   */
  center?: boolean;
}

/**
 * 配置坞里的一行：左侧横排控件组，右侧固定宽度的动作列。
 *
 * 动作列带左分隔线且撑满坞高，所以「应用并保存」在三档坞高下都停在同一个位置，
 * 换上下文不需要重新找主 CTA。
 */
export function DockRow({ children, actions, center = false }: RowProps) {
  return (
    <div
      className={`flex min-h-full items-stretch gap-4 ${
        center ? "mx-auto w-fit max-w-full" : "w-full"
      }`}
    >
      {/* self-center：控件组在坞内垂直居中，空档上下均分；换行成两三行时整块一起居中 */}
      <div
        className={`flex min-w-0 flex-wrap content-center items-start gap-x-6 gap-y-3 self-center ${
          center ? "flex-none" : "flex-1"
        }`}
      >
        {children}
      </div>
      {actions === undefined ? null : (
        <div className="flex w-[212px] shrink-0 flex-col items-stretch border-l border-stroke pl-4">
          {/* 竖向同样居中，空档与左侧控件上下对称；内容超高时 sticky 保证主 CTA 不被滚出屏幕 */}
          <div className="sticky bottom-0 my-auto flex flex-col items-stretch gap-2">{actions}</div>
        </div>
      )}
    </div>
  );
}

/**
 * 底部配置坞：只渲染当前上下文的一份配置，切上下文时整块卸载，不置灰、不残留。
 * 高度对所有上下文统一（`--dock-h`），切页面时画布高度不变，3D 键盘不缩放。
 */
export function Dock() {
  const mode = useWorkspace((state) => state.mode);
  const ref = useRef<HTMLElement>(null);

  // Toast 必须停在配置坞之上：把坞高写进 CSS 变量，ToastHost 用它定位。
  useEffect(() => {
    const element = ref.current;
    if (!element) {
      return;
    }
    const apply = () => {
      document.documentElement.style.setProperty(
        "--toast-offset",
        `${Math.round(element.getBoundingClientRect().height) + 16}px`,
      );
    };
    apply();
    const observer = new ResizeObserver(apply);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, []);

  return (
    <section
      ref={ref}
      className="dock-surface flex shrink-0 flex-col overflow-hidden"
      aria-label="当前上下文配置"
      data-testid="dock"
    >
      {/* key 让上下文切换时整块重挂载，配合入场动画做一次短过渡 */}
      <div key={mode} className="dock-pane flex min-h-0 flex-1 flex-col overflow-y-auto px-0 py-3">
        <div className="mx-auto flex w-full max-w-[var(--shell-max)] flex-1 flex-col px-[var(--gutter-x)]">
          {mode === "remap" ? <DockRemap /> : null}
          {mode === "lighting" ? <DockLighting /> : null}
          {mode === "paint" ? <DockPaint /> : null}
          {mode === "rhythm" ? <DockRhythm /> : null}
          {mode === "snake" ? <DockSnake /> : null}
          {mode === "macros" ? <DockMacros /> : null}
          {mode === "profiles" ? <DockProfiles /> : null}
          {mode === "device" ? <DockDevice /> : null}
        </div>
      </div>
    </section>
  );
}
