import { useEffect } from "react";

import { useApp } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Button } from "../../ui/Button";
import { CloseIcon } from "../../ui/icons";
import { IconButton } from "../../ui/IconButton";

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

/**
 * 方向键装饰灯浮层：点方向键区右上角的方形灯打开。
 *
 * 它由键盘上的独立灯控芯片驱动，没有读回通道，只能「切到下一档」和「加亮度」
 * （等同 Fn+[ / Fn+]）。色板只改 3D 预览颜色，不写设备。
 */
export function ArrowLightPanel() {
  const capabilities = useApp((state) => state.capabilities);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const pulseArrowLight = useApp((state) => state.pulseArrowLight);
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);
  const setArrowLightColor = useWorkspace((state) => state.setArrowLightColor);
  const setArrowLightOpen = useWorkspace((state) => state.setArrowLightOpen);

  const arrowSupported = capabilities?.supports_arrow_light === true;
  const disabled = snapshot.state !== "ready" || busy !== null || !arrowSupported;

  useEffect(() => {
    function onKey(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        setArrowLightOpen(false);
      }
    }
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
    };
  }, [setArrowLightOpen]);

  return (
    <aside
      className="overlay absolute top-4 right-[var(--shell-inset)] z-[var(--z-inspector)] flex w-[272px] flex-col gap-3 p-3"
      aria-label="方向键装饰灯"
      data-testid="arrow-light-panel"
    >
      <header className="flex items-start justify-between gap-2">
        <div className="flex flex-col leading-tight">
          <span className="text-sm text-ink">方向键装饰灯</span>
          <span className="text-xs text-faint">独立灯控芯片 · 无颜色读回</span>
        </div>
        <IconButton
          label="关闭装饰灯浮层"
          size="sm"
          onClick={() => {
            setArrowLightOpen(false);
          }}
        >
          <CloseIcon size={14} />
        </IconButton>
      </header>

      {/* 选中键特写：和键帽特写同一块位置与口径 */}
      <div className="flex items-center gap-3">
        <div
          className="relative grid h-[72px] w-[72px] shrink-0 place-items-center rounded-sm border border-stroke-strong"
          style={{ background: "var(--surface-0)" }}
          aria-hidden="true"
        >
          <span
            className="absolute inset-2 rounded-xs opacity-25 blur-[6px]"
            style={{ background: arrowLightColor }}
          />
          <span
            className="relative grid h-9 w-9 place-items-center rounded-full border border-stroke-strong"
            style={{ background: "var(--panel-3)", color: arrowLightColor }}
          >
            <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
              {[-6, -3, 0, 3, 6].flatMap((dy) =>
                [-6, -3, 0, 3, 6].map((dx) =>
                  Math.hypot(dx, dy) <= 7 ? (
                    <circle key={`${dx}-${dy}`} cx={12 + dx} cy={12 + dy} r="1.1" fill="currentColor" />
                  ) : null,
                ),
              )}
            </svg>
          </span>
        </div>
        <div className="flex min-w-0 flex-col gap-0.5 text-xs">
          <span className="num text-ink-2">方向键区 · 右上角方灯</span>
          <span className="text-faint">3D 颜色仅示意，不代表真机档位</span>
          <span className="text-faint">
            {arrowSupported
              ? "点按立即生效，不写 EEPROM"
              : `当前固件${capabilities?.firmware_version ? ` ${capabilities.firmware_version.join(".")}` : ""}不支持装饰灯控制`}
          </span>
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="text-xs text-faint">预览颜色</span>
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
      </div>

      <div className="flex flex-wrap gap-1.5">
        <Button
          size="sm"
          variant="ghost"
          disabled={disabled}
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
          disabled={disabled}
          data-testid="arrow-light-brightness"
          onClick={() => {
            void pulseArrowLight("brightness");
          }}
        >
          亮度 +
        </Button>
      </div>
    </aside>
  );
}
