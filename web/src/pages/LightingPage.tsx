import {
  Badge,
  Button,
  Divider,
  Group,
  Paper,
  Select,
  Slider,
  Stack,
  Text,
} from "@mantine/core";
import { useCallback, useEffect, useMemo, useState } from "react";

import {
  LIGHTING_EFFECTS,
  LIGHTING_RANGES,
  WEBHID_WARNING,
  type HsColor,
  type LightingState,
} from "../api/types";
import { KeyboardStage } from "../components/KeyboardStage";
import { hsToCss, hsToHsl, MATRIX_CELLS } from "../lib/layout";
import { useApp, useConfirm, type KeyboardKey } from "../store/app";

export function LightingPage() {
  const layout = useApp((state) => state.layout);
  const lighting = useApp((state) => state.lighting);
  const rgb = useApp((state) => state.rgb);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLighting = useApp((state) => state.applyLighting);
  const applyRgb = useApp((state) => state.applyRgb);
  const readRgb = useApp((state) => state.readRgb);
  const confirm = useConfirm((state) => state.confirm);

  const [draft, setDraft] = useState<LightingState | null>(null);
  const [rgbDraft, setRgbDraft] = useState<HsColor[] | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [paint, setPaint] = useState<HsColor>({ h: 0, s: 220 });

  useEffect(() => {
    setDraft(lighting);
  }, [lighting]);

  useEffect(() => {
    setRgbDraft(rgb);
  }, [rgb]);

  const disabled = snapshot.state !== "ready" || busy !== null;

  const effectOptions = useMemo(() => {
    const options = LIGHTING_EFFECTS.map((item) => ({
      value: String(item.effect),
      label: `${item.label}（${item.effect}）`,
    }));
    if (draft && !LIGHTING_EFFECTS.some((item) => item.effect === draft.effect)) {
      options.push({ value: String(draft.effect), label: `未知效果（${draft.effect}）` });
    }
    return options;
  }, [draft]);

  const colorOf = useCallback(
    (key: KeyboardKey): string => {
      const cell = rgbDraft?.[key.matrixCell];
      return cell ? hsToCss(cell) : "#2b2e35";
    },
    [rgbDraft],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      const cell = rgbDraft?.[key.matrixCell];
      return cell ? hsToHsl(cell) : [0.58, 0.05, 0.18];
    },
    [rgbDraft],
  );

  async function writeLighting(): Promise<void> {
    if (!draft) {
      return;
    }
    const ok = await confirm({
      title: "写入灯效并保存？",
      body: `${WEBHID_WARNING}\n\n将写入效果 ${draft.effect}、亮度 ${draft.brightness}、速度 ${draft.speed}、H${draft.color.h} S${draft.color.s}，并写入 EEPROM（有磨损寿命，避免频繁保存）。固件会量化亮度/饱和度，读回允许 ±4 容差。`,
      confirmLabel: "写入并保存",
    });
    if (!ok) {
      return;
    }
    await applyLighting(draft, true);
  }

  function paintKey(keyIndex: number): void {
    if (!layout) {
      return;
    }
    const key = layout.keys[keyIndex];
    if (!key) {
      return;
    }
    setRgbDraft((current) => {
      const next = current ? [...current] : new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 });
      next[key.matrixCell] = paint;
      return next;
    });
  }

  async function writeRgb(): Promise<void> {
    if (!rgbDraft) {
      return;
    }
    const ok = await confirm({
      title: "写入逐键颜色（147 格）并保存？",
      body: `${WEBHID_WARNING}\n\n将写入 RGB 记录 3 的全部 147 格并保存到 EEPROM。整记录写入约需数秒；中途失败会停在当前格，可用「配置」页的应用前备份恢复。\n\nv0.1 只写通道 3；通道 0/1/2 只读。`,
      confirmLabel: "写入 147 格",
      danger: true,
    });
    if (!ok) {
      return;
    }
    await applyRgb(rgbDraft, true);
  }

  if (!layout) {
    return <Text c="dimmed">正在加载布局…</Text>;
  }

  return (
    <div className="page lighting-page">
      <div className="lighting-controls">
        <Paper p="sm" radius="sm">
          <Stack gap="sm">
            <Group justify="space-between">
              <Text size="sm" fw={600}>
                灯效（通道 3）
              </Text>
              <Badge variant="light">{draft ? `效果 ${draft.effect}` : "未读取"}</Badge>
            </Group>
            <Select
              size="xs"
              label="效果"
              data={effectOptions}
              value={draft ? String(draft.effect) : null}
              disabled={disabled || !draft}
              onChange={(value) => {
                if (value !== null) {
                  setDraft((current) =>
                    current ? { ...current, effect: Number(value) } : current,
                  );
                }
              }}
            />
            <div>
              <Text size="xs" c="dimmed">
                亮度 {draft?.brightness ?? "—"}（官方范围 0–180，步进 36）
              </Text>
              <Slider
                size="sm"
                min={LIGHTING_RANGES.brightness.min}
                max={LIGHTING_RANGES.brightness.max}
                step={LIGHTING_RANGES.brightness.step}
                value={draft?.brightness ?? 0}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) => (current ? { ...current, brightness: value } : current));
                }}
              />
            </div>
            <div>
              <Text size="xs" c="dimmed">
                速度 {draft?.speed ?? "—"}（官方范围 51–255，步进 51）
              </Text>
              <Slider
                size="sm"
                min={LIGHTING_RANGES.speed.min}
                max={LIGHTING_RANGES.speed.max}
                step={LIGHTING_RANGES.speed.step}
                value={draft?.speed ?? 51}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) => (current ? { ...current, speed: value } : current));
                }}
              />
            </div>
            <div>
              <Group justify="space-between">
                <Text size="xs" c="dimmed">
                  色相 H {draft?.color.h ?? "—"}
                </Text>
                <div
                  className="swatch"
                  style={{
                    background: hsToCss({ h: draft?.color.h ?? 0, s: draft?.color.s ?? 0 }),
                  }}
                />
              </Group>
              <Slider
                size="sm"
                min={0}
                max={255}
                value={draft?.color.h ?? 0}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) =>
                    current ? { ...current, color: { ...current.color, h: value } } : current,
                  );
                }}
              />
            </div>
            <div>
              <Text size="xs" c="dimmed">
                饱和度 S {draft?.color.s ?? "—"}
              </Text>
              <Slider
                size="sm"
                min={0}
                max={255}
                value={draft?.color.s ?? 0}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) =>
                    current ? { ...current, color: { ...current.color, s: value } } : current,
                  );
                }}
              />
            </div>
            <Button
              size="sm"
              disabled={disabled || !draft}
              onClick={() => {
                void writeLighting();
              }}
            >
              应用并保存
            </Button>
            <Text size="xs" c="dimmed">
              滑条只改草稿；点「应用并保存」才写设备，避免高频 EEPROM 写。
            </Text>
          </Stack>
        </Paper>

        <Paper p="sm" radius="sm">
          <Stack gap="sm">
            <Group justify="space-between">
              <Text size="sm" fw={600}>
                逐键上色（记录 3）
              </Text>
              <Badge variant="light">{rgbDraft ? `${rgbDraft.length} 格` : "未读取"}</Badge>
            </Group>
            <div>
              <Group justify="space-between">
                <Text size="xs" c="dimmed">
                  色相 {paint.h}
                </Text>
                <div className="swatch" style={{ background: hsToCss(paint) }} />
              </Group>
              <Slider
                size="sm"
                min={0}
                max={255}
                value={paint.h}
                onChange={(value) => {
                  setPaint((current) => ({ ...current, h: value }));
                }}
              />
            </div>
            <div>
              <Text size="xs" c="dimmed">
                饱和度 {paint.s}
              </Text>
              <Slider
                size="sm"
                min={0}
                max={255}
                value={paint.s}
                onChange={(value) => {
                  setPaint((current) => ({ ...current, s: value }));
                }}
              />
            </div>
            <Group gap="xs">
              <Button
                size="compact-sm"
                variant="light"
                disabled={selected === null}
                onClick={() => {
                  if (selected !== null) {
                    paintKey(selected);
                  }
                }}
              >
                应用到选中键
              </Button>
              <Button
                size="compact-sm"
                variant="default"
                disabled={disabled}
                onClick={() => {
                  setRgbDraft(new Array<HsColor>(MATRIX_CELLS).fill(paint));
                }}
              >
                填充全部 147 格
              </Button>
              <Button
                size="compact-sm"
                variant="subtle"
                disabled={disabled}
                onClick={() => {
                  setRgbDraft(new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 }));
                }}
              >
                清空
              </Button>
            </Group>
            <Button
              size="sm"
              color="orange"
              disabled={disabled || !rgbDraft}
              onClick={() => {
                void writeRgb();
              }}
            >
              写入 147 格并保存
            </Button>
            <Divider />
            <Button
              size="compact-sm"
              variant="subtle"
              disabled={disabled}
              onClick={() => {
                void readRgb(3);
              }}
            >
              从设备重读记录 3
            </Button>
            <Text size="xs" c="dimmed">
              通道 0/1/2 只读：用于备份与偏移校验，不提供编辑入口。V（亮度）由全局亮度决定，逐键只能控制 H/S。
            </Text>
          </Stack>
        </Paper>
      </div>

      <div className="lighting-stage">
        <KeyboardStage
          layout={layout}
          selected={selected}
          onSelect={(keyIndex) => {
            setSelected(keyIndex);
            paintKey(keyIndex);
          }}
          colorOf={colorOf}
          colorOfHsl={colorOfHsl}
        />
      </div>
    </div>
  );
}
