import { useEffect, useRef, type ReactNode } from "react";

import { DockDevice } from "../features/device/DockDevice";
import { DockLighting } from "../features/lighting/DockLighting";
import { DockMacros } from "../features/macros/DockMacros";
import { DockPaint } from "../features/paint/DockPaint";
import { DockProfiles } from "../features/profiles/DockProfiles";
import { DockRemap } from "../features/remap/DockRemap";
import { DockRhythm } from "../features/rhythm/DockRhythm";
import { useWorkspace } from "../store/workspace";

interface RowProps {
  children: ReactNode;
  /** 右侧动作区：草稿摘要 + 次要按钮 + 唯一主 CTA。 */
  actions?: ReactNode;
}

/** 配置坞里的一行：左侧横排控件组，右侧动作区固定在最右。 */
export function DockRow({ children, actions }: RowProps) {
  return (
    <div className="flex flex-wrap items-start gap-x-6 gap-y-3">
      {children}
      {actions === undefined ? null : (
        <div className="ml-auto flex shrink-0 flex-wrap items-end gap-2">{actions}</div>
      )}
    </div>
  );
}

/**
 * 底部配置坞：只渲染当前上下文的一份配置，切上下文时整块卸载，不置灰、不残留。
 * 高度按内容自适应，上限 34vh；超出在坞内滚动。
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
      className="dock-surface flex max-h-[var(--dock-max)] min-h-[var(--dock-min)] shrink-0 flex-col overflow-hidden"
      aria-label="当前上下文配置"
      data-testid="dock"
    >
      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">
        {mode === "remap" ? <DockRemap /> : null}
        {mode === "lighting" ? <DockLighting /> : null}
        {mode === "paint" ? <DockPaint /> : null}
        {mode === "rhythm" ? <DockRhythm /> : null}
        {mode === "macros" ? <DockMacros /> : null}
        {mode === "profiles" ? <DockProfiles /> : null}
        {mode === "device" ? <DockDevice /> : null}
      </div>
    </section>
  );
}
