import {
  Badge,
  Button,
  Divider,
  Group,
  Modal,
  NumberInput,
  SegmentedControl,
  Select,
  Stack,
  Switch,
  Table,
  Text,
  TextInput,
} from "@mantine/core";
import { useEffect, useMemo, useState, type ReactNode } from "react";

import { isTauri } from "../api/client";
import {
  WEBHID_WARNING,
  type AppSettings,
  type ProfileSummary,
} from "../api/types";
import { pickOpenFile, pickSaveFile } from "../lib/files";
import { isThemeId, THEME_IDS, THEMES, type ThemeDefinition } from "../lib/theme";
import { useApp, useConfirm } from "../store/app";
import { useWorkspace } from "../store/workspace";
import { WriteWarning } from "./WriteWarning";

type SectionKey = "general" | "profiles" | "startup" | "about" | "license";

const SECTIONS: Array<{ key: SectionKey; label: string; hint: string }> = [
  { key: "general", label: "通用设置", hint: "视图与交互" },
  { key: "profiles", label: "配置管理", hint: "方案与备份" },
  { key: "startup", label: "开机自启", hint: "启动行为" },
  { key: "about", label: "关于", hint: "版本与致谢" },
  { key: "license", label: "开源使用说明", hint: "许可与条款" },
];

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
 * 方案时间戳是 UTC 的 `YYYY-MM-DDTHH:MM:SSZ`。以前直接删掉 T/Z 显示，
 * 用户看到的是 UTC 时间（比北京时间慢 8 小时），会误以为方案没更新。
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

function SectionHead({ title, desc }: { title: string; desc: string }) {
  return (
    <div className="set-head">
      <h2>{title}</h2>
      <p>{desc}</p>
    </div>
  );
}

/** 主题选项：4 色小卡先给出观感，再读名字，不必逐个点开试。 */
function ThemeOption({ theme }: { theme: ThemeDefinition }) {
  return (
    <span className="theme-option">
      <span className="theme-swatches" aria-hidden="true">
        {theme.swatches.map((color) => (
          <span key={color} style={{ background: color }} />
        ))}
      </span>
      <span>{theme.label}</span>
    </span>
  );
}

function Row({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="set-row">
      <div className="set-row-copy">
        <span className="set-row-label">{label}</span>
        {hint ? <span className="set-row-hint">{hint}</span> : null}
      </div>
      <div className="set-row-control">{children}</div>
    </div>
  );
}

