import { useCallback, useMemo, useState } from "react";

import { MATRIX_CELLS } from "../../lib/layout";
import { findKeyByIndex, useApp } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { IconButton } from "../../ui/IconButton";
import { ScrollArea } from "../../ui/ScrollArea";
import { SearchInput } from "../../ui/SearchInput";
import { CloseIcon } from "../../ui/icons";
import { useRemapDraft, useRemapChanged } from "./remapDraft";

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
 * 选中键后的右侧面板（320px）：当前功能 / 默认键码 / 功能列表。
 * 层选择、草稿计数与「应用本层」在底部配置坞，这里只负责选功能。
 */
export function KeyInspector() {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const readKeymap = useApp((state) => state.readKeymap);

  const selected = useWorkspace((state) => state.selectedKey);
  const setSelected = useWorkspace((state) => state.setSelectedKey);

  const layer = useRemapDraft((state) => state.layer);
  const draft = useRemapDraft((state) => state.draft);
  const pick = useRemapDraft((state) => state.pick);
  const restore = useRemapDraft((state) => state.restore);
  const changed = useRemapChanged();

  const [category, setCategory] = useState<string>("all");
  const [query, setQuery] = useState("");

  const cells = keymap ? keymap.rows * keymap.cols : MATRIX_CELLS;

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

  function restoreDefault(): void {
    if (cell === null || defaultRaw === null) {
      return;
    }
    restore(cell, defaultRaw === base[cell] ? null : defaultRaw);
  }

  return (
    <aside
      className={`absolute top-3 right-3 bottom-3 z-[var(--z-inspector)] flex w-[var(--inspector-w)] flex-col overflow-hidden rounded-card border border-stroke-strong bg-surface-1 shadow-3 transition-transform duration-[var(--dur-base)] ${
        selectedKey ? "is-open translate-x-0" : "translate-x-[calc(100%+1rem)]"
      }`}
      aria-hidden={!selectedKey}
      inert={!selectedKey}
      data-testid="key-inspector"
    >
      <div className="flex shrink-0 items-start justify-between gap-2 border-b border-stroke px-4 py-3">
        <div className="min-w-0">
          <div className="eyebrow">按键功能</div>
          <div className="text-lg text-ink">
            {selectedKey
              ? currentName === "—"
                ? `键位 ${selectedKey.keyIndex}`
                : currentName.replace(/^KC_/, "")
              : "未选中"}
          </div>
          {selectedKey ? (
            <div className="num text-xs text-faint">
              键位 {selectedKey.keyIndex} · 第 {layer} 层 · 矩阵槽位 {selectedKey.matrixCell}
            </div>
          ) : null}
        </div>
        <IconButton
          label="关闭按键面板"
          size="sm"
          onClick={() => {
            setSelected(null);
          }}
        >
          <CloseIcon size={16} />
        </IconButton>
      </div>

      <ScrollArea className="min-h-0 flex-1">
        <div className="flex flex-col gap-4 p-4">
          <section className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs text-ink-2">当前功能</span>
              <Badge tone={changed > 0 ? "accent" : "neutral"} testId="draft-count">
                {changed > 0 ? `${changed} 处待写入` : "无改动"}
              </Badge>
            </div>
            <div className="flex items-center justify-between gap-2 rounded-sm border border-stroke bg-surface-2 px-3 py-2">
              <span className="text-sm text-ink">{currentName}</span>
              <span className="num text-xs text-faint">{codeLabel(currentRaw)}</span>
            </div>
            <div
              className="flex flex-wrap items-center justify-between gap-2 text-xs text-ink-2"
              data-testid="default-keycode"
            >
              <span>
                默认键码 <small className="text-faint">（第 0 层）</small>{" "}
                <b className="text-ink">{defaultName}</b>
              </span>
              <span className="num text-faint">{codeLabel(defaultRaw)}</span>
              <Button
                size="sm"
                variant="subtle"
                disabled={disabled || defaultRaw === null || currentRaw === defaultRaw}
                data-testid="restore-default-keycode"
                onClick={restoreDefault}
              >
                恢复默认
              </Button>
            </div>
          </section>

          <section className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs text-ink-2">功能列表</span>
              <span className="num text-xs text-faint">{filtered.length} 项</span>
            </div>
            {!keymap ? (
              <p className="text-xs text-faint">
                还没有读到设备键位。连接键盘后，这里会列出全部键码；默认键码来自第 0 层。
              </p>
            ) : (
              <>
                <SearchInput
                  value={query}
                  onChange={setQuery}
                  ariaLabel="搜索键码"
                  placeholder="搜索键码或 0x 值…"
                  testId="keycode-search"
                />
                <div className="flex flex-wrap gap-1" role="group" aria-label="键码分类">
                  <button
                    type="button"
                    aria-pressed={category === "all"}
                    className={`rounded-xs px-2 py-1 text-xs transition-colors duration-[var(--dur-fast)] ${
                      category === "all"
                        ? "bg-accent-soft text-accent"
                        : "text-ink-2 hover:bg-surface-2"
                    }`}
                    onClick={() => {
                      setCategory("all");
                    }}
                  >
                    全部 <span className="num text-faint">{keycodes.length}</span>
                  </button>
                  {CATEGORY_ORDER.map((key) => (
                    <button
                      key={key}
                      type="button"
                      aria-pressed={category === key}
                      className={`rounded-xs px-2 py-1 text-xs transition-colors duration-[var(--dur-fast)] ${
                        category === key
                          ? "bg-accent-soft text-accent"
                          : "text-ink-2 hover:bg-surface-2"
                      }`}
                      onClick={() => {
                        setCategory(key);
                      }}
                    >
                      {CATEGORY_LABEL[key]} <span className="num text-faint">{counts.get(key) ?? 0}</span>
                    </button>
                  ))}
                </div>
                <div className="grid grid-cols-2 gap-1">
                  {filtered.map((entry) => (
                    <button
                      type="button"
                      key={`${entry.raw}-${entry.name}`}
                      className={`ki-item flex items-center justify-between gap-2 rounded-xs border px-2 py-1.5 text-left text-xs transition-colors duration-[var(--dur-fast)] disabled:cursor-not-allowed disabled:opacity-45 ${
                        entry.raw === currentRaw
                          ? "is-active border-accent bg-accent-soft text-accent"
                          : "border-stroke bg-surface-2 text-ink hover:border-stroke-strong"
                      }`}
                      disabled={disabled}
                      title={`${entry.name} · ${codeLabel(entry.raw)}`}
                      onClick={() => {
                        if (cell !== null) {
                          pick(cell, entry.raw);
                        }
                      }}
                    >
                      <span className="truncate">{entry.name}</span>
                      <span className="num shrink-0 text-[11px] text-faint">
                        {codeLabel(entry.raw)}
                      </span>
                    </button>
                  ))}
                  {filtered.length === 0 ? (
                    <p className="col-span-2 text-xs text-faint">没有匹配的键码</p>
                  ) : null}
                </div>
              </>
            )}
          </section>

          <section className="flex items-center justify-between gap-2">
            <span className="text-xs text-faint">从设备重新读取当前层的键位</span>
            <Button
              size="sm"
              variant="subtle"
              disabled={disabled}
              data-testid="reread-keymap"
              onClick={() => {
                void readKeymap();
              }}
            >
              重读设备
            </Button>
          </section>
        </div>
      </ScrollArea>
    </aside>
  );
}
