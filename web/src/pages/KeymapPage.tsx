import { Badge, Button, Text, TextInput } from "@mantine/core";
import { useCallback, useMemo, useState } from "react";

import { keycapTone } from "../lib/keycapTheme";
import { MATRIX_CELLS, shortKeyName } from "../lib/layout";
import { WEBHID_WARNING } from "../api/types";
import { KeyboardStage } from "../components/KeyboardStage";
import { PaneShell } from "../components/PaneShell";
import type { Page } from "../components/Shell";
import { findKeyByIndex, useApp, useConfirm, type KeyboardKey } from "../store/app";
import { useWorkspace } from "../store/workspace";

const IDLE_COLOR = "#2b2e35";
const IDLE_HSL: [number, number, number] = [0.58, 0.06, 0.18];

const CATEGORY_ORDER = ["special", "basic", "extended", "layer", "macro", "custom"] as const;
const CATEGORY_LABEL: Record<(typeof CATEGORY_ORDER)[number], string> = {
  special: "特殊",
  basic: "基础",
  extended: "扩展",
  layer: "层",
  macro: "宏",
  custom: "自定义",
};

interface Props {
  page: Page;
  onPage: (page: Page) => void;
}

export function KeymapPage({ page, onPage }: Props) {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLayer = useApp((state) => state.applyLayer);
  const readKeymap = useApp((state) => state.readKeymap);
  const confirm = useConfirm((state) => state.confirm);
  const viewMode = useWorkspace((state) => state.viewMode);
  const setViewMode = useWorkspace((state) => state.setViewMode);

  const [layer, setLayer] = useState(0);
  const [selected, setSelected] = useState<number | null>(null);
  const [draft, setDraft] = useState<Map<number, number>>(new Map());
  const [category, setCategory] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [hovered, setHovered] = useState<string | null>(null);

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
    for (const [cell, raw] of draft) {
      if (base[cell] !== raw) {
        count += 1;
      }
    }
    return count;
  }, [draft, base]);

  const colorOf = useCallback(
    (key: KeyboardKey): string => {
      if (key.keyIndex === selected) {
        return "#e8eef5";
      }
      return IDLE_COLOR;
    },
    [selected],
  );

  const colorOfHsl = useCallback((): [number, number, number] => IDLE_HSL, []);

  const labelOf = useCallback(
    (key: KeyboardKey): string => {
      const raw = draft.get(key.matrixCell) ?? base[key.matrixCell] ?? 0;
      const name = nameByRaw.get(raw) ?? `0x${raw.toString(16).toUpperCase()}`;
      return name === "KC_NO" ? "" : shortKeyName(name);
    },
    [draft, base, nameByRaw],
  );

  const markOf = useCallback(
    (key: KeyboardKey): boolean => {
      const raw = draft.get(key.matrixCell);
      return raw !== undefined && raw !== base[key.matrixCell];
    },
    [draft, base],
  );

  const counts = useMemo(() => {
    const map = new Map<string, number>();
    for (const entry of keycodes) {
      map.set(entry.category, (map.get(entry.category) ?? 0) + 1);
    }
    return map;
  }, [keycodes]);

  const filtered = useMemo(() => {
    const needle = query.trim().toUpperCase();
    return keycodes.filter((entry) => {
      if (category !== "all" && entry.category !== category) {
        return false;
      }
      if (!needle) {
        return true;
      }
      return (
        entry.name.toUpperCase().includes(needle) ||
        entry.raw.toString(16).toUpperCase().includes(needle)
      );
    });
  }, [keycodes, query, category]);

  const selectedKey = findKeyByIndex(layout, selected);
  const selectedCell = selectedKey?.matrixCell ?? null;
  const selectedRaw =
    selectedCell === null ? null : (draft.get(selectedCell) ?? base[selectedCell] ?? null);
  const selectedName =
    selectedRaw === null
      ? "—"
      : (nameByRaw.get(selectedRaw) ?? `0x${selectedRaw.toString(16).toUpperCase()}`);

  const disabled = snapshot.state !== "ready" || busy !== null;

  function pick(raw: number): void {
    if (selectedCell === null) {
      return;
    }
    setDraft((current) => {
      const next = new Map(current);
      next.set(selectedCell, raw);
      return next;
    });
  }

  async function apply(): Promise<void> {
    if (!keymap) {
      return;
    }
    const keys = base.map((raw, cell) => draft.get(cell) ?? raw);
    const ok = await confirm({
      title: `写入第 ${layer + 1} 层键位？`,
      body: `${WEBHID_WARNING}\n\n本次将改动 ${changed} 个键位；写入后会逐键读回比对，不一致立即报错。`,
      confirmLabel: "写入并读回",
    });
    if (!ok) {
      return;
    }
    const diffs = await applyLayer(layer, keys);
    // 写入失败已由 store 弹错误 toast，保留草稿供重试
    if (diffs !== null && diffs.length === 0) {
      setDraft(new Map());
    }
  }

  if (!layout) {
    return <Text c="dimmed">正在加载布局…</Text>;
  }

  const stage = (
    <>
      <div className="layer-control">
        <span className="layer-label">层</span>
        {Array.from({ length: layerCount }, (_, index) => (
          <button
            key={index}
            type="button"
            data-testid={`layer-tab-${index}`}
            className={index === layer ? "layer-button is-active" : "layer-button"}
            onClick={() => {
              switchLayer(index);
            }}
          >
            {index}
          </button>
        ))}
      </div>

      <div className="stage-badges">
        <span>{layout.keys.length} 键</span>
        <span>
          {layout.width.toFixed(2)} × {layout.height.toFixed(2)} U
        </span>
      </div>

      <KeyboardStage
        layout={layout}
        selected={selected}
        onSelect={setSelected}
        colorOf={colorOf}
        colorOfHsl={colorOfHsl}
        labelOf={labelOf}
        toneOf={keycapTone}
        markOf={markOf}
        view={viewMode}
        onViewChange={setViewMode}
      />

      <div className="stage-hint">
        {selected === null
          ? "点键帽选中，再用左侧键码赋值"
          : `已选中键 ${selected} · 当前 ${selectedName}`}
      </div>
    </>
  );

  const submenu = (
    <>
      <TextInput
        className="pane-search"
        size="xs"
        placeholder="搜索键码…"
        value={query}
        onChange={(event) => {
          setQuery(event.currentTarget.value);
        }}
      />
      <div className="pane-menu" role="tablist" aria-label="键码分类">
        <button
          type="button"
          className={category === "all" ? "pane-menu-item is-active" : "pane-menu-item"}
          onClick={() => {
            setCategory("all");
          }}
        >
          全部
          <span className="pane-menu-count">{keycodes.length}</span>
        </button>
        {CATEGORY_ORDER.map((key) => (
          <button
            key={key}
            type="button"
            className={category === key ? "pane-menu-item is-active" : "pane-menu-item"}
            onClick={() => {
              setCategory(key);
            }}
          >
            {CATEGORY_LABEL[key]}
            <span className="pane-menu-count">{counts.get(key) ?? 0}</span>
          </button>
        ))}
      </div>
      <div className="pane-submenu-foot">{filtered.length} 项键码</div>
    </>
  );

  return (
    <PaneShell page={page} onPage={onPage} stage={stage} submenu={submenu}>
      <div className="pane-toolbar">
        <div className="pane-toolbar-left">
          <span className="pane-title">改键 · 层 {layer}</span>
          {changed > 0 ? (
            <Badge color="orange" variant="light" data-testid="draft-count">
              {changed} 处待写入
            </Badge>
          ) : (
            <Badge color="gray" variant="light" data-testid="draft-count">
              无改动
            </Badge>
          )}
        </div>
        <div className="pane-toolbar-right">
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={draft.size === 0}
            onClick={() => {
              setDraft(new Map());
            }}
          >
            丢弃草稿
          </Button>
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={disabled}
            onClick={() => {
              void readKeymap();
            }}
          >
            重读设备
          </Button>
          <Button
            size="compact-xs"
            data-testid="apply-layer"
            disabled={disabled || changed === 0}
            onClick={() => {
              void apply();
            }}
          >
            应用本层
          </Button>
        </div>
      </div>

      <div className="inspector">
        {selected === null ? (
          <Text size="xs" c="dimmed">
            未选中键。点 3D/2D 键帽选中后，再从下面点键码；键码搜索始终可用。
          </Text>
        ) : (
          <div className="inspector-line">
            <Text size="xs">
              当前键码 <Badge variant="light">{selectedName}</Badge>
            </Text>
            <Text size="xs" c="dimmed">
              键 {selected} · 矩阵槽位 {selectedCell ?? "—"} ·{" "}
              {selectedRaw === null ? "—" : `0x${selectedRaw.toString(16).toUpperCase()}`}
            </Text>
          </div>
        )}
      </div>

      <div className="keycode-scroll">
        <div className="keycode-grid">
          {filtered.map((entry) => (
            <button
              type="button"
              key={`${entry.raw}-${entry.name}`}
              className={entry.raw === selectedRaw ? "picker-item is-active" : "picker-item"}
              disabled={disabled}
              onClick={() => {
                pick(entry.raw);
              }}
              onMouseOver={() => {
                setHovered(entry.name);
              }}
              onMouseOut={() => {
                setHovered(null);
              }}
              title={`${entry.name} · 0x${entry.raw.toString(16).toUpperCase()}`}
            >
              {entry.name}
            </button>
          ))}
          {filtered.length === 0 ? (
            <Text size="xs" c="dimmed">
              没有匹配的键码
            </Text>
          ) : null}
        </div>
      </div>

      <div className="keycode-desc">{hovered ?? ""}</div>
    </PaneShell>
  );
}
