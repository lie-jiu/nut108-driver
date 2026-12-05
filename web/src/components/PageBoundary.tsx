import { Component, type ErrorInfo, type ReactNode } from "react";

import { Button } from "../ui/Button";

interface Props {
  children: ReactNode;
}

interface State {
  error: Error | null;
}

/**
 * 页面级错误边界：单个区域渲染失败时只坏这一块，不让整个 shell 挂掉。
 *
 * React 在渲染期抛错且没有边界时会卸载整棵树，页面只剩 body 背景色（深色主题下
 * 看起来就是「黑屏」）。这里兜住错误并显示原因，用户可以切上下文或直接重载。
 */
export class PageBoundary extends Component<Props, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("页面渲染失败", error, info.componentStack);
  }

  override render(): ReactNode {
    const { error } = this.state;
    if (!error) {
      return this.props.children;
    }
    return (
      <div className="flex flex-col gap-3 p-6" role="alert">
        <h2 className="text-lg text-ink">这个区域渲染失败了</h2>
        <p className="text-sm text-muted">
          其他区域不受影响，可以先切到别的上下文，或点下面重新加载。
        </p>
        <p className="text-xs whitespace-pre-wrap text-danger">{error.message}</p>
        <Button
          size="sm"
          className="w-fit"
          onClick={() => {
            window.location.reload();
          }}
        >
          重新加载
        </Button>
      </div>
    );
  }
}
