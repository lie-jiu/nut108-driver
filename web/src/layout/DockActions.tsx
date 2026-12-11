import { createContext, useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";

/** 模式选择器右侧的动作槽：各模式把「有改动」时的保存/丢弃动作投到这里。 */
export const DockActionsContext = createContext<HTMLElement | null>(null);

/**
 * 把当前模式的保存动作渲染到模式选择器右边。
 *
 * 只有 dirty 时才显示：配置页不再常驻一条固定宽度的右侧动作列，省出的横向空间
 * 留给内容，避免窄窗口里出现左右滚动。
 */
export function DockModeActions({
  children,
  show = true,
}: {
  children: ReactNode;
  show?: boolean;
}) {
  const target = useContext(DockActionsContext);
  if (!show || !target) {
    return null;
  }
  return createPortal(children, target);
}
