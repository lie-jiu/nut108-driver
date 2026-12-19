import { useEffect, useState } from "react";

import { collectPaintCells } from "../../lib/paintPreset";
import { useApp } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { ChevronDownIcon, PaletteIcon } from "../../ui/icons";
import { Popover } from "../../ui/Popover";
import { PromptDialog } from "../../ui/PromptDialog";

interface PromptState {
  title: string;
  label: string;
  value: string;
  onConfirm: (value: string) => void;
}

/**
 * 底栏色盘旁的上色预设入口：点击展开浮层列表（与键帽检查器同样的悬浮面板）。
 *
 * - 右上角「＋」把当前上色层锁定的格子保存为预设（只读本地草稿，不读设备 RGB）；
 * - 点列表里的预设立即应用到草稿（`usePaintLayerSync` 随后下发上色层）并关闭浮层。
 * 重命名 / 删除仍在设置抽屉的「上色预设」分区里管理。
 */
export function PaintPresetPicker() {
  const presets = useApp((state) => state.paintPresets);
  const busy = useApp((state) => state.busy);
  const notify = useApp((state) => state.notify);
  const refreshPaintPresets = useApp((state) => state.refreshPaintPresets);
  const savePaintPreset = useApp((state) => state.savePaintPreset);

  const paintLocked = useWorkspace((state) => state.paintLocked);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const applyPaintPreset = useWorkspace((state) => state.applyPaintPreset);

  const [open, setOpen] = useState(false);
  const [prompt, setPrompt] = useState<PromptState | null>(null);

  useEffect(() => {
    void refreshPaintPresets();
  }, [refreshPaintPresets]);

  const lockedCells = collectPaintCells(paintLocked, rgbDraft);
  const canSave = busy === null && lockedCells.length > 0;

  function startSave(): void {
    if (!canSave) {
      notify(
        "info",
        lockedCells.length === 0
          ? "当前上色层没有锁定任何键；先把色块拖到键帽上上色，再保存预设。"
          : "正在处理其他操作，请稍后再保存预设。",
      );
      return;
    }
    setOpen(false);
    setPrompt({
      title: "保存上色预设",
      label: "预设名",
      value: `上色预设 ${presets.length + 1}`,
      onConfirm: (name) => {
        setPrompt(null);
        const trimmed = name.trim();
        if (trimmed) {
          void savePaintPreset(trimmed, lockedCells);
        }
      },
    });
  }

  return (
    <>
      <Popover
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          if (next) {
            void refreshPaintPresets();
          }
        }}
        side="top"
        align="end"
        contentClassName="w-[268px] p-2"
        trigger={
          <button
            type="button"
            aria-label="上色预设"
            aria-haspopup="dialog"
            aria-expanded={open}
            data-testid="paint-preset-trigger"
            className="flex h-8 shrink-0 items-center gap-1.5 rounded-sm border border-stroke-strong bg-surface-2 px-2.5 text-xs text-ink transition-colors duration-[var(--dur-fast)] select-none hover:bg-surface-3"
          >
            <span aria-hidden="true" className="text-accent">
              <PaletteIcon size={14} />
            </span>
            <span>预设</span>
            {presets.length > 0 ? (
              <span className="num text-faint">{presets.length}</span>
            ) : null}
            <ChevronDownIcon size={12} />
          </button>
        }
      >
        <div data-testid="paint-preset-popover">
          <div className="flex items-center justify-between gap-2 pb-1.5">
            <span className="eyebrow">上色预设</span>
            <button
              type="button"
              aria-label="新增预设：保存当前上色"
              data-testid="paint-preset-add"
              className="grid h-6 w-6 place-items-center rounded-xs border border-stroke bg-surface-2 text-sm leading-none text-ink transition-colors duration-[var(--dur-fast)] hover:border-stroke-strong disabled:cursor-not-allowed disabled:opacity-45"
              onClick={startSave}
            >
              +
            </button>
          </div>

          <div
            className="flex max-h-60 flex-col gap-1 overflow-y-auto"
            role="listbox"
            aria-label="上色预设列表"
            data-testid="paint-preset-options"
          >
            {presets.map((preset) => (
              <button
                key={preset.id}
                type="button"
                role="option"
                aria-selected={false}
                data-testid={`paint-preset-option-${preset.id}`}
                className="flex w-full items-center justify-between gap-3 rounded-xs border border-stroke bg-surface-2 px-2 py-1.5 text-left text-xs text-ink transition-colors duration-[var(--dur-fast)] hover:border-stroke-strong hover:bg-surface-3"
                onClick={() => {
                  // 选中即生效并关闭列表；只改本地草稿，不读设备 RGB。
                  applyPaintPreset(preset.cells);
                  setOpen(false);
                  notify("success", `已应用上色预设「${preset.name}」`);
                }}
              >
                <span className="truncate">{preset.name}</span>
                <span className="num shrink-0 text-faint">{preset.cells.length} 格</span>
              </button>
            ))}
            {presets.length === 0 ? (
              <span className="px-1 py-1 text-xs text-faint">
                还没有上色预设。先给键帽上色，再点右上角「＋」保存当前上色。
              </span>
            ) : null}
          </div>

          <span className="mt-2 block text-[11px] leading-relaxed text-faint">
            只保存上色层锁定的键与颜色；点击预设立即生效并关闭列表，删除/重命名在「设置 → 上色预设」。
          </span>
        </div>
      </Popover>

      {prompt ? (
        <PromptDialog
          open
          title={prompt.title}
          label={prompt.label}
          initialValue={prompt.value}
          testId="paint-preset-prompt"
          onClose={() => {
            setPrompt(null);
          }}
          onConfirm={(value) => {
            prompt.onConfirm(value);
          }}
        />
      ) : null}
    </>
  );
}
