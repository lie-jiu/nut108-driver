import { useEffect, useState } from "react";

import type { HsColor } from "../../api/types";
import { collectPaintCells } from "../../lib/paintPreset";
import { useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { PromptDialog } from "../../ui/PromptDialog";

interface PromptState {
  title: string;
  label: string;
  value: string;
  onConfirm: (value: string) => void;
}

/** 预设时间戳是 UTC 的 `YYYY-MM-DDTHH:MM:SSZ`，按本机时区显示。 */
function formatPresetTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso.replace("T", " ").replace("Z", "");
  }
  return date.toLocaleString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/**
 * 上色预设：保存 / 应用 / 重命名 / 删除。
 *
 * 预设只保存用户在上色层锁定的格子与颜色（主机侧 JSON），应用时写回草稿并由
 * `usePaintLayerSync` 下发固件；不读设备 RGB、不写 EEPROM、不需要二次确认。
 */
export function PaintPresets() {
  const presets = useApp((state) => state.paintPresets);
  const broken = useApp((state) => state.brokenPresets);
  const busy = useApp((state) => state.busy);
  const notify = useApp((state) => state.notify);
  const refreshPaintPresets = useApp((state) => state.refreshPaintPresets);
  const savePaintPreset = useApp((state) => state.savePaintPreset);
  const renamePaintPreset = useApp((state) => state.renamePaintPreset);
  const deletePaintPreset = useApp((state) => state.deletePaintPreset);

  const paintLocked = useWorkspace((state) => state.paintLocked);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const applyPaintPreset = useWorkspace((state) => state.applyPaintPreset);

  const confirm = useConfirm((state) => state.confirm);
  const [prompt, setPrompt] = useState<PromptState | null>(null);

  useEffect(() => {
    void refreshPaintPresets();
  }, [refreshPaintPresets]);

  const lockedCells = collectPaintCells(paintLocked, rgbDraft as HsColor[] | null);
  const disabled = busy !== null;

  function saveCurrent(): void {
    if (lockedCells.length === 0) {
      return;
    }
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

  function apply(presetId: string): void {
    const preset = presets.find((item) => item.id === presetId);
    if (!preset) {
      return;
    }
    applyPaintPreset(preset.cells);
    notify("success", `已应用上色预设「${preset.name}」`);
  }

  return (
    <>
      <div className="flex max-w-4xl flex-col gap-3" data-testid="paint-presets-panel">
        <div className="flex flex-wrap items-center gap-2">
          <Badge tone="neutral">
            {presets.length} / 20
          </Badge>
          <span className="text-xs text-faint">
            预设只保存上色层锁定的键与颜色（当前锁定 {lockedCells.length} 格），不读取设备
            RGB，不会把灯效颜色存进来；应用即写回草稿并下发上色层。
          </span>
          <Button
            variant="ghost"
            size="sm"
            className="ml-auto"
            disabled={disabled || lockedCells.length === 0}
            data-testid="paint-preset-save"
            onClick={saveCurrent}
          >
            保存当前上色为预设
          </Button>
        </div>

        <div
          className="flex max-h-[46vh] flex-col gap-1 overflow-y-auto pr-1"
          role="list"
          aria-label="上色预设列表"
          data-testid="paint-preset-list"
        >
          {presets.map((preset) => (
            <div
              key={preset.id}
              role="listitem"
              data-testid={`paint-preset-row-${preset.id}`}
              className="flex items-center justify-between gap-2 rounded-sm border border-stroke bg-surface-2 px-2.5 py-2"
            >
              <span className="flex min-w-0 flex-col">
                <span className="truncate text-sm text-ink">{preset.name}</span>
                <span className="num text-xs text-faint">
                  {preset.cells.length} 格 · {formatPresetTime(preset.updated_at)}
                </span>
              </span>
              <span className="flex shrink-0 flex-wrap items-center gap-1">
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={disabled || preset.cells.length === 0}
                  data-testid={`paint-preset-apply-${preset.id}`}
                  onClick={() => {
                    apply(preset.id);
                  }}
                >
                  应用
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={disabled}
                  data-testid={`paint-preset-rename-${preset.id}`}
                  onClick={() => {
                    setPrompt({
                      title: "重命名上色预设",
                      label: "新名字",
                      value: preset.name,
                      onConfirm: (name) => {
                        setPrompt(null);
                        if (name.trim()) {
                          void renamePaintPreset(preset.id, name.trim());
                        }
                      },
                    });
                  }}
                >
                  重命名
                </Button>
                <Button
                  size="sm"
                  variant="subtle"
                  disabled={disabled}
                  data-testid={`paint-preset-delete-${preset.id}`}
                  onClick={() => {
                    void (async () => {
                      const ok = await confirm({
                        title: `删除上色预设「${preset.name}」？`,
                        body: "只删除本机的上色预设文件，不会改动设备当前颜色，也不可撤销。",
                        confirmLabel: "删除",
                        danger: true,
                      });
                      if (ok) {
                        await deletePaintPreset(preset.id);
                      }
                    })();
                  }}
                >
                  删除
                </Button>
              </span>
            </div>
          ))}
          {presets.length === 0 ? (
            <span className="text-xs text-faint">
              还没有上色预设。先给键帽上色并锁定，再点「保存当前上色为预设」。
            </span>
          ) : null}
        </div>

        {broken.length > 0 ? (
          <span className="text-xs text-warning">
            损坏的上色预设（已隔离，不会再自动改名）：{broken.join("；")}
          </span>
        ) : null}
      </div>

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
