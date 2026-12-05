import { Slider as RadixSlider } from "radix-ui";

interface Props {
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
  /** 无可见标题时必须给（否则读屏不知道在调什么）。 */
  ariaLabel?: string;
  /** 渐变轨道（色相/饱和度/亮度）；给定时不再画进度条。 */
  trackBackground?: string;
  disabled?: boolean;
  testId?: string;
  className?: string;
}

/**
 * 滑条：轨道完全自绘，渐变直接画在 track 上
 * （Mantine 的轨道底色画在 `::before` 上，渐变只能靠 CSS 覆盖，这里没有这个坑）。
 */
export function Slider({
  value,
  min,
  max,
  step = 1,
  onChange,
  ariaLabel,
  trackBackground,
  disabled = false,
  testId,
  className = "",
}: Props) {
  return (
    <RadixSlider.Root
      className={`relative flex h-6 w-full touch-none items-center select-none ${className}`}
      value={[value]}
      min={min}
      max={max}
      step={step}
      disabled={disabled}
      onValueChange={(next) => {
        const first = next[0];
        if (first !== undefined) {
          onChange(first);
        }
      }}
      {...(ariaLabel ? { "aria-label": ariaLabel } : {})}
      {...(testId ? { "data-testid": testId } : {})}
    >
      <RadixSlider.Track
        className="relative h-2 w-full grow overflow-hidden rounded-pill border border-stroke"
        {...(trackBackground ? { style: { background: trackBackground } } : {})}
      >
        {trackBackground ? null : <RadixSlider.Range className="absolute h-full bg-accent" />}
      </RadixSlider.Track>
      <RadixSlider.Thumb className="block h-4 w-4 rounded-pill border border-stroke-strong bg-ink shadow-1 transition-transform duration-[var(--dur-fast)] hover:scale-110 disabled:pointer-events-none" />
    </RadixSlider.Root>
  );
}
