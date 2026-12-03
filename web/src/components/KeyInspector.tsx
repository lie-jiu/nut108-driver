import { Badge, Button, Text, TextInput } from "@mantine/core";
import { useCallback, useMemo, useState } from "react";

import { MATRIX_CELLS } from "../lib/layout";
import { findKeyByIndex, useApp, useConfirm } from "../store/app";
import { useWorkspace } from "../store/workspace";

const CATEGORY_ORDER = ["special", "basic", "extended", "layer", "macro", "custom"] as const;
const CATEGORY_LABEL: Record<(typeof CATEGORY_ORDER)[number], string> = {
  special: "特殊",
  basic: "基础",
  extended: "扩展",
  layer: "层",
  macro: "宏",
  custom: "自定义",
};

function codeLabel(raw: number | null): string {
  return raw === null ? "—" : `0x${raw.toString(16).toUpperCase().padStart(2, "0")}`;
}

/**
 * 选中键后的就地改键面板。相机由 3D 场景负责拉近，这里只负责
 * 「当前功能 / 默认键码 / 功能列表 / 写回」。
 */
export function KeyInspector() {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLayer = useApp((state) => state.applyLayer);
  const readKeymap = useApp((state) => state.readKeymap);
  const confirm = useConfirm((state) => state.confirm);

  const selected = useWorkspace((state) => state.selectedKey);
  const setSelected = useWorkspace((state) => state.setSelectedKey);

  const [layer, setLayer] = useState(0);
  const [draft, setDraft] = useState<Map<number, number>>(new Map());
  const [category, setCategory] = useState<string>("all");
  const [query, setQuery] = useState("");

  const cells = keymap ? keymap.rows * keymap.cols : MATRIX_CELLS;
  const layerCount = keymap?.layers ?? 5;

  const base = useMemo(() => {
    if (!keymap) {
      return [] as number[];
    }
    const start = layer * cells;
    return keymap.keycodes.slice(start, start + cells);
  }, [keymap, layer, cells]);

  const defaultLayer = useMemo(() => {
    if (!keymap) {
      return [] as number[];
    }
    return keymap.keycodes.slice(0, cells);
  }, [keymap, cells]);

  const nameByRaw = useMemo(
    () => new Map(keycodes.map((entry) => [entry.raw, entry.name])),
    [keycodes],
  );

  const nameOf = useCallback(
    (raw: number | null): string => {
      if (raw === null) {
        return "—";
      }
      return nameByRaw.get(raw) ?? codeLabel(raw);
    },
    [nameByRaw],
  );

  const changed = useMemo(() => {
    let count = 0;
    for (const [cell, raw] of draft) {
      if (base[cell] !== raw) {
        count += 1;
      }
    }
    return count;
  }, [draft, base]);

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
  const cell = selectedKey?.matrixCell ?? null;
  const currentRaw = cell === null ? null : (draft.get(cell) ?? base[cell] ?? null);
  const defaultRaw = cell === null ? null : (defaultLayer[cell] ?? null);
  const currentName = nameOf(currentRaw);
  const defaultName = nameOf(defaultRaw);
  const disabled = snapshot.state !== "ready" || busy !== null;

  function pick(raw: number): void {
    if (cell === null) {
      return;
    }
    setDraft((current) => {
      const next = new Map(current);
      next.set(cell, raw);
      return next;
    });
  }

  function restoreDefault(): void {
    if (cell === null || defaultRaw === null) {
      return;
    }
    setDraft((current) => {
      const next = new Map(current);
      if (defaultRaw === base[cell]) {
        next.delete(cell);
      } else {
        next.set(cell, defaultRaw);
      }
      return next;
    });
  }

  async function apply(): Promise<void> {
    if (!keymap) {
      return;
    }
    const keys = base.map((raw, index) => draft.get(index) ?? raw);
    const ok = await confirm({
      title: `写入第 ${layer} 层键位？`,
      body: `本次将改动 ${changed} 个键位；写入后会逐键读回比对，不一致立即报错。`,
      confirmLabel: "写入并读回",
    });
    if (!ok) {
      return;
    }
    const diffs = await applyLayer(layer, keys);
    if (diffs !== null && diffs.length === 0) {
      setDraft(new Map());
    }
  }

  function switchLayer(next: number): void {
    setLayer(next);
    setDraft(new Map());
  }

  return (
    <aside
      className={selectedKey ? "key-inspector is-open" : "key-inspector"}
      aria-hidden={!selectedKey}
      inert={!selectedKey}
      data-testid="key-inspector"
    >
      <div className="ki-head">
        <div>
          <div className="ki-eyebrow">按键功能</div>
          <div className="ki-title">
            {selectedKey
              ? currentName === "—"
                ? `键位 ${selectedKey.keyIndex}`
                : currentName.replace(/^KC_/, "")
              : "未选中"}
            {selectedKey ? (
              <span className="ki-sub">
                键位 {selectedKey.keyIndex} · 第 {layer} 层
                {` · 矩阵 ${selectedKey.matrixCell}`}
              </span>
            ) : null}
          </div>
        </div>
        <button
          type="button"
          className="icon-button"
          aria-label="关闭按键面板"
          onClick={() => {
            setSelected(null);
          }}
        >
          ×
        </button>
      </div>

      <div className="ki-scroll">
        <div className="ki-section">
          <div className="ki-section-head">
            <span>当前功能</span>
            <Badge color="gray" variant="light" data-testid="draft-count">
              {changed > 0 ? `${changed} 处待写入` : "无改动"}
            </Badge>
          </div>
          <div className="ki-current">
            <span className="ki-current-name">{currentName}</span>
            <span className="ki-code">{codeLabel(currentRaw)}</span>
          </div>
          <div className="ki-default" data-testid="default-keycode">
            <span>
              默认键码 <small>（第 0 层）</small> <b>{defaultName}</b>
            </span>
            <span className="ki-code">{codeLabel(defaultRaw)}</span>
            <Button
              size="compact-xs"
              variant="subtle"
              color="gray"
              disabled={disabled || defaultRaw === null || currentRaw === defaultRaw}
              onClick={restoreDefault}
            >
              恢复默认
            </Button>
          </div>
        </div>

        <div className="ki-section">
          <div className="ki-section-head">
            <span>编辑层</span>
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
          </div>
          <div className="ki-layers" role="tablist" aria-label="键位层">
            {Array.from({ length: layerCount }, (_, index) => (
              <button
                key={index}
                type="button"
                role="tab"
                data-testid={`layer-tab-${index}`}
                aria-selected={index === layer}
                aria-label={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
                title={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
                className={index === layer ? "ki-layer is-active" : "ki-layer"}
                onClick={() => {
                  switchLayer(index);
                }}
              >
                {index}
              </button>
            ))}
          </div>
        </div>

        <div className="ki-section ki-list-section">
          <div className="ki-section-head">
            <span>功能列表</span>
            <span className="ki-muted">{filtered.length} 项</span>
          </div>
          {!keymap ? (
            <Text size="xs" c="dimmed">
              还没有读到设备键位。连接键盘后，这里会列出全部键码；默认键码来自第 0 层。
            </Text>
          ) : (
            <>
              <TextInput
                className="ki-search"
                size="xs"
                placeholder="搜索键码或 0x 值…"
                value={query}
                onChange={(event) => {
                  setQuery(event.currentTarget.value);
                }}
              />
              <div className="ki-categories">
                <button
                  type="button"
                  className={category === "all" ? "ki-category is-active" : "ki-category"}
                  onClick={() => {
                    setCategory("all");
                  }}
                >
                  全部
                  <span>{keycodes.length}</span>
                </button>
                {CATEGORY_ORDER.map((key) => (
                  <button
                    key={key}
                    type="button"
                    className={category === key ? "ki-category is-active" : "ki-category"}
                    onClick={() => {
                      setCategory(key);
                    }}
                  >
                    {CATEGORY_LABEL[key]}
                    <span>{counts.get(key) ?? 0}</span>
                  </button>
                ))}
              </div>
              <div className="ki-grid">
                {filtered.map((entry) => (
                  <button
                    type="button"
                    key={`${entry.raw}-${entry.name}`}
                    className={entry.raw === currentRaw ? "ki-item is-active" : "ki-item"}
                    disabled={disabled}
                    title={`${entry.name} · ${codeLabel(entry.raw)}`}
                    onClick={() => {
                      pick(entry.raw);
                    }}
                  >
                    <span>{entry.name}</span>
                    <span className="ki-code">{codeLabel(entry.raw)}</span>
                  </button>
                ))}
                {filtered.length === 0 ? (
                  <Text size="xs" c="dimmed">
                    没有匹配的键码
                  </Text>
                ) : null}
              </div>
            </>
          )}
        </div>
      </div>

      <div className="ki-foot">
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
          size="compact-sm"
          data-testid="apply-layer"
          disabled={disabled || changed === 0}
          onClick={() => {
            void apply();
          }}
        >
          应用本层
        </Button>
      </div>
    </aside>
  );
}
