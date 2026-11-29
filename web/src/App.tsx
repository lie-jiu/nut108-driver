import { Badge, Button, Group, MantineProvider, Stack, Text, Title } from "@mantine/core";
import "@mantine/core/styles.css";
import { lazy, Suspense, useEffect, useMemo, useState } from "react";

import { Keyboard2D } from "./spike/Keyboard2D";
import { KEY_COUNT, loadLayout } from "./spike/layout";
import { useSelection } from "./spike/store";
import "./styles.css";

// 3D 场景按需加载：DOM 外壳先出现，Three 相关依赖单独成 chunk
const Keyboard3D = lazy(async () => {
  const module = await import("./spike/Keyboard3D");
  return { default: module.Keyboard3D };
});

function hasWebgl(): boolean {
  try {
    const canvas = document.createElement("canvas");
    return Boolean(canvas.getContext("webgl2") ?? canvas.getContext("webgl"));
  } catch {
    return false;
  }
}

export default function App() {
  const layout = useMemo(loadLayout, []);
  const { selected, mode, setSelected, setMode } = useSelection();
  const [webgl, setWebgl] = useState(false);

  useEffect(() => {
    setWebgl(hasWebgl());
  }, []);

  // WebGL 不可用时强制 2D，不让用户点进一个空白画布
  const effectiveMode = webgl ? mode : "2d";
  const selectedKey = selected === null ? undefined : layout.keys[selected];

  return (
    <MantineProvider defaultColorScheme="dark">
      <div className="app">
        <header className="app-header">
          <Stack gap={2}>
            <Title order={3}>NUT108 键盘驱动</Title>
            <Text size="xs" c="dimmed">
              M0 spike：布局来自 fixtures/layout，尚未连接设备
            </Text>
          </Stack>
          <Group gap="xs">
            <Badge color={webgl ? "teal" : "red"} variant="light">
              {webgl ? "WebGL 可用" : "WebGL 不可用 → 2D"}
            </Badge>
            <Badge variant="light">{KEY_COUNT} 键</Badge>
            <Button
              size="xs"
              variant={effectiveMode === "3d" ? "filled" : "outline"}
              disabled={!webgl}
              onClick={() => {
                setMode("3d");
              }}
            >
              3D
            </Button>
            <Button
              size="xs"
              variant={effectiveMode === "2d" ? "filled" : "outline"}
              onClick={() => {
                setMode("2d");
              }}
            >
              2D
            </Button>
          </Group>
        </header>

        <main className="app-stage">
          {effectiveMode === "3d" ? (
            <Suspense fallback={<div className="kb3d-loading">正在加载 3D 场景…</div>}>
              <Keyboard3D layout={layout} selected={selected} onSelect={setSelected} />
            </Suspense>
          ) : (
            <div className="kb2d-wrap">
              <Keyboard2D layout={layout} selected={selected} onSelect={setSelected} />
            </div>
          )}
        </main>

        <footer className="app-footer">
          {selectedKey ? (
            <Text size="sm">
              已选中：键 {selectedKey.keyIndex} · 矩阵槽位 {selectedKey.matrixCell} · 逻辑灯{" "}
              {selectedKey.logicalLed} · 位置 ({selectedKey.x.toFixed(2)},{" "}
              {selectedKey.y.toFixed(2)})
            </Text>
          ) : (
            <Text size="sm" c="dimmed">
              点一个键帽看看索引是否正确（109 / 147 / 130 是不同口径）
            </Text>
          )}
        </footer>
      </div>
    </MantineProvider>
  );
}
