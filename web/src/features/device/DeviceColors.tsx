import { useApp } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { Slider } from "../../ui/Slider";
import { Switch } from "../../ui/Switch";

interface Props {
  disabled: boolean;
  rhythmRunning: boolean;
}

/**
 * 设备当前灯色（`0x2D`，只读）：读取 130 颗逻辑灯 + 实时预览开关 + 显示增益。
 * 全部只读，不写设备、不进方案；律动推流中禁用（15 包查询会拉出明显空档）。
 */
export function DeviceColors({ disabled, rhythmRunning }: Props) {
  const deviceColors = useApp((state) => state.deviceColors);
  const deviceStatus = useApp((state) => state.deviceStatus);
  const ledPreview = useApp((state) => state.ledPreview);
  const setLedPreview = useApp((state) => state.setLedPreview);
  const readDeviceColors = useApp((state) => state.readDeviceColors);
  const capabilities = useApp((state) => state.capabilities);
  const previewGain = useWorkspace((state) => state.previewGain);
  const setPreviewGain = useWorkspace((state) => state.setPreviewGain);

  const readbackSupported = capabilities?.supports_led_readback === true;

  return (
    <Field
      label="设备当前灯色"
      className="w-72"
      testId="device-colors"
      hint={
        rhythmRunning
          ? "律动运行中不能读，先停止律动"
          : readbackSupported
            ? "只读预览，不写设备；覆盖 109 颗按键灯 + 21 个灯条锚点"
            : "需要固件 69.1.0+"
      }
      value={
        <Button
          size="sm"
          variant="ghost"
          disabled={disabled || !readbackSupported || rhythmRunning}
          data-testid="read-device-colors"
          onClick={() => {
            void readDeviceColors();
          }}
        >
          读取灯色
        </Button>
      }
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex flex-col">
          <span className="text-sm text-ink-2">实时预览</span>
          <span className="text-xs text-faint">
            {deviceStatus?.transport === "wireless"
              ? "2.4G 约 1 Hz，可能有顿挫"
              : "USB 约 30 Hz；律动时自动让路"}
          </span>
        </div>
        <Switch
          checked={ledPreview}
          onChange={(checked) => {
            void setLedPreview(checked);
          }}
          label="实时灯效预览"
          showLabel={false}
          disabled={disabled || !readbackSupported || rhythmRunning}
          testId="led-preview-switch"
        />
      </div>

      <Slider
        value={previewGain}
        min={1}
        max={4}
        step={0.5}
        ariaLabel="预览增益"
        testId="preview-gain"
        onChange={setPreviewGain}
      />
      <span className="num text-xs text-faint">
        预览增益（仅显示） {previewGain.toFixed(1)}× · 暗色灯效下预览会偏暗，只影响显示，不写设备
      </span>

      {deviceColors ? (
        <div
          className="grid grid-cols-[repeat(26,minmax(0,1fr))] gap-px rounded-xs border border-stroke bg-surface-0 p-px"
          data-testid="device-color-strip"
          aria-label="设备当前灯色"
        >
          {deviceColors.map((color, index) => (
            <span
              key={index}
              className="aspect-square"
              title={`灯 ${index}: rgb(${color[0]}, ${color[1]}, ${color[2]})`}
              style={{ background: `rgb(${color[0]}, ${color[1]}, ${color[2]})` }}
            />
          ))}
        </div>
      ) : (
        <span className="text-xs text-faint">读取后显示 130 颗逻辑灯的当前颜色</span>
      )}
    </Field>
  );
}
