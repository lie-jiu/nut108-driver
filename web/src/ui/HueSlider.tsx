import { Slider } from "./Slider";

export type ColorSliderKind = "hue" | "saturation" | "brightness";

interface Props {
  kind: ColorSliderKind;
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
  /** 0–255 的固件色相/饱和度，用来算饱和度与亮度轨道的渐变端点。 */
  hue?: number;
  saturation?: number;
  ariaLabel?: string;
  disabled?: boolean;
  testId?: string;
}

function hueDegrees(hue: number): number {
  return Math.round((hue / 255) * 360);
}

function trackOf(kind: ColorSliderKind, hue: number, saturation: number): string {
  if (kind === "hue") {
    return "linear-gradient(to right, #ff0000, #ffff00, #00ff00, #00ffff, #0000ff, #ff00ff, #ff0000)";
  }
  const deg = hueDegrees(hue);
  if (kind === "saturation") {
    return `linear-gradient(to right, hsl(${deg} 0% 50%), hsl(${deg} 100% 50%))`;
  }
  const sat = Math.round((saturation / 255) * 100);
  return `linear-gradient(to right, #000000, hsl(${deg} ${sat}% 50%))`;
}

/**
 * 颜色滑条：色相彩虹 / 饱和度灰→当前色相 / 亮度暗→亮，
 * 不用盲调（原来纯灰轨道只能靠猜）。
 */
export function HueSlider({
  kind,
  value,
  min,
  max,
  step = 1,
  onChange,
  hue = 0,
  saturation = 255,
  ariaLabel,
  disabled = false,
  testId,
}: Props) {
  return (
    <Slider
      value={value}
      min={min}
      max={max}
      step={step}
      onChange={onChange}
      trackBackground={trackOf(kind, hue, saturation)}
      {...(ariaLabel ? { ariaLabel } : {})}
      disabled={disabled}
      {...(testId ? { testId } : {})}
    />
  );
}