/** 统一设置抽屉：五个分区共用一套导航与就地编辑行。 */
export function SettingsDrawer({ open, onClose }: { open: boolean; onClose: () => void }) {
  const profiles = useApp((state) => state.profiles);
  const broken = useApp((state) => state.brokenProfiles);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const dataDir = useApp((state) => state.dataDir);
  const portable = useApp((state) => state.portable);
  const version = useApp((state) => state.version);
  const sleep = useApp((state) => state.sleep);
  const settings = useApp((state) => state.settings);
  const saveProfile = useApp((state) => state.saveProfile);
  const renameProfile = useApp((state) => state.renameProfile);
  const duplicateProfile = useApp((state) => state.duplicateProfile);
  const deleteProfile = useApp((state) => state.deleteProfile);
  const exportProfile = useApp((state) => state.exportProfile);
  const importProfile = useApp((state) => state.importProfile);
  const applyProfile = useApp((state) => state.applyProfile);
  const restoreProfile = useApp((state) => state.restoreProfile);
  const writeSleep = useApp((state) => state.writeSleep);
  const updateSettings = useApp((state) => state.updateSettings);
  const resetSettings = useApp((state) => state.resetSettings);
  const confirm = useConfirm((state) => state.confirm);

  const viewMode = useWorkspace((state) => state.viewMode);
  const setViewMode = useWorkspace((state) => state.setViewMode);
  const themeId = useWorkspace((state) => state.themeId);
  const setThemeId = useWorkspace((state) => state.setThemeId);
  const reduceMotion = useWorkspace((state) => state.reduceMotion);
  const setReduceMotion = useWorkspace((state) => state.setReduceMotion);
  const autoFocus = useWorkspace((state) => state.autoFocus);
  const setAutoFocus = useWorkspace((state) => state.setAutoFocus);
  const showHints = useWorkspace((state) => state.showHints);
  const setShowHints = useWorkspace((state) => state.setShowHints);
  const resetPreferences = useWorkspace((state) => state.resetPreferences);

  const [section, setSection] = useState<SectionKey>("general");
  const [prompt, setPrompt] = useState<PromptState | null>(null);
  const [sleepDraft, setSleepDraft] = useState<number>(sleep ?? 7);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [startupDraft, setStartupDraft] = useState<AppSettings>(settings);

  useEffect(() => {
    setStartupDraft(settings);
  }, [settings]);

  useEffect(() => {
    if (sleep !== null) {
      setSleepDraft(sleep);
    }
  }, [sleep]);

  useEffect(() => {
    if (!open) {
      return;
    }
    function onKey(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        onClose();
      }
    }
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
    };
  }, [open, onClose]);

  const selected = useMemo(
    () => profiles.find((profile) => profile.id === selectedId) ?? null,
    [profiles, selectedId],
  );
  const disabled = busy !== null;
  const deviceReady = snapshot.state === "ready";
  const startupDirty = JSON.stringify(startupDraft) !== JSON.stringify(settings);

  function ask(options: PromptState): void {
    setPrompt(options);
  }

  function saveCurrent(): void {
    ask({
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
    ask({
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
      body: `顺序：键位 → 宏 → 灯效 → RGB → 休眠，每一步写后读回。应用前会自动把设备当前状态备份到数据目录；任一阶段失败会停在那里，不自动回滚，可用「从文件恢复」回到应用前状态。\n\n这会覆盖设备上对应的全部内容。`,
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
    ask({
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
    ask({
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

  async function resetAppSettings(): Promise<void> {
    const ok = await confirm({
      title: "恢复默认应用设置？",
      body: "将律动参数恢复为固件默认（30 fps / gain 0.6 / desat 0.25 / tilt 16 dB / floor 0 / peak 1），回环设备改为跟随默认输出，并关闭开机自启。只改主机侧设置，不写键盘 EEPROM；若律动正在运行，会按默认参数重启一次。",
      confirmLabel: "恢复默认",
    });
    if (!ok) {
      return;
    }
    if (await resetSettings()) {
      setStartupDraft(useApp.getState().settings);
    }
  }

  async function saveStartup(): Promise<void> {
    if (await updateSettings(startupDraft)) {
      setStartupDraft(useApp.getState().settings);
    }
  }

  return (
    <div
      className={open ? "settings-overlay is-open" : "settings-overlay"}
      aria-hidden={!open}
      inert={!open}
    >
      <button
        type="button"
        className="settings-backdrop"
        aria-label="关闭设置"
        tabIndex={-1}
        onClick={onClose}
      />
      <aside
        className="settings-drawer"
        role={open ? "dialog" : "complementary"}
        aria-modal={open}
        aria-label="设置"
        data-testid="settings-drawer"
      >
        <header className="settings-head">
          <div>
            <span className="settings-eyebrow">NUT108</span>
            <h1>设置</h1>
          </div>
          <button
            type="button"
            className="settings-close"
            aria-label="关闭设置"
            data-testid="settings-close"
            onClick={onClose}
          >
            ×
          </button>
        </header>

        <div className="settings-body">
          <nav className="settings-nav" aria-label="设置分区">
            {SECTIONS.map((item) => (
              <button
                key={item.key}
                type="button"
                className={section === item.key ? "settings-nav-item is-active" : "settings-nav-item"}
                data-testid={`settings-nav-${item.key}`}
                aria-current={section === item.key ? "page" : undefined}
                onClick={() => {
                  setSection(item.key);
                }}
              >
                <span>{item.label}</span>
                <small>{item.hint}</small>
              </button>
            ))}
            <div className="settings-nav-foot">
              <span>v{version || "—"}</span>
              <span>{portable ? "便携模式" : "安装模式"}</span>
            </div>
          </nav>

          <div className="settings-content">
            {section === "general" ? (
              <section className="settings-section" data-testid="settings-section-general">
                <SectionHead
                  title="通用设置"
                  desc="只影响本机的视图与操作偏好，不会写入键盘，也不会改动方案。"
                />
                <Row label="键盘视图" hint="3D 不可用或渲染失败时自动退回 2D，功能不丢">
                  <SegmentedControl
                    size="xs"
                    value={viewMode}
                    data={[
                      { label: "3D 模型", value: "3d" },
                      { label: "2D 平面", value: "2d" },
                    ]}
                    onChange={(value) => {
                      setViewMode(value === "2d" ? "2d" : "3d");
                    }}
                    data-testid="settings-view-mode"
                  />
                </Row>
                <Row label="减少动效" hint="关闭相机缓动、转盘回弹与灯效脉冲">
                  <Switch
                    size="md"
                    checked={reduceMotion}
                    onChange={(event) => {
                      setReduceMotion(event.currentTarget.checked);
                    }}
                    aria-label="减少动效"
                  />
                </Row>
                <Row label="选中键自动聚焦" hint="选中键帽后相机平滑拉近；关掉后只打开右侧功能列表">
                  <Switch
                    size="md"
                    checked={autoFocus}
                    onChange={(event) => {
                      setAutoFocus(event.currentTarget.checked);
                    }}
                    aria-label="选中键自动聚焦"
                  />
                </Row>
                <Row label="画布操作提示" hint="在模型下方显示当前可做的操作">
                  <Switch
                    size="md"
                    checked={showHints}
                    onChange={(event) => {
                      setShowHints(event.currentTarget.checked);
                    }}
                    aria-label="画布操作提示"
                  />
                </Row>
                <Row label="界面主题" hint="只换本机配色，3D 外壳与灯光会跟着冷暖变化">
                  <SegmentedControl
                    size="xs"
                    value={themeId}
                    data={THEME_IDS.map((id) => ({
                      value: id,
                      label: <ThemeOption theme={THEMES[id]} />,
                    }))}
                    onChange={(value) => {
                      if (isThemeId(value)) {
                        setThemeId(value);
                      }
                    }}
                    aria-label="界面主题"
                    data-testid="settings-theme"
                  />
                </Row>
                <Divider my="md" />
                <div className="settings-actions">
                  <Button
                    size="compact-sm"
                    variant="default"
                    onClick={resetPreferences}
                    data-testid="reset-preferences"
                  >
                    恢复界面默认
                  </Button>
                  <Text size="xs" c="dimmed">
                    清除本机保存的主题、视图、灯效模式与动效偏好。
                  </Text>
                </div>
              </section>
            ) : null}

            {section === "profiles" ? (
              <section className="settings-section" data-testid="settings-section-profiles">
                <SectionHead
                  title="配置管理"
                  desc="方案保存在本机数据目录；应用方案与恢复备份都会写设备，需要二次确认。"
                />
                <div className="settings-actions settings-actions-wrap">
                  <Button size="compact-sm" disabled={disabled} onClick={saveCurrent}>
                    保存当前为新方案
                  </Button>
                  <Button
                    size="compact-sm"
                    variant="default"
                    disabled={disabled}
                    onClick={importFromFile}
                  >
                    导入 JSON…
                  </Button>
                  <Badge variant="light">{profiles.length} / 10</Badge>
                  {portable ? <Badge color="teal">便携模式</Badge> : null}
                </div>

                <div className="settings-table">
                  <Table highlightOnHover>
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>名称</Table.Th>
                        <Table.Th>来源</Table.Th>
                        <Table.Th>内容</Table.Th>
                      </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                      {profiles.map((profile) => (
                        <Table.Tr
                          key={profile.id}
                          className={profile.id === selectedId ? "is-selected" : undefined}
                          onClick={() => {
                            setSelectedId(profile.id);
                          }}
                        >
                          <Table.Td>
                            <span className="settings-profile-name">{profile.name}</span>
                            <small>{formatProfileTime(profile.updated_at)}</small>
                          </Table.Td>
                          <Table.Td>{SOURCE_LABEL[profile.source]}</Table.Td>
                          <Table.Td>
                            <Badge
                              size="xs"
                              variant="light"
                              color={profile.partial ? "orange" : "teal"}
                            >
                              {profile.partial ? "仅键位" : "完整"}
                            </Badge>
                          </Table.Td>
                        </Table.Tr>
                      ))}
                      {profiles.length === 0 ? (
                        <Table.Tr>
                          <Table.Td colSpan={3}>
                            <Text size="xs" c="dimmed">
                              还没有方案。点「保存当前为新方案」把设备当前状态存下来。
                            </Text>
                          </Table.Td>
                        </Table.Tr>
                      ) : null}
                    </Table.Tbody>
                  </Table>
                </div>

                {selected ? (
                  <div className="settings-subcard">
                    <div className="settings-subcard-head">
                      <b>{selected.name}</b>
                      <span>{selected.id}</span>
                    </div>
                    <Group gap="xs" className="settings-actions-wrap">
                      <Button
                        size="compact-xs"
                        disabled={!deviceReady || disabled}
                        onClick={() => {
                          void apply(selected.id);
                        }}
                      >
                        应用
                      </Button>
                      <Button
                        size="compact-xs"
                        variant="default"
                        disabled={disabled}
                        onClick={() => {
                          ask({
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
                        size="compact-xs"
                        variant="default"
                        disabled={disabled}
                        onClick={() => {
                          ask({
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
                        size="compact-xs"
                        variant="subtle"
                        disabled={disabled}
                        onClick={exportSelected}
                      >
                        导出
                      </Button>
                      <Button
                        size="compact-xs"
                        variant="light"
                        color="red"
                        disabled={disabled}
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
                    </Group>
                  </div>
                ) : (
                  <Text size="xs" c="dimmed">
                    点表格里的一行选中方案，再应用、导出或删除。
                  </Text>
                )}

                <Divider my="md" />

                <div className="settings-group-title">备份与设备</div>
                <div className="settings-actions settings-actions-wrap">
                  <Button
                    size="compact-sm"
                    variant="light"
                    disabled={!deviceReady || disabled}
                    onClick={restoreFromFile}
                  >
                    从备份文件恢复…
                  </Button>
                  <span className="settings-inline-note">
                    每次应用前自动备份到 <code>backups/</code>
                  </span>
                </div>

                <Row label="休眠" hint="单位分钟，0 = 不休眠；写入后会读回校验">
                  <NumberInput
                    size="xs"
                    w={140}
                    min={0}
                    max={255}
                    suffix=" 分钟"
                    value={sleepDraft}
                    disabled={!deviceReady || disabled}
                    onChange={(value) => {
                      setSleepDraft(typeof value === "number" ? value : Number(value) || 0);
                    }}
                    aria-label="休眠分钟"
                  />
                  <Button
                    size="compact-xs"
                    disabled={!deviceReady || disabled}
                    onClick={() => {
                      void (async () => {
                        const ok = await confirm({
                          title: "写入休眠时间？",
                          body: `将把休眠时间设为 ${sleepDraft} 分钟并读回校验。`,
                          confirmLabel: "写入",
                        });
                        if (ok) {
                          await writeSleep(sleepDraft);
                        }
                      })();
                    }}
                  >
                    写入
                  </Button>
                  <span className="settings-inline-note">
                    当前 {sleep === null ? "—" : `${sleep} 分钟`}
                  </span>
                </Row>

                <Row label="设备" hint={snapshot.device?.path ?? "未连接。连接后可应用方案与备份。"}>
                  {snapshot.device ? (
                    <span className="settings-inline-note">
                      {snapshot.device.product_name || "NUT108"} · VID:PID{" "}
                      {snapshot.device.vendor_id.toString(16).toUpperCase()}:
                      {snapshot.device.product_id.toString(16).toUpperCase()} · 固件{" "}
                      {snapshot.device.firmware_version ?? "—"}
                    </span>
                  ) : (
                    <Badge color="gray" variant="light">
                      未连接
                    </Badge>
                  )}
                </Row>

                <Divider my="md" />

                <div className="settings-group-title">重置</div>
                <div className="settings-actions settings-actions-wrap">
                  <Button
                    size="compact-sm"
                    variant="subtle"
                    color="orange"
                    disabled={disabled}
                    data-testid="settings-reset"
                    onClick={() => {
                      void resetAppSettings();
                    }}
                  >
                    重置律动与自启
                  </Button>
                  <span className="settings-inline-note">
                    只重置律动参数、回环设备与开机自启，不写 EEPROM。
                  </span>
                </div>

                <div className="settings-note">
                  <span>数据目录</span>
                  <code>{dataDir || "—"}</code>
                </div>
                {broken.length > 0 ? (
                  <Text size="xs" c="orange">
                    损坏方案（已隔离）：{broken.join("；")}
                  </Text>
                ) : null}
                <WriteWarning />
              </section>
            ) : null}

            {section === "startup" ? (
              <section className="settings-section" data-testid="settings-section-startup">
                <SectionHead
                  title="开机自启"
                  desc="登录 Windows 后自动启动 NUT108；不需要管理员权限。"
                />
                <Row label="开机自启" hint="登录后自动启动；关闭开关并保存即删除启动项">
                  <Switch
                    size="md"
                    checked={startupDraft.autostart}
                    onChange={(event) => {
                      const checked = event.currentTarget.checked;
                      setStartupDraft((current) => ({ ...current, autostart: checked }));
                    }}
                    aria-label="开机自启"
                  />
                  {startupDirty ? (
                    <Badge color="orange" variant="light">
                      未保存
                    </Badge>
                  ) : (
                    <Badge color="gray" variant="light">
                      已同步
                    </Badge>
                  )}
                </Row>
                <Row label="启动模式" hint="律动模式会等设备就绪后自动进入音乐律动">
                  <Select
                    size="xs"
                    w={160}
                    data={[
                      { value: "normal", label: "普通模式" },
                      { value: "rhythm", label: "律动模式" },
                    ]}
                    value={startupDraft.startup_mode}
                    disabled={!startupDraft.autostart}
                    onChange={(value) => {
                      setStartupDraft((current) => ({
                        ...current,
                        startup_mode: value === "rhythm" ? "rhythm" : "normal",
                      }));
                    }}
                    aria-label="启动模式"
                  />
                </Row>
                <div className="settings-actions settings-actions-wrap">
                  <Button
                    size="compact-sm"
                    disabled={!startupDirty || disabled}
                    data-testid="startup-save"
                    onClick={() => {
                      void saveStartup();
                    }}
                  >
                    保存设置
                  </Button>
                  <Button
                    size="compact-xs"
                    variant="subtle"
                    color="gray"
                    disabled={!startupDirty}
                    onClick={() => {
                      setStartupDraft(settings);
                    }}
                  >
                    放弃改动
                  </Button>
                  <Button
                    size="compact-xs"
                    variant="subtle"
                    color="orange"
                    disabled={disabled}
                    onClick={() => {
                      void resetAppSettings();
                    }}
                  >
                    恢复默认
                  </Button>
                </div>

                <div className="settings-card">
                  <div className="settings-card-title">权限说明</div>
                  <ul className="settings-list">
                    <li>
                      只写 <code>HKCU\Software\Microsoft\Windows\CurrentVersion\Run</code>
                      ，属于当前用户范围，不请求管理员权限。
                    </li>
                    <li>关闭「开机自启」并保存会删除对应注册表项，不残留服务或计划任务。</li>
                    <li>仅 Windows 生效。首次启动时如果设备未插好，应用会留在预览状态，不会反复弹窗。</li>
                    <li>启动模式选「律动」时，后台音频采集会在设备就绪后启动；失败只提示一次。</li>
                  </ul>
                </div>

                <div className="settings-note">
                  <span>当前保存值</span>
                  <code>
                    {settings.autostart ? `已开启 · ${settings.startup_mode === "rhythm" ? "律动模式" : "普通模式"}` : "已关闭"}
                  </code>
                </div>
              </section>
            ) : null}

            {section === "about" ? (
              <section className="settings-section" data-testid="settings-section-about">
                <SectionHead
                  title="关于 NUT108"
                  desc="社区维护的 NUT108 键盘主机侧驱动：改键、灯效、宏、方案与音乐律动。"
                />
                <div className="about-hero">
                  <span className="about-mark">N</span>
                  <div>
                    <b>NUT108 Driver</b>
                    <span>版本 {version ? `v${version}` : "—"} · GPL-3.0-or-later</span>
                  </div>
                </div>
                <div className="settings-kv">
                  <div>
                    <span>作者</span>
                    <b>lie-jiu</b>
                  </div>
                  <div>
                    <span>源码</span>
                    <a
                      href="https://github.com/lie-jiu/nut108-driver"
                      target="_blank"
                      rel="noreferrer"
                    >
                      github.com/lie-jiu/nut108-driver
                    </a>
                  </div>
                  <div>
                    <span>数据目录</span>
                    <b>{dataDir || "—"}</b>
                  </div>
                  <div>
                    <span>运行模式</span>
                    <b>{portable ? "便携模式" : "安装模式"}</b>
                  </div>
                </div>

                <div className="settings-card">
                  <div className="settings-card-title">致谢</div>
                  <ul className="settings-list">
                    <li>
                      <b>VIA / the-via/app</b>：3D 外壳与键帽几何、键码目录口径（GPL-3.0）。
                    </li>
                    <li>
                      <b>QMK</b>：键码、灯效与宏协议的事实标准。
                    </li>
                    <li>
                      <b>Tauri、React、React Three Fiber、Drei、Mantine、Zustand</b>
                      ：桌面宿主与界面技术栈。
                    </li>
                    <li>
                      <b>Motrix、Gopeed、Clash Verge Rev</b>：本设置界面的分组、留白与就地编辑参考。
                    </li>
                    <li>以及所有提交 issue、帮忙在真机上复验的 NUT108 用户。</li>
                  </ul>
                </div>
                <Text size="xs" c="dimmed">
                  本项目与 NUT108 键盘厂商无隶属关系；固件与协议行为以实机读回为准。
                </Text>
              </section>
            ) : null}

            {section === "license" ? (
              <section className="settings-section" data-testid="settings-section-license">
                <SectionHead
                  title="开源使用说明"
                  desc="使用、分发与修改本项目前，请先阅读许可证与使用条款。"
                />
                <div className="license-hero">
                  <Badge color="teal" variant="light">
                    GPL-3.0-or-later
                  </Badge>
                  <span>
                    本项目以 GNU General Public License v3.0 或更高版本发布。分发修改版时必须
                    提供对应源码，并保留同样的许可证。
                  </span>
                </div>

                <div className="settings-card">
                  <div className="settings-card-title">源码与许可证</div>
                  <ul className="settings-list">
                    <li>
                      源码地址：{" "}
                      <a
                        href="https://github.com/lie-jiu/nut108-driver"
                        target="_blank"
                        rel="noreferrer"
                      >
                        https://github.com/lie-jiu/nut108-driver
                      </a>
                    </li>
                    <li>
                      许可证全文：仓库根目录 <code>LICENSE</code>（GNU GPL v3）。
                    </li>
                    <li>
                      第三方组件与字体许可见{" "}
                      <a
                        href="https://github.com/lie-jiu/nut108-driver/blob/main/THIRD_PARTY_NOTICES.md"
                        target="_blank"
                        rel="noreferrer"
                      >
                        THIRD_PARTY_NOTICES.md
                      </a>
                      。
                    </li>
                  </ul>
                </div>

                <div className="settings-card">
                  <div className="settings-card-title">使用条款</div>
                  <ol className="settings-list settings-list-numbered">
                    <li>
                      本软件按「现状」提供，不附带任何明示或暗示担保；写键位、灯效、宏与
                      EEPROM 存在磨损和数据丢失风险，请先保存方案与备份。
                    </li>
                    <li>
                      不要同时打开官方网页驱动或其他 WebHID 工具。WebHID 句柄不参与文件租约，
                      两边同时写会互相覆盖；本应用所有写操作都会先弹出确认框。
                    </li>
                    <li>
                      音乐律动只读取系统输出回环，不录音、不上传；停止或退出应用会把灯效交还固件。
                    </li>
                    <li>
                      本项目是社区驱动，不代表键盘厂商；因刷写非官方固件造成的损坏需自行承担。
                    </li>
                    <li>
                      转载、二次开发请保留作者署名、许可证与源码地址，不要移除界面中的开源说明。
                    </li>
                  </ol>
                </div>
                <Text size="xs" c="dimmed">
                  {WEBHID_WARNING}
                </Text>
              </section>
            ) : null}
          </div>
        </div>
      </aside>

      <Modal
        opened={prompt !== null}
        onClose={() => {
          setPrompt(null);
        }}
        title={prompt?.title ?? ""}
        centered
        size="md"
      >
        {prompt ? (
          <Stack gap="sm">
            <TextInput
              label={prompt.label}
              value={prompt.value}
              data-testid="settings-prompt-input"
              onChange={(event) => {
                setPrompt({ ...prompt, value: event.currentTarget.value });
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  prompt.onConfirm(prompt.value);
                }
              }}
            />
            <Group justify="flex-end">
              <Button
                variant="default"
                onClick={() => {
                  setPrompt(null);
                }}
              >
                取消
              </Button>
              <Button
                data-testid="settings-prompt-confirm"
                onClick={() => {
                  prompt.onConfirm(prompt.value);
                }}
              >
                确定
              </Button>
            </Group>
          </Stack>
        ) : null}
      </Modal>
    </div>
  );
}
