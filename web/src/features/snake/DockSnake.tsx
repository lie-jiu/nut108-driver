import { useEffect, useState } from "react";

import { SNAKE_DEFAULTS, SNAKE_RANGES } from "../../api/types";
import { DockRow } from "../../layout/Dock";
import { useApp, useConfirm } from "../../store/app";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { HueSlider } from "../../ui/HueSlider";
import { Slider } from "../../ui/Slider";

const STORAGE_KEY = "nut108.snake.v1";

interface SnakeParams {
  fps: number;
  hue: number;
  saturation: number;
}

function inRange(value: unknown, min: number, max: number): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

function loadParams(): SnakeParams {
  try {
    const raw = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? "null") as
      | Partial<SnakeParams>
      | null;
    return {
      fps: inRange(raw?.fps, SNAKE_RANGES.fps.min, SNAKE_RANGES.fps.max)
        ? raw.fps
        : SNAKE_DEFAULTS.fps,
      hue: inRange(raw?.hue, SNAKE_RANGES.hue.min, SNAKE_RANGES.hue.max)
        ? raw.hue
        : SNAKE_DEFAULTS.hue,
      saturation: inRange(
        raw?.saturation,
        SNAKE_RANGES.saturation.min,
        SNAKE_RANGES.saturation.max,
      )
        ? raw.saturation
        : SNAKE_DEFAULTS.saturation,
    };
  } catch {
    return { ...SNAKE_DEFAULTS };
  }
}

/**
 * 贪吃蛇上下文：主机侧 AI 自动玩，全量 130 灯推流。
 *
 * 参数不写设备、也不进 settings.json：只在本次启动时读取，存在 localStorage 里
 * 方便下次打开同一组颜色。运行中改参数不会生效，需要先停止再启动。
 */
export function DockSnake() {
  const snake = useApp((state) => state.snake);
  const snapshot = useApp((state) => state.snapshot);
  const capabilities = useApp((state) => state.capabilities);
  const busy = useApp((state) => state.busy);
  const setSnake = useApp((state) => state.setSnake);
  const setRhythm = useApp((state) => state.setRhythm);
  const confirm = useConfirm((state) => state.confirm);

  const [params, setParams] = useState<SnakeParams>(loadParams);

  useEffect(() => {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(params));
    } catch {
      // 存储不可用时只影响下次默认值
    }
  }, [params]);

  const deviceReady = snapshot.state === "ready";
  const streamReady = capabilities?.firmware_kind === "signal-rgb";
  const running = snake.running;
  const disabled = busy !== null || !deviceReady || !streamReady;
  const stepMs = Math.round(1000 / params.fps);

  async function toggle(on: boolean): Promise<void> {
    if (!on) {
      await setSnake(false);
      return;
    }
    const ok = await confirm({
      title: "启动贪吃蛇灯效？",
      body: "AI 会在键位上自动玩贪吃蛇，按全量 130 灯推流。启动后键盘灯由主机接管；若音乐律动正在运行会先停止。停止或退出应用会发送 0x26 把灯光交还固件。",
      confirmLabel: "启动贪吃蛇",
    });
    if (!ok) {
      return;
    }
    if (useApp.getState().rhythm.running) {
      await setRhythm(false);
    }
    await setSnake(true, params);
  }

  function change(patch: Partial<SnakeParams>): void {
    setParams((current) => ({ ...current, ...patch }));
  }

  return (
    <DockRow
      center
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <Badge tone={running ? "success" : "neutral"}>
              {running ? "运行中" : "已停止"}
            </Badge>
            <span className="text-xs text-faint">
              {streamReady ? "全量 130 灯 · 上限 10 fps" : "需要 SignalRGB 固件（69.x）"}
            </span>
          </div>
          <Button
            variant="primary"
            size="lg"
            disabled={running ? busy !== null : disabled}
            data-testid="snake-toggle"
            onClick={() => {
              void toggle(!running);
            }}
          >
            {running ? "停止贪吃蛇" : "启动贪吃蛇"}
          </Button>
        </>
      }
    >
      <div className="flex w-60 shrink-0 flex-col gap-2" data-testid="snake-live">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs text-ink-2">实时状态</span>
          <Badge tone={running ? "success" : "neutral"}>
            {running ? `${snake.length} 节` : "待启动"}
          </Badge>
        </div>
        <div className="num text-xs text-ink-2" data-testid="snake-stats">
          {snake.error
            ? snake.error
            : running
              ? `${snake.fps.toFixed(1)} fps · 累计 ${snake.frames_total.toLocaleString("zh-CN")} 帧`
              : "启动后由主机侧 AI 自动玩；上方键盘会实时同步显示。"}
        </div>
      </div>

      <Field
        label="速度"
        className="w-56"
        testId="snake-speed"
        dense
        help="一步走一颗键。参数在启动时读取；运行中修改请先停止再启动。"
      >
        <Slider
          value={params.fps}
          {...SNAKE_RANGES.fps}
          ariaLabel="贪吃蛇速度"
          testId="snake-fps"
          onChange={(value) => {
            change({ fps: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">速度</span>
          <span className="num text-ink-2">
            {params.fps} fps · 一步 {stepMs} ms
          </span>
        </span>
      </Field>

      <Field
        label="颜色"
        className="w-64"
        testId="snake-color"
        dense
        help="蛇头更亮、身体按长度渐暗；食物固定红色。启动时读取。"
      >
        <HueSlider
          kind="hue"
          value={params.hue}
          min={SNAKE_RANGES.hue.min}
          max={SNAKE_RANGES.hue.max}
          step={SNAKE_RANGES.hue.step}
          ariaLabel="蛇身色相"
          testId="snake-hue"
          onChange={(value) => {
            change({ hue: value });
          }}
        />
        <HueSlider
          kind="saturation"
          value={params.saturation}
          min={SNAKE_RANGES.saturation.min}
          max={SNAKE_RANGES.saturation.max}
          step={SNAKE_RANGES.saturation.step}
          hue={params.hue}
          ariaLabel="蛇身饱和度"
          testId="snake-saturation"
          onChange={(value) => {
            change({ saturation: value });
          }}
        />
        <span className="num text-xs text-ink-2">
          H {params.hue} · S {params.saturation}
        </span>
      </Field>
    </DockRow>
  );
}
