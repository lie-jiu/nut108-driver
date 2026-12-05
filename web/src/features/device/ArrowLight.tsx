import { useApp } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";

/** 装饰灯预览色：硬件无读回，纯本地示意，绝不写设备。 */
const ARROW_LIGHT_SWATCHES = [
  { value: "#3ad9ef", label: "青（默认）" },
  { value: "#ff4d4f", label: "红" },
  { value: "#3ddc84", label: "绿" },
  { value: "#4a7dff", label: "蓝" },
  { value: "#c04bff", label: "紫" },
  { value: "#ffffff", label: "白" },
  { value: "#000000", label: "关" },
] as const;

interface Props {
  disabled: boolean;
}

/**
 * 方向键装饰灯：由键盘上的独立灯控芯片驱动，没有读回通道，
 * 只能「切到下一档」和「加亮度」（等同 Fn+[ / Fn+]）。色板只改 3D 预览颜色。
 */
export function ArrowLight({ disabled }: Props) {
  const capabilities = useApp((state) => state.capabilities);
  const pulseArrowLight = useApp((state) => state.pulseArrowLight);
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);
  const setArrowLightColor = useWorkspace((state) => state.setArrowLightColor);

  const arrowSupported = capabilities?.supports_arrow_light === true;

  return (
    <Field
      label="方向键装饰灯"
      className="w-64"
      testId="arrow-light"
      hint={
        arrowSupported
          ? "点按立即生效，不写 EEPROM。色板只改 3D 预览颜色（仅示意，不写设备）。"
          : `当前固件${capabilities?.firmware_version ? ` ${capabilities.firmware_version.join(".")}` : ""}不支持装饰灯控制，刷 69.0.3 及以上版本后可用。`
      }
    >
      <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="装饰灯预览颜色">
        {ARROW_LIGHT_SWATCHES.map((swatch) => (
          <button
            key={swatch.value}
            type="button"
            title={swatch.label}
            aria-label={`装饰灯预览色：${swatch.label}`}
            aria-pressed={arrowLightColor === swatch.value}
            data-testid={`arrow-swatch-${swatch.value.slice(1)}`}
            className={`h-6 w-6 rounded-xs border transition-transform duration-[var(--dur-fast)] hover:scale-110 ${
              arrowLightColor === swatch.value
                ? "border-ink shadow-[0_0_0_2px_var(--selection)]"
                : "border-stroke-strong"
            }`}
            style={{ background: swatch.value }}
            onClick={() => {
              setArrowLightColor(swatch.value);
            }}
          />
        ))}
      </div>
      <div className="flex flex-wrap gap-1.5">
        <Button
          size="sm"
          variant="ghost"
          disabled={disabled || !arrowSupported}
          data-testid="arrow-light-mode"
          onClick={() => {
            void pulseArrowLight("mode");
          }}
        >
          切到下一档
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={disabled || !arrowSupported}
          data-testid="arrow-light-brightness"
          onClick={() => {
            void pulseArrowLight("brightness");
          }}
        >
          亮度 +
        </Button>
      </div>
    </Field>
  );
}
