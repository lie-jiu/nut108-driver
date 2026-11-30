import {
  Badge,
  Button,
  Divider,
  Group,
  Modal,
  NumberInput,
  Stack,
  Table,
  Text,
  TextInput,
} from "@mantine/core";
import { useEffect, useMemo, useState } from "react";

import { WEBHID_WARNING, type ProfileSummary } from "../api/types";
import { isTauri } from "../api/client";
import { PaneShell } from "../components/PaneShell";
import type { Page } from "../components/Shell";
import { pickOpenFile, pickSaveFile } from "../lib/files";
import { useApp, useConfirm } from "../store/app";

interface PromptState {
  title: string;
  label: string;
  value: string;
  onConfirm: (value: string) => void;
}

const SOURCE_LABEL: Record<ProfileSummary["source"], string> = {
  capture: "设备保存",
  import: "自有导入",
  "official-import": "官方导入",
  duplicate: "副本",
};

interface Props {
  page: Page;
  onPage: (page: Page) => void;
}

export function ProfilesPage({ page, onPage }: Props) {
  const profiles = useApp((state) => state.profiles);
  const broken = useApp((state) => state.brokenProfiles);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const dataDir = useApp((state) => state.dataDir);
  const portable = useApp((state) => state.portable);
  const sleep = useApp((state) => state.sleep);
  const saveProfile = useApp((state) => state.saveProfile);
  const renameProfile = useApp((state) => state.renameProfile);
  const duplicateProfile = useApp((state) => state.duplicateProfile);
  const deleteProfile = useApp((state) => state.deleteProfile);
  const exportProfile = useApp((state) => state.exportProfile);
  const importProfile = useApp((state) => state.importProfile);
  const applyProfile = useApp((state) => state.applyProfile);
  const restoreProfile = useApp((state) => state.restoreProfile);
  const writeSleep = useApp((state) => state.writeSleep);
  const confirm = useConfirm((state) => state.confirm);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [prompt, setPrompt] = useState<PromptState | null>(null);
  const [sleepDraft, setSleepDraft] = useState<number>(sleep ?? 7);

  useEffect(() => {
    if (sleep !== null) {
      setSleepDraft(sleep);
    }
  }, [sleep]);

  const selected = useMemo(
    () => profiles.find((profile) => profile.id === selectedId) ?? null,
    [profiles, selectedId],
  );

  const disabled = busy !== null;
  const deviceReady = snapshot.state === "ready";

  function ask(options: PromptState): void {
    setPrompt(options);
  }

  async function saveCurrent(): Promise<void> {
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

  async function apply(id: string): Promise<void> {
    const profile = profiles.find((item) => item.id === id);
    const ok = await confirm({
      title: `应用方案「${profile?.name ?? id}」？`,
      body: `${WEBHID_WARNING}\n\n顺序：键位 → 宏 → 灯效 → RGB → 休眠，每一步写后读回。应用前会自动把设备当前状态备份到数据目录；任一阶段失败会停在那里，不自动回滚，可用「恢复备份」回到应用前状态。\n\n这会覆盖设备上对应的全部内容。`,
      confirmLabel: "应用方案",
      danger: true,
    });
    if (ok) {
      await applyProfile(id);
    }
  }

  const submenu = (
    <>
      <div className="pane-menu" role="tablist" aria-label="方案列表">
        {profiles.map((profile) => (
          <button
            key={profile.id}
            type="button"
            className={profile.id === selectedId ? "pane-menu-item is-active" : "pane-menu-item"}
            onClick={() => {
              setSelectedId(profile.id);
            }}
          >
            <span className="pane-menu-name">{profile.name}</span>
            {profile.partial ? <span className="pane-menu-dot" /> : null}
          </button>
        ))}
        {profiles.length === 0 ? (
          <span className="pane-submenu-note">还没有方案</span>
        ) : null}
      </div>
      <div className="pane-submenu-foot">{profiles.length} / 10</div>
    </>
  );

  return (
    <PaneShell page={page} onPage={onPage} submenu={submenu}>
      <div className="pane-toolbar">
        <div className="pane-toolbar-left">
          <span className="pane-title">配置方案</span>
          <Badge variant="light">{profiles.length} / 10</Badge>
          {portable ? <Badge color="teal">便携模式</Badge> : null}
        </div>
        <div className="pane-toolbar-right">
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={disabled}
            onClick={() => {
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
            }}
          >
            导入
          </Button>
          <Button size="compact-sm" disabled={disabled} onClick={() => void saveCurrent()}>
            保存当前为新方案
          </Button>
        </div>
      </div>

      <div className="profiles-body">
        <div className="profiles-table">
          <Table highlightOnHover>
            <Table.Thead>
              <Table.Tr>
                <Table.Th>名称</Table.Th>
                <Table.Th>来源</Table.Th>
                <Table.Th>更新时间</Table.Th>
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
                  <Table.Td>{profile.name}</Table.Td>
                  <Table.Td>{SOURCE_LABEL[profile.source]}</Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed">
                      {profile.updated_at.replace("T", " ").replace("Z", "")}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Badge size="xs" variant="light" color={profile.partial ? "orange" : "teal"}>
                      {profile.partial ? "仅键位" : "完整"}
                    </Badge>
                  </Table.Td>
                </Table.Tr>
              ))}
              {profiles.length === 0 ? (
                <Table.Tr>
                  <Table.Td colSpan={4}>
                    <Text size="xs" c="dimmed">
                      还没有方案。点「保存当前为新方案」把设备当前状态存下来。原生版不伪造官方三项空配置：官方默认项的内容就是设备当前键位，没有独立数据。
                    </Text>
                  </Table.Td>
                </Table.Tr>
              ) : null}
            </Table.Tbody>
          </Table>
        </div>

        <div className="profiles-actions">
          <Stack gap="xs">
            <Text size="sm" fw={600}>
              选中方案
            </Text>
            {selected ? (
              <>
                <Text size="xs" c="dimmed">
                  {selected.name} · {selected.id}
                </Text>
                <Group gap="xs">
                  <Button
                    size="compact-sm"
                    disabled={!deviceReady || disabled}
                    onClick={() => {
                      void apply(selected.id);
                    }}
                  >
                    应用
                  </Button>
                  <Button
                    size="compact-sm"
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
                    size="compact-sm"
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
                    size="compact-sm"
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
                <Button
                  size="compact-sm"
                  variant="subtle"
                  disabled={disabled}
                  onClick={() => {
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
                  }}
                >
                  导出 JSON…
                </Button>
              </>
            ) : (
              <Text size="xs" c="dimmed">
                点表格里的一行选中方案。
              </Text>
            )}

            <Divider my="xs" />

            <Text size="sm" fw={600}>
              恢复应用前备份
            </Text>
            <Text size="xs" c="dimmed">
              每次应用方案前都会自动备份到数据目录的 backups/。点按钮选备份文件恢复；浏览器预览下改为填路径。
            </Text>
            <Button
              size="compact-sm"
              variant="light"
              disabled={!deviceReady || disabled}
              onClick={() => {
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
              }}
            >
              从文件恢复…
            </Button>

            <Divider my="xs" />

            <Text size="sm" fw={600}>
              休眠
            </Text>
            <Group gap="xs" align="flex-end">
              <NumberInput
                size="xs"
                w={120}
                min={0}
                max={255}
                label="分钟（0 = 不休眠）"
                value={sleepDraft}
                disabled={!deviceReady || disabled}
                onChange={(value) => {
                  setSleepDraft(typeof value === "number" ? value : Number(value) || 0);
                }}
              />
              <Button
                size="compact-sm"
                disabled={!deviceReady || disabled}
                onClick={() => {
                  void (async () => {
                    const ok = await confirm({
                      title: "写入休眠时间？",
                      body: `${WEBHID_WARNING}\n\n将把休眠时间设为 ${sleepDraft} 分钟并读回校验。`,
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
            </Group>
            <Text size="xs" c="dimmed">
              当前设备值：{sleep === null ? "—" : `${sleep} 分钟`}
            </Text>

            <Divider my="xs" />

            <Text size="sm" fw={600}>
              设备信息
            </Text>
            {snapshot.device ? (
              <Stack gap={2}>
                <Text size="xs">产品：{snapshot.device.product_name || "NUT108"}</Text>
                <Text size="xs">
                  VID:PID {snapshot.device.vendor_id.toString(16).toUpperCase()}:
                  {snapshot.device.product_id.toString(16).toUpperCase()}
                </Text>
                <Text size="xs">
                  VIA 协议 {snapshot.device.via_protocol} · 固件{" "}
                  {snapshot.device.firmware_version ?? "—"} · {snapshot.device.firmware_kind}
                </Text>
                <Text size="xs" c="dimmed">
                  路径 {snapshot.device.path}
                </Text>
              </Stack>
            ) : (
              <Text size="xs" c="dimmed">
                未连接。厂商 0x21 在 SignalRGB 固件上是 GET_QMK_VERSION，v0.1 只做只读识别，不提供写开关。
              </Text>
            )}

            <Divider my="xs" />

            <Text size="sm" fw={600}>
              数据与安全
            </Text>
            <Text size="xs" c="dimmed">
              数据目录：{dataDir}
            </Text>
            <Text size="xs" c="dimmed">
              方案与备份独立于设备租约加锁，GUI 与 CLI 不会互相覆盖。
            </Text>
            <Text size="xs" c="dimmed">
              {WEBHID_WARNING}
            </Text>
            {broken.length > 0 ? (
              <Text size="xs" c="orange">
                损坏方案（已隔离）：{broken.join("；")}
              </Text>
            ) : null}
          </Stack>
        </div>
      </div>

      <Modal
        opened={prompt !== null}
        onClose={() => {
          setPrompt(null);
        }}
        title={prompt?.title ?? ""}
        centered
      >
        {prompt ? (
          <Stack gap="sm">
            <TextInput
              label={prompt.label}
              value={prompt.value}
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
    </PaneShell>
  );
}
