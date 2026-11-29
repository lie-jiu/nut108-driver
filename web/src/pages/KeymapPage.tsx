import { Badge, Button, Group, Paper, Stack, Tabs, Text } from "@mantine/core";
import { useCallback, useMemo, useState } from "react";

import { MATRIX_CELLS, shortKeyName } from "../lib/layout";
import { WEBHID_WARNING } from "../api/types";
import { KeyboardStage } from "../components/KeyboardStage";
import { KeycodePicker } from "../components/KeycodePicker";
import { useApp, useConfirm, type KeyboardKey } from "../store/app";

const IDLE_COLOR = "#2b2e35";
const IDLE_HSL: [number, number, number] = [0.58, 0.06, 0.18];
const DRAFT_COLOR = "#d9822b";
const DRAFT_HSL: [number, number, number] = [0.08, 0.75, 0.52];
const SELECTED_COLOR = "#e8eef5";
const SELECTED_HSL: [number, number, number] = [0, 0, 0.95];

export function KeymapPage() {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLayer = useApp((state) => state.applyLayer);
  const readKeymap = useApp((state) => state.readKeymap);
  const confirm = useConfirm((state) => state.confirm);

  const [layer, setLayer] = useState(0);
  const [selected, setSelected] = useState<number | null>(null);
  const [draft, setDraft] = useState<Map<number, number>>(new Map());

  const cells = keymap ? keymap.rows * keymap.cols : MATRIX_CELLS;
  const layerCount = keymap?.layers ?? 5;

  const base = useMemo(() => {
    if (!keymap) {
      return [] as number[];
    }
    const start = layer * cells;
    return keymap.keycodes.slice(start, start + cells);
  }, [keymap, layer, cells]);

  const nameByRaw = useMemo(
    () => new Map(keycodes.map((entry) => [entry.raw, entry.name])),
    [keycodes],
  );

  function switchLayer(next: number): void {
    setLayer(next);
    setDraft(new Map());
    setSelected(null);
  }

  const changed = useMemo(() => {
    let count = 0;
    for (const [index, raw] of draft) {
      if (base[index] !== raw) {
        count += 1;
      }
    }
    return count;
  }, [draft, base]);

  const colorOf = useCallback(
    (key: KeyboardKey): string => {
      if (key.keyIndex === selected) {
        return SELECTED_COLOR;
      }
      if (draft.has(key.keyIndex)) {
        return DRAFT_COLOR;
      }
      return IDLE_COLOR;
    },
    [selected, draft],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      if (key.keyIndex === selected) {
        return SELECTED_HSL;
      }
      if (draft.has(key.keyIndex)) {
        return DRAFT_HSL;
      }
      return IDLE_HSL;
    },
    [selected, draft],
  );

  const labelOf = useCallback(
    (key: KeyboardKey): string => {
      const raw = draft.get(key.keyIndex) ?? base[key.keyIndex] ?? 0;
      const name = nameByRaw.get(raw) ?? `0x${raw.toString(16).toUpperCase()}`;
      return shortKeyName(name);
    },
    [draft, base, nameByRaw],
  );

  const selectedRaw =
    selected === null ? null : (draft.get(selected) ?? base[selected] ?? null);

  const disabled = snapshot.state !== "ready" || busy !== null;

  async function apply(): Promise<void> {
    if (!keymap) {
      return;
    }
    const keys = base.map((raw, index) => draft.get(index) ?? raw);
    const ok = await confirm({
      title: `写入第 ${layer + 1} 层键位？`,
      body: `${WEBHID_WARNING}\n\n本次将改动 ${changed} 个键位；写入后会逐键读回比对，不一致立即报错。`,
      confirmLabel: "写入并读回",
    });
    if (!ok) {
      return;
    }
    const diffs = await applyLayer(layer, keys);
    if (diffs.length === 0) {
      setDraft(new Map());
    }
  }

  if (!layout) {
    return <Text c="dimmed">正在加载布局…</Text>;
  }

  return (
    <div className="page">
      <Group justify="space-between" mb="sm">
        <Tabs
          value={String(layer)}
          onChange={(value) => {
            switchLayer(Number(value ?? 0));
          }}
        >
          <Tabs.List>
            {Array.from({ length: layerCount }, (_, index) => (
              <Tabs.Tab key={index} value={String(index)} data-testid={`layer-tab-${index}`}>
                层 {index + 1}
              </Tabs.Tab>
            ))}
          </Tabs.List>
        </Tabs>
        <Group gap="xs">
          {changed > 0 ? (
            <Badge color="orange" variant="light" data-testid="draft-count">
              {changed} 处待写入
            </Badge>
          ) : (
            <Badge color="gray" variant="light" data-testid="draft-count">
              无改动
            </Badge>
          )}
          <Button
            size="xs"
            variant="default"
            disabled={draft.size === 0}
            onClick={() => {
              setDraft(new Map());
            }}
          >
            丢弃草稿
          </Button>
          <Button
            size="xs"
            variant="subtle"
            disabled={disabled}
            onClick={() => {
              void readKeymap();
            }}
          >
            重读设备
          </Button>
          <Button
            size="xs"
            data-testid="apply-layer"
            disabled={disabled || changed === 0}
            onClick={() => {
              void apply();
            }}
          >
            应用本层
          </Button>
        </Group>
      </Group>

      <div className="keymap-body">
        <div className="keymap-stage">
          <KeyboardStage
            layout={layout}
            selected={selected}
            onSelect={setSelected}
            colorOf={colorOf}
            colorOfHsl={colorOfHsl}
            labelOf={labelOf}
          />
        </div>

        <Paper className="inspector" p="sm" radius="sm">
          {selected === null ? (
            <Stack gap={6}>
              <Text size="sm">未选中键</Text>
              <Text size="xs" c="dimmed">
                点 3D/2D 键帽选中，或用下方键码搜索直接赋值。层切换在画布上方。
              </Text>
              {keymap ? null : (
                <Text size="xs" c="orange">
                  设备键位还没读到：确认已连接后点「重读设备」。
                </Text>
              )}
            </Stack>
          ) : (
            <KeycodePicker
              keycodes={keycodes}
              value={selectedRaw}
              disabled={disabled}
              onPick={(raw) => {
                setDraft((current) => {
                  const next = new Map(current);
                  next.set(selected, raw);
                  return next;
                });
              }}
            />
          )}
          {selected !== null ? (
            <Text size="xs" c="dimmed" mt={6}>
              键 {selected} · 矩阵槽位 {layout.keys[selected]?.matrixCell ?? "—"} · 当前{" "}
              {selectedRaw === null
                ? "—"
                : (nameByRaw.get(selectedRaw) ?? `0x${selectedRaw.toString(16).toUpperCase()}`)}
            </Text>
          ) : null}
        </Paper>
      </div>
    </div>
  );
}
