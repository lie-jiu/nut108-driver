import { useCallback, useMemo, useState } from "react";

import { DockRow } from "../../layout/Dock";
import { MATRIX_CELLS } from "../../lib/layout";
import { useDirtyMarker } from "../../lib/useDirtyMarker";
import { findKeyByIndex, useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { SearchInput } from "../../ui/SearchInput";
import { Select } from "../../ui/Select";
import { useRemapChanged, useRemapDraft } from "./remapDraft";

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
 * 改键上下文：编辑层 / 选中键特写 / 键码库 / 应用本层。
 *
 * 选中键的面板不再浮在舞台右侧（那会挡住键盘，还要让相机往左偏移），而是把
 * 「特写、默认键码、恢复默认」收进坞里；舞台只负责把选中的键转到正中放大。
 */
export function DockRemap() {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLayer = useApp((state) => state.applyLayer);
  const readKeymap = useApp((state) => state.readKeymap);
  const confirm = useConfirm((state) => state.confirm);

  const selectedKey = useWorkspace((state) => state.selectedKey);
  const setSelected = useWorkspace((state) => state.setSelectedKey);

  const layer = useRemapDraft((state) => state.layer);
  const draft = useRemapDraft((state) => state.draft);
  const setLayer = useRemapDraft((state) => state.setLayer);
  const clear = useRemapDraft((state) => state.clear);
  const pick = useRemapDraft((state) => state.pick);
  const restore = useRemapDraft((state) => state.restore);
  const changed = useRemapChanged();

  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<string>("all");

  // 草稿在 `remapDraft` store 里，切走也不消失：脏点必须跟到别的上下文去。
  useDirtyMarker("remap", changed > 0, true);

  const cells = keymap ? keymap.rows * keymap.cols : MATRIX_CELLS;
  const layerCount = keymap?.layers ?? 5;
  const disabled = snapshot.state !== "ready" || busy !== null;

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
    // 占位符承诺可以搜 `0x41`：先把 `0x` 前缀剥掉，否则拿 "0X41" 去比 "41" 永远不中。
    const needle = query.trim().toUpperCase().replace(/^0X/, "");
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

  const categoryOptions = useMemo(
    () => [
      { value: "all", label: `全部 ${keycodes.length}` },
      ...CATEGORY_ORDER.map((key) => ({
        value: key,
        label: `${CATEGORY_LABEL[key]} ${counts.get(key) ?? 0}`,
      })),
    ],
    [keycodes.length, counts],
  );

  const key = findKeyByIndex(layout, selectedKey);
  const cell = key?.matrixCell ?? null;
  const currentRaw = cell === null ? null : (draft.get(cell) ?? base[cell] ?? null);
  const defaultRaw = cell === null ? null : (defaultLayer[cell] ?? null);
  const currentName = nameOf(currentRaw);
  const defaultName = nameOf(defaultRaw);

  function restoreDefault(): void {
    if (cell === null || defaultRaw === null) {
      return;
    }
    restore(cell, defaultRaw === base[cell] ? null : defaultRaw);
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
      clear();
    }
  }

  return (
    <DockRow
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <Badge tone={changed > 0 ? "accent" : "neutral"} testId="draft-count">
              {changed > 0 ? `${changed} 处待写入` : "无改动"}
            </Badge>
            <span className="text-xs text-faint">写入后逐键读回比对</span>
          </div>
          <Button
            variant="ghost"
            size="md"
            disabled={draft.size === 0}
            data-testid="remap-discard"
            onClick={clear}
          >
            丢弃草稿
          </Button>
          <Button
            variant="primary"
            size="lg"
            data-testid="apply-layer"
            disabled={disabled || changed === 0}
            onClick={() => {
              void apply();
            }}
          >
            应用本层
          </Button>
        </>
      }
    >
      <Field
        label="编辑层"
        className="w-60"
        testId="remap-layers"
        help="层号 0 基：第 0 层是基础层；切换层会清空当前草稿。"
      >
        <div className="flex items-center gap-1" role="tablist" aria-label="键位层">
          {Array.from({ length: layerCount }, (_, index) => (
            <button
              key={index}
              type="button"
              role="tab"
              data-testid={`layer-tab-${index}`}
              aria-selected={index === layer}
              aria-label={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
              title={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
              className={`h-8 min-w-[40px] rounded-sm border text-sm transition-colors duration-[var(--dur-fast)] ${
                index === layer
                  ? "border-accent bg-accent-soft text-accent"
                  : "border-stroke bg-surface-2 text-ink-2 hover:text-ink"
              }`}
              onClick={() => {
                setLayer(index);
              }}
            >
              {index}
            </button>
          ))}
        </div>
        <span className="num text-xs text-faint" data-testid="remap-summary">
          第 {layer} 层 · {keymap ? `${base.length} 个矩阵槽位` : `${MATRIX_CELLS} 个矩阵槽位（未读取）`}
        </span>
        <Button
          size="sm"
          variant="subtle"
          className="w-fit"
          disabled={disabled}
          data-testid="reread-keymap"
          onClick={() => {
            void readKeymap();
          }}
        >
          重读设备
        </Button>
      </Field>

      <div
        className={`flex w-56 flex-col gap-1.5 ${key ? "is-open" : ""}`}
        data-testid="key-inspector"
      >
        <div className="flex items-baseline justify-between gap-2">
          <span className="text-xs text-ink-2">选中键</span>
          {key ? (
            <button
              type="button"
              className="text-xs text-faint transition-colors duration-[var(--dur-fast)] hover:text-ink"
              onClick={() => {
                setSelected(null);
              }}
            >
              取消
            </button>
          ) : null}
        </div>
        {key ? (
          <>
            <div className="flex items-baseline gap-2">
              <span className="truncate text-lg text-ink">
                {currentName === "—" ? `键位 ${key.keyIndex}` : currentName.replace(/^KC_/, "")}
              </span>
              <span className="num shrink-0 text-xs text-faint">{codeLabel(currentRaw)}</span>
            </div>
            <span className="num text-xs text-faint">
              键位 {key.keyIndex} · 第 {layer} 层 · 槽位 {key.matrixCell}
            </span>
            <div
              className="flex items-center justify-between gap-2 text-xs text-ink-2"
              data-testid="default-keycode"
            >
              <span>
                默认键码 <small className="text-faint">（第 0 层）</small>{" "}
                <b className="text-ink">{defaultName}</b>
              </span>
              <span className="num text-faint">{codeLabel(defaultRaw)}</span>
            </div>
            <Button
              size="sm"
              variant="subtle"
              className="mt-auto w-fit"
              disabled={disabled || defaultRaw === null || currentRaw === defaultRaw}
              data-testid="restore-default-keycode"
              onClick={restoreDefault}
            >
              恢复默认
            </Button>
          </>
        ) : (
          <span className="text-xs leading-relaxed text-faint">
            点键盘上的键帽，或用方向键移动；选中后这里显示当前功能与默认键码。
          </span>
        )}
      </div>

      <Field label="功能列表" className="min-w-0 flex-1" testId="remap-keycodes">
        <div className="flex items-center gap-2">
          <SearchInput
            value={query}
            onChange={setQuery}
            ariaLabel="搜索键码"
            placeholder="搜索键码或 0x 值…"
            testId="keycode-search"
            className="min-w-0 flex-1"
          />
          <div className="w-28 shrink-0">
            <Select
              value={category}
              options={categoryOptions}
              ariaLabel="键码分类"
              testId="keycode-category"
              onChange={setCategory}
            />
          </div>
        </div>
        <div
          className="grid max-h-[7rem] grid-cols-2 gap-1 overflow-y-auto pr-1"
          role="group"
          aria-label="键码列表"
        >
          {filtered.map((entry) => (
            <button
              type="button"
              key={`${entry.raw}-${entry.name}`}
              className={`ki-item flex items-center justify-between gap-2 rounded-xs border px-2 py-1 text-left text-xs transition-colors duration-[var(--dur-fast)] disabled:cursor-not-allowed disabled:opacity-45 ${
                entry.raw === currentRaw
                  ? "is-active border-accent bg-accent-soft text-accent"
                  : "border-stroke bg-surface-2 text-ink hover:border-stroke-strong"
              }`}
              disabled={disabled || cell === null}
              title={`${entry.name} · ${codeLabel(entry.raw)}`}
              onClick={() => {
                if (cell !== null) {
                  pick(cell, entry.raw);
                }
              }}
            >
              <span className="truncate">{entry.name}</span>
              <span className="num shrink-0 text-faint">{codeLabel(entry.raw)}</span>
            </button>
          ))}
          {filtered.length === 0 ? (
            <span className="col-span-2 text-xs text-faint">没有匹配的键码</span>
          ) : null}
        </div>
      </Field>
    </DockRow>
  );
}
