import { useMemo, useState } from "react";

import { isTauri } from "../../api/client";
import type { ProfileSummary } from "../../api/types";
import { DockRow } from "../../layout/Dock";
import { pickOpenFile, pickSaveFile } from "../../lib/files";
import { useApp, useConfirm } from "../../store/app";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { PromptDialog } from "../../ui/PromptDialog";

const SOURCE_LABEL: Record<ProfileSummary["source"], string> = {
  capture: "设备保存",
  import: "自有导入",
  "official-import": "官方导入",
  duplicate: "副本",
};

interface PromptState {
  title: string;
  label: string;
  value: string;
  onConfirm: (value: string) => void;
}

/**
 * 方案时间戳是 UTC 的 `YYYY-MM-DDTHH:MM:SSZ`。直接删掉 T/Z 显示会慢 8 小时，
 * 所以统一按本机时区格式化。
 */
function formatProfileTime(iso: string): string {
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

/** 方案上下文：方案列表 + 保存/导入/应用/导出/恢复。应用会写设备，必须二次确认。 */
export function DockProfiles() {
  const profiles = useApp((state) => state.profiles);
  const broken = useApp((state) => state.brokenProfiles);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const dataDir = useApp((state) => state.dataDir);
  const portable = useApp((state) => state.portable);
  const saveProfile = useApp((state) => state.saveProfile);
  const renameProfile = useApp((state) => state.renameProfile);
  const duplicateProfile = useApp((state) => state.duplicateProfile);
  const deleteProfile = useApp((state) => state.deleteProfile);
  const exportProfile = useApp((state) => state.exportProfile);
  const importProfile = useApp((state) => state.importProfile);
  const applyProfile = useApp((state) => state.applyProfile);
  const restoreProfile = useApp((state) => state.restoreProfile);
  const confirm = useConfirm((state) => state.confirm);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [prompt, setPrompt] = useState<PromptState | null>(null);

  const selected = useMemo(
    () => profiles.find((profile) => profile.id === selectedId) ?? null,
    [profiles, selectedId],
  );
  const disabled = busy !== null;
  const deviceReady = snapshot.state === "ready";

  function saveCurrent(): void {
    setPrompt({
      title: "保存当前设备状态为新方案",
      label: "方案名",
      value: `方案 ${profiles.length + 1}`,
      onConfirm: (name) => {
        setPrompt(null);
        if (name.trim()) {
          void saveProfile(name.trim());
        }
      },
    });
  }

  function importFromFile(): void {
    if (isTauri) {
      void (async () => {
        const picked = await pickOpenFile();
        if (picked) {
          await importProfile(picked);
        }
      })();
      return;
    }
    setPrompt({
      title: "导入方案",
      label: "文件路径（nut108.profile 或官方 keycode-profile.json）",
      value: "",
      onConfirm: (path) => {
        setPrompt(null);
        if (path.trim()) {
          void importProfile(path.trim());
        }
      },
    });
  }

  async function apply(id: string): Promise<void> {
    const profile = profiles.find((item) => item.id === id);
    const ok = await confirm({
      title: `应用方案「${profile?.name ?? id}」？`,
      body: "顺序：键位 → 宏 → 灯效 → RGB → 休眠，每一步写后读回。应用前会自动把设备当前状态备份到数据目录；任一阶段失败会停在那里，不自动回滚，可用「从备份文件恢复」回到应用前状态。\n\n这会覆盖设备上对应的全部内容。",
      confirmLabel: "应用方案",
      danger: true,
    });
    if (ok) {
      await applyProfile(id);
    }
  }

  function exportSelected(): void {
    if (!selected) {
      return;
    }
    if (isTauri) {
      void (async () => {
        const picked = await pickSaveFile(`${dataDir}\\${selected.name}.json`);
        if (picked) {
          await exportProfile(selected.id, picked);
        }
      })();
      return;
    }
    setPrompt({
      title: "导出方案",
      label: "目标文件路径",
      value: `${dataDir}\\${selected.name}.json`,
      onConfirm: (path) => {
        setPrompt(null);
        if (path.trim()) {
          void exportProfile(selected.id, path.trim());
        }
      },
    });
  }

  function restoreFromFile(): void {
    if (isTauri) {
      void (async () => {
        const picked = await pickOpenFile();
        if (picked) {
          await restoreProfile(picked);
        }
      })();
      return;
    }
    setPrompt({
      title: "恢复备份",
      label: "备份文件路径",
      value: `${dataDir}\\backups\\`,
      onConfirm: (path) => {
        setPrompt(null);
        if (path.trim()) {
          void restoreProfile(path.trim());
        }
      },
    });
  }

  return (
    <>
      <DockRow
        actions={
          <>
            <div className="flex flex-col items-end gap-1">
              <div className="flex items-center gap-1">
                <Badge tone="neutral">{profiles.length} / 10</Badge>
                {portable ? <Badge tone="accent">便携模式</Badge> : null}
              </div>
              <span className="text-xs text-faint">
                方案保存在本机数据目录；应用与恢复都会写设备，需要二次确认。
              </span>
            </div>
            <Button
              variant="ghost"
              size="md"
              disabled={disabled}
              data-testid="profile-save"
              onClick={saveCurrent}
            >
              保存当前为新方案
            </Button>
            <Button
              variant="ghost"
              size="md"
              disabled={disabled}
              data-testid="profile-import"
              onClick={importFromFile}
            >
              导入 JSON…
            </Button>
            <Button
              variant="danger"
              size="lg"
              disabled={!deviceReady || disabled || !selected}
              data-testid="profile-apply"
              onClick={() => {
                if (selected) {
                  void apply(selected.id);
                }
              }}
            >
              应用方案
            </Button>
          </>
        }
      >
        <Field label="方案列表" className="w-96" testId="profile-list">
          <div className="flex max-h-[26vh] flex-col gap-1 overflow-y-auto pr-1" role="listbox" aria-label="方案">
            {profiles.map((profile) => (
              <button
                key={profile.id}
                type="button"
                role="option"
                aria-selected={profile.id === selectedId}
                data-testid={`profile-row-${profile.id}`}
                className={`flex items-center justify-between gap-2 rounded-sm border px-2 py-1.5 text-left transition-colors duration-[var(--dur-fast)] ${
                  profile.id === selectedId
                    ? "border-accent bg-accent-soft text-accent"
                    : "border-stroke bg-surface-2 text-ink hover:border-stroke-strong"
                }`}
                onClick={() => {
                  setSelectedId(profile.id);
                }}
              >
                <span className="flex min-w-0 flex-col">
                  <span className="truncate text-sm">{profile.name}</span>
                  <span className="num text-xs text-faint">
                    {formatProfileTime(profile.updated_at)} · {SOURCE_LABEL[profile.source]}
                  </span>
                </span>
                <Badge tone={profile.partial ? "warning" : "success"}>
                  {profile.partial ? "仅键位" : "完整"}
                </Badge>
              </button>
            ))}
            {profiles.length === 0 ? (
              <span className="text-xs text-faint">
                还没有方案。点「保存当前为新方案」把设备当前状态存下来。
              </span>
            ) : null}
          </div>
          {broken.length > 0 ? (
            <span className="text-xs text-warning">损坏方案（已隔离）：{broken.join("；")}</span>
          ) : null}
        </Field>

        <Field label="选中方案" className="w-72" testId="profile-detail">
          {selected ? (
            <>
              <span className="truncate text-sm text-ink">{selected.name}</span>
              <span className="num text-xs text-faint">{selected.id}</span>
              <div className="flex flex-wrap gap-1.5">
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={disabled}
                  data-testid="profile-rename"
                  onClick={() => {
                    setPrompt({
                      title: "重命名方案",
                      label: "新名字",
                      value: selected.name,
                      onConfirm: (name) => {
                        setPrompt(null);
                        if (name.trim()) {
                          void renameProfile(selected.id, name.trim());
                        }
                      },
                    });
                  }}
                >
                  重命名
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={disabled}
                  data-testid="profile-duplicate"
                  onClick={() => {
                    setPrompt({
                      title: "复制方案",
                      label: "副本名字",
                      value: `${selected.name} 副本`,
                      onConfirm: (name) => {
                        setPrompt(null);
                        if (name.trim()) {
                          void duplicateProfile(selected.id, name.trim());
                        }
                      },
                    });
                  }}
                >
                  复制
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={disabled}
                  data-testid="profile-export"
                  onClick={exportSelected}
                >
                  导出
                </Button>
                <Button
                  size="sm"
                  variant="subtle"
                  disabled={disabled}
                  data-testid="profile-delete"
                  onClick={() => {
                    void (async () => {
                      const ok = await confirm({
                        title: `删除方案「${selected.name}」？`,
                        body: "只删除本地方案文件，不会动设备。删除后不可撤销；如需保留请先导出。",
                        confirmLabel: "删除",
                        danger: true,
                      });
                      if (ok) {
                        await deleteProfile(selected.id);
                        setSelectedId(null);
                      }
                    })();
                  }}
                >
                  删除
                </Button>
              </div>
            </>
          ) : (
            <span className="text-xs text-faint">点列表里的一行选中方案，再应用、导出或删除。</span>
          )}
        </Field>

        <Field label="备份与恢复" className="w-64" testId="profile-backup">
          <Button
            size="sm"
            variant="ghost"
            className="w-fit"
            disabled={!deviceReady || disabled}
            data-testid="profile-restore"
            onClick={restoreFromFile}
          >
            从备份文件恢复…
          </Button>
          <span className="text-xs text-faint">
            每次应用前自动备份到 <code className="text-ink-2">backups/</code>；数据目录{" "}
            <code className="text-ink-2">{dataDir || "—"}</code>
          </span>
        </Field>
      </DockRow>

      {prompt ? (
        <PromptDialog
          open
          title={prompt.title}
          label={prompt.label}
          initialValue={prompt.value}
          testId="profile-prompt"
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
