import { Button, SegmentedControl, Text } from "@mantine/core";
import {
  Component,
  Suspense,
  lazy,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";

import type { KeycapTone } from "../lib/keycapTheme";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import { Keyboard2D } from "./Keyboard2D";

const Keyboard3D = lazy(async () => {
  const module = await import("./Keyboard3D");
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

function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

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
  labelOf?: (key: KeyboardKey) => string;
  /** 3D 需要 HSL 三元组。 */
  colorOfHsl: (key: KeyboardKey) => [number, number, number];
  /** 物理键帽配色（真机三视图）；灯效页不传，按 RGB 预览。 */
  toneOf?: (key: KeyboardKey, label: string) => KeycapTone;
  markOf?: (key: KeyboardKey) => boolean;
  /** 前灯条颜色（RGB 锚点），空数组用默认彩虹。 */
  anchorColors?: string[];
}

const MODE_KEY = "nut108.viewMode";

/** 3D/2D 主画布：3D 懒加载，失败或低性能自动退回 2D，功能不丢。 */
export function KeyboardStage({
  layout,
  selected,
  onSelect,
  colorOf,
  labelOf,
  colorOfHsl,
  toneOf,
  markOf,
  anchorColors = [],
}: Props) {
  const [webgl, setWebgl] = useState(false);
  const [mode, setMode] = useState<"3d" | "2d">("3d");
  // WebGL 能力（探测）与渲染失败（运行时）分开：失败后仍允许重试 3D。
  const [renderFailed, setRenderFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [fallbackReason, setFallbackReason] = useState<string | null>(null);
  const reducedMotion = useMemo(() => prefersReducedMotion(), []);

  useEffect(() => {
    const available = hasWebgl();
    setWebgl(available);
    const saved = window.localStorage.getItem(MODE_KEY);
    // `?view=2d` 方便截图与排障，不改变持久化偏好
    const forced = new URLSearchParams(window.location.search).get("view");
    if (!available) {
      setMode("2d");
      setFallbackReason("WebGL 不可用");
    } else if (forced === "2d" || forced === "3d") {
      setMode(forced);
    } else if (saved === "2d" || saved === "3d") {
      setMode(saved);
    }
  }, []);

  function switchMode(next: "3d" | "2d"): void {
    setMode(next);
    window.localStorage.setItem(MODE_KEY, next);
  }

  function fallBack(reason: string): void {
    setRenderFailed(true);
    setMode("2d");
    setFallbackReason(reason);
  }

  // 切回 3D：复位失败态并递增 attempt，让 StageBoundary 重新挂载后真正重试渲染。
  function retry3d(): void {
    setFallbackReason(null);
    setRenderFailed(false);
    setAttempt((value) => value + 1);
    switchMode("3d");
  }

  const effective = webgl && !renderFailed ? mode : "2d";

  return (
    <div className="stage">
      <div className="stage-canvas">
        {effective === "3d" ? (
          <StageBoundary key={attempt} onFail={() => fallBack("3D 渲染出错")}>
            <Suspense fallback={<div className="stage-loading">正在加载 3D 场景…</div>}>
              <Keyboard3D
                layout={layout}
                selected={selected}
                onSelect={onSelect}
                colorOf={colorOfHsl}
                labelOf={labelOf ?? ((key) => String(key.keyIndex))}
                {...(toneOf ? { toneOf } : {})}
                {...(markOf ? { markOf } : {})}
                anchorColors={anchorColors}
                reducedMotion={reducedMotion}
                onContextLost={fallBack}
              />
            </Suspense>
          </StageBoundary>
        ) : (
          <div className="kb2d-wrap">
            <Keyboard2D
              layout={layout}
              selected={selected}
              onSelect={onSelect}
              colorOf={colorOf}
              {...(labelOf ? { labelOf } : {})}
              {...(toneOf ? { toneOf } : {})}
            />
          </div>
        )}
      </div>

      <div className="stage-toolbar">
        {fallbackReason ? (
          <Text size="xs" c="orange">
            已回退 2D：{fallbackReason}
          </Text>
        ) : null}
        {effective === "2d" && webgl ? (
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            onClick={retry3d}
          >
            切回 3D
          </Button>
        ) : null}
        <SegmentedControl
          size="xs"
          value={effective}
          onChange={(value) => {
            if (value === "3d") {
              retry3d();
            } else {
              switchMode("2d");
            }
          }}
          data={[
            { label: "3D", value: "3d", disabled: !webgl },
            { label: "2D", value: "2d" },
          ]}
        />
      </div>
    </div>
  );
}
