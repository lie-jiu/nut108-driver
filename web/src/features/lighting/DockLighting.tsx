import { useEffect, useMemo, useRef, useState } from "react";

import { LIGHTING_RANGES, type LightingState } from "../../api/types";
import { DockRow } from "../../layout/Dock";
import { DockModeActions } from "../../layout/DockActions";
import { hsToCss } from "../../lib/layout";
import { lightingEffectGroups, lightingEffectLabel } from "../../lib/lightingModes";
import { useDirtyMarker } from "../../lib/useDirtyMarker";
import { useApp } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { HueSlider } from "../../ui/HueSlider";
import { ChevronDownIcon, ChevronRightIcon } from "../../ui/icons";
import { Popover } from "../../ui/Popover";
import { Slider } from "../../ui/Slider";

const FALLBACK_LIGHTING: LightingState = {
  effect: 2,
  brightness: 127,
  speed: 51,
  color: { h: 8, s: 220 },
};

/**
 * 灯效效果二级菜单：一级分组（单色静态 / 动态效果）展开，二级点选回填。
 *
 * 用 Popover 而不是就地展开：底栏高度固定、内容内部滚动，就地展开会顶起配置页。
 */
function EffectPicker({
  effect,
  extraEffect,
  disabled,
  onChange,
}: {
  effect: number;
  /** 设备读回但不在官方 16 项内的效果号，追加到动态组尾部。 */
  extraEffect: number | null;
  disabled: boolean;
  onChange: (effect: number) => void;
}) {
  const [open, setOpen] = useState(false);
  const [expanded, setExpanded] = useState<"static" | "dynamic" | null>(null);
  const groups = useMemo(() => lightingEffectGroups([extraEffect]), [extraEffect]);

  // 打开时默认展开当前效果所在的分组，不用先猜用户想改哪一组。
  useEffect(() => {
    if (!open) {
      return;
    }
    const current = groups.find((group) => group.items.some((item) => item.effect === effect));
    setExpanded(current?.key ?? "dynamic");
  }, [open, effect, groups]);

  return (
    <Popover
      side="top"
      align="start"
      contentClassName="w-[292px] p-2"
      open={open}
      onOpenChange={setOpen}
      trigger={
        <button
          type="button"
          className="flex h-8 w-full items-center justify-between gap-2 rounded-sm border border-stroke bg-surface-2 px-2.5 text-left text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-stroke-strong disabled:cursor-not-allowed disabled:opacity-45"
          aria-label="灯效效果"
          aria-expanded={open}
          data-testid="lighting-effect-select"
          disabled={disabled}
        >
          <span className="truncate">{lightingEffectLabel(effect)}</span>
          <ChevronDownIcon size={14} />
        </button>
      }
    >
      <div className="flex flex-col gap-1" data-testid="lighting-effect-menu">
        {groups.map((group) => {
          const isOpen = expanded === group.key;
          return (
            <div key={group.key} className="flex flex-col">
              <button
                type="button"
                aria-expanded={isOpen}
                data-testid={`lighting-group-${group.key}`}
                className="flex h-8 items-center justify-between gap-2 rounded-xs px-2 text-left text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:bg-surface-3"
                onClick={() => {
                  setExpanded(isOpen ? null : group.key);
                }}
              >
                <span>{group.label}</span>
                <span className="flex items-center gap-1 text-xs text-faint">
                  {group.items.length}
                  {isOpen ? <ChevronDownIcon size={12} /> : <ChevronRightIcon size={12} />}
                </span>
              </button>
              {isOpen ? (
                <div className="mb-1 grid grid-cols-2 gap-1" role="listbox" aria-label={group.label}>
                  {group.items.map((item) => (
                    <button
                      key={item.effect}
                      type="button"
                      role="option"
                      aria-selected={item.effect === effect}
                      data-testid={`lighting-effect-${item.effect}`}
                      className={`truncate rounded-xs border px-2 py-1 text-left text-xs transition-colors duration-[var(--dur-fast)] ${
                        item.effect === effect
                          ? "border-accent bg-accent-soft text-accent"
                          : "border-stroke bg-surface-2 text-ink hover:border-stroke-strong"
                      }`}
                      onClick={() => {
                        onChange(item.effect);
                        setOpen(false);
                      }}
                    >
                      {item.label}
                    </button>
                  ))}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </Popover>
  );
}

/** 灯效上下文：效果选择 + 亮度/速度/颜色，右侧唯一主 CTA「应用并保存」。 */
export function DockLighting() {
  const lighting = useApp((state) => state.lighting);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLighting = useApp((state) => state.applyLighting);

  const effect = useWorkspace((state) => state.effect);
  const effectForced = useWorkspace((state) => state.effectForced);
  const setEffect = useWorkspace((state) => state.setEffect);

  const [draft, setDraft] = useState<LightingState | null>(lighting);
  /** 用户动过效果/参数后不再被设备读回覆盖。 */
  const touched = useRef(false);

  const deviceReady = snapshot.state === "ready";
  const disabled = !deviceReady || busy !== null;
  const isSolid = effect === 2;

  useEffect(() => {
    setDraft(lighting);
    if (lighting && !touched.current && !effectForced) {
      setEffect(lighting.effect);
    }
  }, [lighting, setEffect, effectForced]);

  const deviceEffectLabel = lighting ? lightingEffectLabel(lighting.effect) : "—";
  const dirty =
    lighting !== null &&
    draft !== null &&
    (draft.brightness !== lighting.brightness ||
      draft.speed !== lighting.speed ||
      draft.color.h !== lighting.color.h ||
      draft.color.s !== lighting.color.s ||
      effect !== lighting.effect);

  // 草稿是组件局部 state，切走即丢：卸载时把脏点一并清掉。
  useDirtyMarker("lighting", dirty, false);

  async function writeLighting(): Promise<void> {
    if (!draft) {
      return;
    }
    const payload: LightingState = { ...draft, effect };
    await applyLighting(payload, true);
  }

  function discard(): void {
    touched.current = false;
    setDraft(lighting);
    if (lighting) {
      setEffect(lighting.effect);
    }
  }

  return (
    <>
      <DockModeActions show={dirty}>
        <Badge tone={deviceReady ? "success" : "neutral"}>
          {deviceReady ? deviceEffectLabel : snapshot.state === "servicing" ? "设备忙碌" : "未连接"}
        </Badge>
        <Button
          variant="ghost"
          size="sm"
          disabled={!dirty}
          data-testid="lighting-discard"
          onClick={discard}
        >
          丢弃改动
        </Button>
        <Button
          variant="primary"
          size="sm"
          disabled={disabled || !draft}
          data-testid="lighting-apply"
          onClick={() => {
            void writeLighting();
          }}
        >
          应用并保存
        </Button>
      </DockModeActions>
      <DockRow>
      <Field label="效果" className="w-56" testId="lighting-effect">
        <EffectPicker
          effect={effect}
          extraEffect={lighting?.effect ?? null}
          disabled={disabled}
          onChange={(next) => {
            touched.current = true;
            setEffect(next);
          }}
        />
        <span className="text-xs text-faint">设备当前：{deviceEffectLabel}</span>
      </Field>

      <Field
        label="亮度"
        value={draft?.brightness ?? "—"}
        help="固件会量化亮度，读回允许 ±4 容差；保存到 EEPROM 有磨损寿命，别频繁写。"
        className="w-56"
        testId="lighting-brightness"
      >
        <Slider
          value={draft?.brightness ?? 0}
          min={LIGHTING_RANGES.brightness.min}
          max={LIGHTING_RANGES.brightness.max}
          step={LIGHTING_RANGES.brightness.step}
          ariaLabel="亮度"
          disabled={disabled || !draft}
          testId="lighting-brightness-slider"
          onChange={(value) => {
            touched.current = true;
            setDraft((current) => (current ? { ...current, brightness: value } : current));
          }}
        />
      </Field>

      {isSolid ? null : (
        <Field
          label="速度"
          value={draft?.speed ?? "—"}
          help="速度只对动态效果有效；单色常亮没有速度项。"
          className="w-56"
          testId="lighting-speed"
        >
          <Slider
            value={draft?.speed ?? 51}
            min={LIGHTING_RANGES.speed.min}
            max={LIGHTING_RANGES.speed.max}
            step={LIGHTING_RANGES.speed.step}
            ariaLabel="速度"
            disabled={disabled || !draft}
            testId="lighting-speed-slider"
            onChange={(value) => {
              touched.current = true;
              setDraft((current) => (current ? { ...current, speed: value } : current));
            }}
          />
        </Field>
      )}

      <Field label="颜色" className="w-64" testId="lighting-color">
        <div className="flex items-center gap-2">
          <span
            className="h-5 w-5 shrink-0 rounded-xs border border-stroke-strong"
            style={{ background: hsToCss(draft?.color ?? FALLBACK_LIGHTING.color) }}
            aria-hidden="true"
          />
          <span className="num text-xs text-ink-2">
            H {draft?.color.h ?? "—"} · S {draft?.color.s ?? "—"}
          </span>
        </div>
        <HueSlider
          kind="hue"
          value={draft?.color.h ?? 0}
          min={0}
          max={255}
          step={1}
          ariaLabel="色相"
          disabled={disabled || !draft}
          testId="lighting-hue"
          onChange={(value) => {
            touched.current = true;
            setDraft((current) =>
              current ? { ...current, color: { ...current.color, h: value } } : current,
            );
          }}
        />
        <HueSlider
          kind="saturation"
          value={draft?.color.s ?? 0}
          min={0}
          max={255}
          step={1}
          hue={draft?.color.h ?? 0}
          ariaLabel="饱和度"
          disabled={disabled || !draft}
          testId="lighting-saturation"
          onChange={(value) => {
            touched.current = true;
            setDraft((current) =>
              current ? { ...current, color: { ...current.color, s: value } } : current,
            );
          }}
        />
      </Field>
    </DockRow>
    </>
  );
}
