import { useEffect, useMemo, useRef, useState } from "react";

import { LIGHTING_RANGES, type LightingState } from "../../api/types";
import { DockRow } from "../../layout/Dock";
import { hsToCss } from "../../lib/layout";
import { useDirtyMarker } from "../../lib/useDirtyMarker";
import {
  allLightingModes,
  lightingModeFromEffect,
  lightingModeLabel,
} from "../../lib/lightingModes";
import { useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { HueSlider } from "../../ui/HueSlider";
import { Select } from "../../ui/Select";
import { Slider } from "../../ui/Slider";

const FALLBACK_LIGHTING: LightingState = {
  effect: 2,
  brightness: 127,
  speed: 51,
  color: { h: 8, s: 220 },
};

/** 灯效上下文：效果选择 + 亮度/速度/颜色，右侧唯一主 CTA「应用并保存」。 */
export function DockLighting() {
  const lighting = useApp((state) => state.lighting);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLighting = useApp((state) => state.applyLighting);
  const confirm = useConfirm((state) => state.confirm);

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

  const options = useMemo(
    () =>
      allLightingModes([lighting?.effect])
        .filter((item) => item.value.startsWith("effect:"))
        .map((item) => ({ value: item.value, label: item.label })),
    [lighting?.effect],
  );

  const activeLabel = lightingModeLabel(lightingModeFromEffect(effect));
  const deviceEffectLabel = lighting
    ? lightingModeLabel(lightingModeFromEffect(lighting.effect))
    : "—";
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
    const ok = await confirm({
      title: `写入「${activeLabel}」并保存？`,
      body: `将写入效果 ${payload.effect}、亮度 ${payload.brightness}${
        isSolid ? "" : `、速度 ${payload.speed}`
      }、颜色 H${payload.color.h} S${payload.color.s}，并写入 EEPROM（有磨损寿命，避免频繁保存）。固件会量化亮度/饱和度，读回允许 ±4 容差。`,
      confirmLabel: "写入并保存",
    });
    if (!ok) {
      return;
    }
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
    <DockRow
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <Badge tone={deviceReady ? "success" : "neutral"}>
              {deviceReady
                ? deviceEffectLabel.startsWith("设备效果")
                  ? deviceEffectLabel
                  : `设备效果 · ${deviceEffectLabel}`
                : snapshot.state === "servicing"
                  ? "设备忙碌 · 律动/写入中"
                  : "未连接 · 预览"}
            </Badge>
            <span className="text-xs text-faint">
              {deviceReady ? "写入前先关官方网页驱动" : "连接设备后才能写入"}
            </span>
          </div>
          <Button
            variant="ghost"
            size="md"
            disabled={!dirty}
            data-testid="lighting-discard"
            onClick={discard}
          >
            丢弃改动
          </Button>
          <Button
            variant="primary"
            size="lg"
            disabled={disabled || !draft}
            data-testid="lighting-apply"
            onClick={() => {
              void writeLighting();
            }}
          >
            应用并保存
          </Button>
        </>
      }
    >
      <Field label="效果" className="w-56" testId="lighting-effect">
        <Select
          value={`effect:${effect}`}
          options={options}
          ariaLabel="灯效效果"
          testId="lighting-effect-select"
          onChange={(value) => {
            touched.current = true;
            setEffect(Number(value.slice("effect:".length)));
          }}
        />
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
  );
}
