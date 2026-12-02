import { Button, SegmentedControl, Text } from "@mantine/core";
import {
  Component,
  Suspense,
  lazy,
  useEffect,
  useState,
  type ReactNode,
} from "react";

import type { KeycapTone } from "../lib/keycapTheme";
import type { KeyboardKey, KeyboardLayout } from "../store/app";
import type { ViewMode } from "../store/workspace";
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
  /** 2D 回退用的实时灯色；3D 光晕直接读 liveFrame store，不走 React。 */
  liveColorOf?: (key: KeyboardKey) => string;
  labelOf?: (key: KeyboardKey) => string;
  /** 3D 需要 HSL 三元组。 */
  colorOfHsl: (key: KeyboardKey) => [number, number, number];
  /** 物理键帽配色（真机三视图）；灯效页不传，按 RGB 预览。 */
  toneOf?: (key: KeyboardKey, label: string) => KeycapTone;
  markOf?: (key: KeyboardKey) => boolean;
  /** 前灯条颜色（RGB 锚点），空数组用默认彩虹。 */
  anchorColors?: string[];
  /** 装饰灯预览色；硬件无读回，仅本地示意。 */
  arrowLightColor?: string;
  /** 3D/2D 偏好由设置与画布共同控制。 */
  view: ViewMode;
  onViewChange: (mode: ViewMode) => void;
  /** 选中键后镜头聚焦；2D 下不生效。 */
  autoFocus?: boolean;
  reducedMotion?: boolean;
}

/** 3D/2D 主画布：3D 懒加载，失败或低性能自动退回 2D，功能不丢。 */
export function KeyboardStage({
  layout,
  selected,
  onSelect,
  colorOf,
  liveColorOf,
  labelOf,
  colorOfHsl,
  toneOf,
  markOf,
  anchorColors = [],
  arrowLightColor,
  view,
  onViewChange,
  autoFocus = true,
  reducedMotion = false,
}: Props) {
  const [webgl, setWebgl] = useState(() => hasWebgl());
  // WebGL 能力（探测）与渲染失败（运行时）分开：失败后仍允许重试 3D。
  const [renderFailed, setRenderFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [fallbackReason, setFallbackReason] = useState<string | null>(null);

  useEffect(() => {
    const available = hasWebgl();
    setWebgl(available);
    if (!available) {
      setFallbackReason("当前环境不支持 WebGL");
    }
  }, []);

  function fallBack(reason: string): void {
    setRenderFailed(true);
    setFallbackReason(reason);
  }

  // 切回 3D：复位失败态并递增 attempt，让 StageBoundary 重新挂载后真正重试渲染。
  function retry3d(): void {
    setFallbackReason(null);
    setRenderFailed(false);
    setAttempt((value) => value + 1);
    onViewChange("3d");
  }

  const effective: ViewMode = webgl && !renderFailed && view === "3d" ? "3d" : "2d";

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
                {...(arrowLightColor ? { arrowLightColor } : {})}
                reducedMotion={reducedMotion}
                autoFocus={autoFocus}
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
              colorOf={liveColorOf ?? colorOf}
              live={Boolean(liveColorOf)}
              {...(labelOf ? { labelOf } : {})}
              {...(toneOf ? { toneOf } : {})}
            />
          </div>
        )}
      </div>

      <div className="stage-toolbar">
        {fallbackReason ? (
          <Text size="xs" c="orange">
            {fallbackReason}
          </Text>
        ) : null}
        {effective === "2d" && webgl && view === "3d" ? (
          <Button size="compact-xs" variant="subtle" color="gray" onClick={retry3d}>
            重试 3D
          </Button>
        ) : null}
        <SegmentedControl
          size="xs"
          value={effective}
          onChange={(value) => {
            if (value === "3d") {
              retry3d();
            } else {
              onViewChange("2d");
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
