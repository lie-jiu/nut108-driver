import { useEffect, useState, type ReactNode } from "react";

import { WEBHID_WARNING, type AppSettings } from "../../api/types";
import { isThemeId, THEME_IDS, THEMES, type ThemeDefinition } from "../../lib/theme";
import { useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Drawer } from "../../ui/Drawer";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { DockDevice } from "../device/DockDevice";
import { DfuPage } from "../device/DfuPage";
import { PaintPresets } from "../paint/PaintPresets";
import { SETTINGS_SECTIONS, type SettingsSection } from "./sections";

type SectionKey = SettingsSection;

const SECTIONS = SETTINGS_SECTIONS;

function SectionHead({ title, desc }: { title: string; desc: string }) {
  return (
    <div className="mb-4 flex flex-col gap-1">
      <h2 className="text-xl text-ink">{title}</h2>
      <p className="text-sm text-muted">{desc}</p>
    </div>
  );
}

/** 主题选项：4 色小卡先给出观感，再读名字，不必逐个点开试。 */
function ThemeOption({ theme }: { theme: ThemeDefinition }) {
  return (
    <span className="flex items-center gap-2">
      <span className="flex items-center gap-0.5" aria-hidden="true">
        {theme.swatches.map((color) => (
          <span
            key={color}
            className="h-3 w-3 rounded-xs border border-stroke-strong"
            style={{ background: color }}
          />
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
    <div className="flex flex-wrap items-center justify-between gap-3 border-b border-stroke py-3 last:border-b-0">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="text-sm text-ink">{label}</span>
        {hint ? <span className="text-xs text-faint">{hint}</span> : null}
      </div>
      <div className="flex items-center gap-2">{children}</div>
    </div>
  );
}

/** 设置抽屉：通用 / 自启 / 上色预设 / 设备 / 刷机 / 关于 / 许可。 */
export function SettingsDrawer({
  open,
  onClose,
  section,
  onSectionChange,
}: {
  open: boolean;
  onClose: () => void;
  section: SectionKey;
  onSectionChange: (section: SectionKey) => void;
}) {
  const settings = useApp((state) => state.settings);
  const version = useApp((state) => state.version);
  const dataDir = useApp((state) => state.dataDir);
  const portable = useApp((state) => state.portable);
  const platform = useApp((state) => state.platform);
  // 自启的实现与文案都分平台：Windows 写 HKCU 的 Run 项，Linux 写
  // `~/.config/autostart/*.desktop`。旧后端没有 platform 字段时按 Windows 处理。
  const onLinux = platform === "linux";
  const busy = useApp((state) => state.busy);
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

  const [startupDraft, setStartupDraft] = useState<AppSettings>(settings);

  useEffect(() => {
    setStartupDraft(settings);
  }, [settings]);

  const disabled = busy !== null;
  const startupDirty = JSON.stringify(startupDraft) !== JSON.stringify(settings);

  async function saveStartup(): Promise<void> {
    if (await updateSettings(startupDraft)) {
      setStartupDraft(useApp.getState().settings);
    }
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

  return (
    <Drawer
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          onClose();
        }
      }}
      title="设置"
      description="本机偏好、上色预设与设备维护；模式配置在底栏"
      testId="settings-drawer"
      widthClass="w-[min(980px,96vw)]"
    >
      <div className="flex h-full min-h-0">
        <nav
          className="flex w-48 shrink-0 flex-col gap-1 border-r border-stroke p-3"
          aria-label="设置分区"
        >
          {SECTIONS.map((item) => (
            <button
              key={item.key}
              type="button"
              className={`flex flex-col rounded-sm px-3 py-2 text-left transition-colors duration-[var(--dur-fast)] ${
                section === item.key
                  ? "bg-accent-soft text-accent"
                  : "text-ink-2 hover:bg-surface-2 hover:text-ink"
              }`}
              data-testid={`settings-nav-${item.key}`}
              aria-current={section === item.key ? "page" : undefined}
              onClick={() => {
                onSectionChange(item.key);
              }}
            >
              <span className="text-sm">{item.label}</span>
              <small className="text-xs text-faint">{item.hint}</small>
            </button>
          ))}
          <div className="mt-auto flex flex-col gap-0.5 px-3 py-2 text-xs text-faint">
            <span className="num">v{version || "—"}</span>
            <span>{portable ? "便携模式" : "安装模式"}</span>
          </div>
        </nav>

        <div
          className={`min-w-0 flex-1 ${
            section === "flash" ? "flex flex-col overflow-hidden" : "overflow-y-auto"
          } p-5`}
        >
          {section === "general" ? (
            <section data-testid="settings-section-general">
              <SectionHead
                title="通用设置"
                desc="只影响本机的视图与操作偏好，不会写入键盘，也不会改动上色预设。"
              />
              <Row label="键盘视图" hint="3D 不可用或渲染失败时自动退回 2D，功能不丢">
                <div className="flex items-center rounded-sm border border-stroke p-0.5" role="group" aria-label="键盘视图">
                  {(["3d", "2d"] as const).map((mode) => (
                    <button
                      key={mode}
                      type="button"
                      aria-pressed={viewMode === mode}
                      data-testid={`settings-view-${mode}`}
                      className="h-7 rounded-xs px-3 text-xs text-ink-2 transition-colors duration-[var(--dur-fast)] hover:text-ink aria-pressed:bg-accent-soft aria-pressed:text-accent"
                      onClick={() => {
                        setViewMode(mode);
                      }}
                    >
                      {mode === "3d" ? "3D 模型" : "2D 平面"}
                    </button>
                  ))}
                </div>
              </Row>
              <Row label="减少动效" hint="关闭相机缓动、转盘回弹与灯效脉冲">
                <Switch
                  checked={reduceMotion}
                  onChange={setReduceMotion}
                  label="减少动效"
                  showLabel={false}
                  testId="settings-reduce-motion"
                />
              </Row>
              <Row label="选中键自动聚焦" hint="选中键帽后相机平滑拉近；关掉后只打开右侧功能列表">
                <Switch
                  checked={autoFocus}
                  onChange={setAutoFocus}
                  label="选中键自动聚焦"
                  showLabel={false}
                  testId="settings-auto-focus"
                />
              </Row>
              <Row label="画布操作提示" hint="在模型下方显示当前可做的操作">
                <Switch
                  checked={showHints}
                  onChange={setShowHints}
                  label="画布操作提示"
                  showLabel={false}
                  testId="settings-show-hints"
                />
              </Row>
              <Row label="界面主题" hint="只换本机配色，3D 外壳与灯光会跟着冷暖变化">
                <div className="flex items-center rounded-sm border border-stroke p-0.5" role="group" aria-label="界面主题">
                  {THEME_IDS.map((id) => (
                    <button
                      key={id}
                      type="button"
                      aria-pressed={themeId === id}
                      data-testid={`settings-theme-${id}`}
                      className="h-8 rounded-xs px-3 text-xs text-ink-2 transition-colors duration-[var(--dur-fast)] hover:text-ink aria-pressed:bg-accent-soft aria-pressed:text-accent"
                      onClick={() => {
                        if (isThemeId(id)) {
                          setThemeId(id);
                        }
                      }}
                    >
                      <ThemeOption theme={THEMES[id]} />
                    </button>
                  ))}
                </div>
              </Row>
              <div className="mt-4 flex flex-wrap items-center gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  data-testid="reset-preferences"
                  onClick={resetPreferences}
                >
                  恢复界面默认
                </Button>
                <span className="text-xs text-faint">
                  清除本机保存的主题、视图、上下文与动效偏好。
                </span>
              </div>
            </section>
          ) : null}

          {section === "startup" ? (
            <section data-testid="settings-section-startup">
              <SectionHead
                title="开机自启"
                desc={
                  onLinux
                    ? "登录桌面后自动启动 NUT108；不需要 root，也不写系统级目录。"
                    : "登录 Windows 后自动启动 NUT108；不需要管理员权限。"
                }
              />
              <Row label="开机自启" hint="登录后自动启动；关闭开关并保存即删除启动项">
                <Switch
                  checked={startupDraft.autostart}
                  onChange={(checked) => {
                    setStartupDraft((current) => ({ ...current, autostart: checked }));
                  }}
                  label="开机自启"
                  showLabel={false}
                  testId="startup-autostart"
                />
                <Badge tone={startupDirty ? "warning" : "neutral"}>
                  {startupDirty ? "未保存" : "已同步"}
                </Badge>
              </Row>
              <Row label="启动模式" hint="律动模式会等设备就绪后自动进入音乐律动">
                <Select
                  value={startupDraft.startup_mode}
                  options={[
                    { value: "normal", label: "普通模式" },
                    { value: "rhythm", label: "律动模式" },
                  ]}
                  ariaLabel="启动模式"
                  testId="startup-mode"
                  disabled={!startupDraft.autostart}
                  className="w-40"
                  onChange={(value) => {
                    setStartupDraft((current) => ({
                      ...current,
                      startup_mode: value === "rhythm" ? "rhythm" : "normal",
                    }));
                  }}
                />
              </Row>
              <div className="mt-4 flex flex-wrap items-center gap-2">
                <Button
                  variant="primary"
                  size="sm"
                  disabled={!startupDirty || disabled}
                  data-testid="startup-save"
                  onClick={() => {
                    void saveStartup();
                  }}
                >
                  保存设置
                </Button>
                <Button
                  variant="subtle"
                  size="sm"
                  disabled={!startupDirty}
                  onClick={() => {
                    setStartupDraft(settings);
                  }}
                >
                  放弃改动
                </Button>
                <Button
                  variant="subtle"
                  size="sm"
                  disabled={disabled}
                  onClick={() => {
                    void resetAppSettings();
                  }}
                >
                  恢复默认
                </Button>
              </div>

              <div className="card mt-5">
                <div className="mb-2 text-sm text-ink">权限说明</div>
                <ul className="flex list-disc flex-col gap-1 pl-5 text-xs text-ink-2">
                  {onLinux ? (
                    <>
                      <li>
                        只写 <code>~/.config/autostart/nut108d.desktop</code>
                        （遵循 <code>$XDG_CONFIG_HOME</code>），属于当前用户范围，不需要 root。
                      </li>
                      <li>关闭「开机自启」并保存即删除该文件，不残留 systemd 服务。</li>
                      <li>
                        常驻进程也交给了 systemd（<code>systemctl --user stop nut108d</code>
                        可退出），关闭窗口不会打断设备与律动。
                      </li>
                    </>
                  ) : (
                    <>
                      <li>
                        只写 <code>HKCU\Software\Microsoft\Windows\CurrentVersion\Run</code>
                        ，属于当前用户范围，不请求管理员权限。
                      </li>
                      <li>关闭「开机自启」并保存会删除对应注册表项，不残留服务或计划任务。</li>
                      <li>
                        仅 Windows 生效。首次启动时如果设备未插好，应用会留在预览状态，不会反复弹窗。
                      </li>
                    </>
                  )}
                  <li>启动模式选「律动」时，后台音频采集会在设备就绪后启动；失败只提示一次。</li>
                </ul>
              </div>

              <div className="mt-4 flex items-center gap-2 text-xs text-faint">
                <span>当前保存值</span>
                <code className="text-ink-2">
                  {settings.autostart
                    ? `已开启 · ${settings.startup_mode === "rhythm" ? "律动模式" : "普通模式"}`
                    : "已关闭"}
                </code>
              </div>
            </section>
          ) : null}

          {section === "presets" ? (
            <section data-testid="settings-section-presets">
              <SectionHead
                title="上色预设"
                desc="把逐键上色的锁定格与颜色存成本机预设，随时应用；只保存你锁定的键，不读设备 RGB，也不会把灯效颜色读进去。"
              />
              <PaintPresets />
            </section>
          ) : null}

          {section === "device" ? (
            <section data-testid="settings-section-device">
              <SectionHead
                title="设备"
                desc="休眠、灯色只读预览与固件能力；方向键装饰灯已拆成舞台上的独立浮层。"
              />
              <DockDevice />
            </section>
          ) : null}

          {section === "flash" ? (
            <section className="flex min-h-0 flex-1 flex-col" data-testid="settings-section-flash">
              <DfuPage embedded />
            </section>
          ) : null}

          {section === "about" ? (
            <section data-testid="settings-section-about">
              <SectionHead
                title="关于 NUT108"
                desc="社区维护的 NUT108 键盘主机侧驱动：改键、灯效、宏、逐键上色与音乐律动。"
              />
              <div className="mb-4 flex items-center gap-3">
                <span
                  aria-hidden="true"
                  className="flex h-10 w-10 items-center justify-center rounded-sm bg-accent font-brand text-lg font-medium text-accent-ink"
                >
                  N
                </span>
                <div className="flex flex-col">
                  <b className="text-sm text-ink">NUT108 Driver</b>
                  <span className="num text-xs text-faint">
                    版本 {version ? `v${version}` : "—"} · GPL-3.0-or-later
                  </span>
                </div>
              </div>
              <dl className="flex flex-col gap-2 text-sm">
                <div className="flex justify-between gap-4 border-b border-stroke pb-2">
                  <dt className="text-faint">作者</dt>
                  <dd className="text-ink">lie-jiu</dd>
                </div>
                <div className="flex justify-between gap-4 border-b border-stroke pb-2">
                  <dt className="text-faint">源码</dt>
                  <dd>
                    <a
                      className="text-accent hover:underline"
                      href="https://github.com/lie-jiu/nut108-driver"
                      target="_blank"
                      rel="noreferrer"
                    >
                      github.com/lie-jiu/nut108-driver
                    </a>
                  </dd>
                </div>
                <div className="flex justify-between gap-4 border-b border-stroke pb-2">
                  <dt className="text-faint">数据目录</dt>
                  <dd className="truncate text-ink">{dataDir || "—"}</dd>
                </div>
                <div className="flex justify-between gap-4">
                  <dt className="text-faint">运行模式</dt>
                  <dd className="text-ink">{portable ? "便携模式" : "安装模式"}</dd>
                </div>
              </dl>

              <div className="card mt-5">
                <div className="mb-2 text-sm text-ink">致谢</div>
                <ul className="flex list-disc flex-col gap-1 pl-5 text-xs text-ink-2">
                  <li>
                    <b>VIA / the-via/app</b>：3D 外壳与键帽几何、键码目录口径（GPL-3.0）。
                  </li>
                  <li>
                    <b>QMK</b>：键码、灯效与宏协议的事实标准。
                  </li>
                  <li>
                    <b>Tauri、React、React Three Fiber、Drei、Tailwind CSS、Radix UI、Zustand</b>
                    ：桌面宿主与界面技术栈。
                  </li>
                  <li>
                    <b>Motrix、Gopeed、Clash Verge Rev</b>：设置界面的分组、留白与就地编辑参考。
                  </li>
                  <li>以及所有提交 issue、帮忙在真机上复验的 NUT108 用户。</li>
                </ul>
              </div>
              <p className="mt-4 text-xs text-faint">
                本项目与 NUT108 键盘厂商无隶属关系；固件与协议行为以实机读回为准。
              </p>
            </section>
          ) : null}

          {section === "license" ? (
            <section data-testid="settings-section-license">
              <SectionHead
                title="开源使用说明"
                desc="使用、分发与修改本项目前，请先阅读许可证与使用条款。"
              />
              <div className="mb-4 flex flex-col gap-2">
                <Badge tone="accent">GPL-3.0-or-later</Badge>
                <span className="text-sm text-ink-2">
                  本项目以 GNU General Public License v3.0 或更高版本发布。分发修改版时必须
                  提供对应源码，并保留同样的许可证。
                </span>
              </div>

              <div className="card mb-4">
                <div className="mb-2 text-sm text-ink">源码与许可证</div>
                <ul className="flex list-disc flex-col gap-1 pl-5 text-xs text-ink-2">
                  <li>
                    源码地址：
                    <a
                      className="text-accent hover:underline"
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
                      className="text-accent hover:underline"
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

              <div className="card">
                <div className="mb-2 text-sm text-ink">使用条款</div>
                <ol className="flex list-decimal flex-col gap-1 pl-5 text-xs text-ink-2">
                  <li>
                    本软件按「现状」提供，不附带任何明示或暗示担保；写键位、灯效、宏与
                    EEPROM 存在磨损和数据丢失风险，请先备份键位并谨慎操作。
                  </li>
                  <li>
                    不要同时打开官方网页驱动或其他 WebHID 工具。WebHID 句柄不参与文件租约，
                    两边同时写会互相覆盖；本应用所有写操作都会先弹出确认框。
                  </li>
                  <li>
                    音乐律动只读取系统输出回环，不录音、不上传；停止或退出应用会把灯效交还固件。
                  </li>
                  <li>本项目是社区驱动，不代表键盘厂商；因刷写非官方固件造成的损坏需自行承担。</li>
                  <li>转载、二次开发请保留作者署名、许可证与源码地址，不要移除界面中的开源说明。</li>
                </ol>
              </div>
              <p className="mt-4 text-xs text-faint">{WEBHID_WARNING}</p>
            </section>
          ) : null}
        </div>
      </div>
    </Drawer>
  );
}
