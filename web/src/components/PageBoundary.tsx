import { Button, Stack, Text, Title } from "@mantine/core";
import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props {
  children: ReactNode;
}

interface State {
  error: Error | null;
}

/**
 * 页面级错误边界：单个页面渲染失败时只坏这一块，不让整个 shell 挂掉。
 *
 * React 在渲染期抛错且没有边界时会卸载整棵树，页面只剩 body 背景色（深色主题下
 * 看起来就是「黑屏」）。这里兜住错误并显示原因，用户可以切页或直接重载。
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
      <Stack gap="sm" p="lg" className="page-error">
        <Title order={4}>这个页面渲染失败了</Title>
        <Text size="sm" c="dimmed">
          其他页面不受影响，可以先切到别的页，或点下面重新加载。
        </Text>
        <Text size="xs" c="red" style={{ whiteSpace: "pre-wrap" }}>
          {error.message}
        </Text>
        <Button
          size="xs"
          variant="light"
          w="fit-content"
          onClick={() => {
            window.location.reload();
          }}
        >
          重新加载
        </Button>
      </Stack>
    );
  }
}
