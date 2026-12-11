import { useCallback, useMemo, useState } from "react";

import type { HsColor } from "../../api/types";
import { hsToCss } from "../../lib/layout";
import { useApp, findKeyByIndex } from "../../store/app";
import { useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { HueSlider } from "../../ui/HueSlider";
import { ChevronDownIcon, ChevronRightIcon, CloseIcon } from "../../ui/icons";
import { IconButton } from "../../ui/IconButton";
import { PaintSwatches } from "../paint/PaintSwatches";
import { SearchInput } from "../../ui/SearchInput";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { useRemapChanged, useRemapDraft } from "../remap/remapDraft";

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

function SectionTitle({ children }: { children: string }) {
  return <span className="eyebrow">{children}</span>;
}

/**
 * 舞台右侧综合浮层：改键检查器 + 上色区。
 *
 * 选中键帽时浮出，半透明、可收起，贴舞台右侧；改键与上色共用同一块面板，
 * 不再各自占一个底栏模式。浮层里的色块只响应点击（拖拽只从底栏发起）。
 */
export function StageInspector() {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLayer = useApp((state) => state.applyLayer);
  const capabilities = useApp((state) => state.capabilities);
  const confirm = useConfirm((state) => state.confirm);

  const selectedKey = useWorkspace((state) => state.selectedKey);
  const setSelected = useWorkspace((state) => state.setSelectedKey);
  const collapsed = useWorkspace((state) => state.inspectorCollapsed);
  const setCollapsed = useWorkspace((state) => state.setInspectorCollapsed);

  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const paintColor = useWorkspace((state) => state.paintColor);
  const paintErase = useWorkspace((state) => state.paintErase);
  const setPaintColor = useWorkspace((state) => state.setPaintColor);
  const setPaintErase = useWorkspace((state) => state.setPaintErase);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const setPaintEnabled = useWorkspace((state) => state.setPaintEnabled);
  const paintKey = useWorkspace((state) => state.paintKey);
  const unlockKey = useWorkspace((state) => state.unlockKey);

  const layer = useRemapDraft((state) => state.layer);
  const draft = useRemapDraft((state) => state.draft);
  const setLayer = useRemapDraft((state) => state.setLayer);
  const clear = useRemapDraft((state) => state.clear);
  const pick = useRemapDraft((state) => state.pick);
  const restore = useRemapDraft((state) => state.restore);
  const changed = useRemapChanged();

  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<string>("all");
  const [remapOpen, setRemapOpen] = useState(true);
  const [paintOpen, setPaintOpen] = useState(true);

  const key = findKeyByIndex(layout, selectedKey);
  const cell = key?.matrixCell ?? null;
  const layerCount = keymap?.layers ?? 5;
  const cells = keymap ? keymap.rows * keymap.cols : 0;
  const disabled = snapshot.state !== "ready" || busy !== null;
  const supportsPaintLayer = capabilities?.supports_paint_layer === true;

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
      ...CATEGORY_ORDER.map((categoryKey) => ({
        value: categoryKey,
        label: `${CATEGORY_LABEL[categoryKey]} ${counts.get(categoryKey) ?? 0}`,
      })),
    ],
    [keycodes.length, counts],
  );

  if (selectedKey === null || !key || cell === null) {
    return null;
  }

  const currentRaw = draft.get(cell) ?? base[cell] ?? null;
  const defaultRaw = defaultLayer[cell] ?? null;
  const currentName = nameOf(currentRaw);
  const defaultName = nameOf(defaultRaw);
  const painted = paintLocked[cell] === true;
  const selectedColor: HsColor = painted ? (rgbDraft?.[cell] ?? paintColor) : paintColor;

  function restoreDefault(): void {
    if (defaultRaw === null) {
      return;
    }
    restore(cell!, defaultRaw === base[cell!] ? null : defaultRaw);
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

  function applyPaint(color: HsColor): void {
    setPaintColor(color);
    paintKey(cell!, color);
  }

  function erasePaint(): void {
    setPaintErase(true);
    unlockKey(cell!);
  }

  if (collapsed) {
    return (
      <button
        type="button"
        className="overlay absolute top-4 right-[var(--shell-inset)] z-[var(--z-inspector)] flex items-center gap-1 rounded-pill px-2 py-2 text-xs text-ink-2"
        aria-label="展开键位检查器"
        data-testid="inspector-expand"
        onClick={() => {
          setCollapsed(false);
        }}
      >
        <ChevronRightIcon size={14} />
        检查器
      </button>
    );
  }

  return (
    <aside
      className="overlay stage-inspector absolute top-4 right-[var(--shell-inset)] z-[var(--z-inspector)] flex max-h-[calc(100%-2rem)] w-[318px] flex-col"
      aria-label="键位检查器"
      data-testid="key-inspector"
    >
      <header className="flex shrink-0 items-start justify-between gap-2 border-b border-stroke px-3 py-2">
        <div className="flex min-w-0 flex-col leading-tight">
          <span className="text-sm text-ink">键位检查器</span>
          <span className="text-xs text-faint">改键与上色共用这一块浮层</span>
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          <IconButton
            label="收起键位检查器"
            size="sm"
            onClick={() => {
              setCollapsed(true);
            }}
          >
            <ChevronRightIcon size={14} />
          </IconButton>
          <IconButton
            label="关闭键位检查器"
            size="sm"
            onClick={() => {
              setSelected(null);
            }}
          >
            <CloseIcon size={14} />
          </IconButton>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
        {/* 选中键特写 */}
        <div className="mb-3 flex items-center gap-3">
          <div
            className="num grid h-[64px] w-[64px] shrink-0 place-items-center rounded-sm border border-stroke-strong text-center text-sm leading-tight text-ink"
            style={{ background: painted ? hsToCss(selectedColor) : "var(--panel-2)" }}
          >
            <span className="line-clamp-3 px-1">
              {currentName === "—" ? `#${key.keyIndex}` : currentName.replace(/^KC_/, "")}
            </span>
          </div>
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="num text-xs text-faint">
              键位 {key.keyIndex} · 槽位 {key.matrixCell}
            </span>
            <div className="flex items-baseline gap-2">
              <span className="truncate text-sm text-ink">{currentName}</span>
              <span className="num shrink-0 text-xs text-faint">{codeLabel(currentRaw)}</span>
            </div>
            <div
              className="flex items-center justify-between gap-2 text-xs text-ink-2"
              data-testid="default-keycode"
            >
              <span>
                默认键码 <b className="text-ink">{defaultName}</b>
              </span>
              <span className="num text-faint">{codeLabel(defaultRaw)}</span>
            </div>
          </div>
        </div>

        {/* 改键 */}
        <div className="flex flex-col gap-2 border-t border-stroke pt-2">
          <button
            type="button"
            className="flex items-center gap-1 text-left"
            aria-expanded={remapOpen}
            onClick={() => {
              setRemapOpen((value) => !value);
            }}
          >
            {remapOpen ? <ChevronDownIcon size={12} /> : <ChevronRightIcon size={12} />}
            <SectionTitle>改键</SectionTitle>
            <Badge tone={changed > 0 ? "accent" : "neutral"} testId="draft-count">
              {changed > 0 ? `${changed} 处待写入` : "无改动"}
            </Badge>
          </button>

          {remapOpen ? (
            <>
              <div className="flex items-center gap-1" role="tablist" aria-label="键位层">
                <span className="mr-1 text-xs text-faint">编辑层</span>
                {Array.from({ length: layerCount }, (_, index) => (
                  <button
                    key={index}
                    type="button"
                    role="tab"
                    data-testid={`layer-tab-${index}`}
                    aria-selected={index === layer}
                    aria-label={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
                    className={`h-6 min-w-[28px] rounded-xs border text-xs transition-colors duration-[var(--dur-fast)] ${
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

              <div className="flex items-center gap-2">
                <SearchInput
                  value={query}
                  onChange={setQuery}
                  ariaLabel="搜索键码"
                  placeholder="搜索键码或 0x 值…"
                  testId="keycode-search"
                  className="min-w-0 flex-1"
                />
                <div className="w-24 shrink-0">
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
                className="grid max-h-44 grid-cols-2 gap-1 overflow-y-auto pr-1"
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
                    disabled={disabled}
                    title={`${entry.name} · ${codeLabel(entry.raw)}`}
                    onClick={() => {
                      pick(cell, entry.raw);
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

              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  size="sm"
                  variant="subtle"
                  disabled={disabled || defaultRaw === null || currentRaw === defaultRaw}
                  data-testid="restore-default-keycode"
                  onClick={restoreDefault}
                >
                  恢复默认
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={draft.size === 0}
                  data-testid="remap-discard"
                  onClick={clear}
                >
                  丢弃草稿
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  className="ml-auto"
                  data-testid="apply-layer"
                  disabled={disabled || changed === 0}
                  onClick={() => {
                    void apply();
                  }}
                >
                  应用写入
                </Button>
              </div>
            </>
          ) : null}
        </div>

        {/* 上色 */}
        <div className="mt-3 flex flex-col gap-2 border-t border-stroke pt-2">
          <button
            type="button"
            className="flex items-center gap-1 text-left"
            aria-expanded={paintOpen}
            onClick={() => {
              setPaintOpen((value) => !value);
            }}
          >
            {paintOpen ? <ChevronDownIcon size={12} /> : <ChevronRightIcon size={12} />}
            <SectionTitle>上色</SectionTitle>
            <Badge tone={painted ? "accent" : "neutral"}>
              {painted ? "该格已上色" : "该格未上色"}
            </Badge>
          </button>

          {paintOpen ? (
            <>
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs text-ink-2">上色层</span>
                <Switch
                  checked={paintEnabled}
                  onChange={setPaintEnabled}
                  label="动态灯效 / 律动下保持颜色"
                  disabled={!supportsPaintLayer}
                  testId="paint-layer-switch"
                />
              </div>
              <span className="text-xs text-faint">
                {supportsPaintLayer
                  ? "选中键后点色块或拖调色条即改色，并实时下发设备；删除色同理。"
                  : "当前固件没有上色层（需 69.2.0+），仍可点选颜色预览。"}
              </span>

              <PaintSwatches
                active={selectedColor}
                eraseActive={paintErase}
                onPick={applyPaint}
                onErase={erasePaint}
              />

              <div className="flex flex-col gap-1">
                <HueSlider
                  kind="hue"
                  value={selectedColor.h}
                  min={0}
                  max={255}
                  step={1}
                  ariaLabel="选中键色相"
                  testId="paint-hue"
                  onChange={(value) => {
                    applyPaint({ ...selectedColor, h: value });
                  }}
                />
                <HueSlider
                  kind="saturation"
                  value={selectedColor.s}
                  min={0}
                  max={255}
                  step={1}
                  hue={selectedColor.h}
                  ariaLabel="选中键饱和度"
                  testId="paint-saturation"
                  onChange={(value) => {
                    applyPaint({ ...selectedColor, s: value });
                  }}
                />
              </div>
            </>
          ) : null}
        </div>
      </div>
    </aside>
  );
}
