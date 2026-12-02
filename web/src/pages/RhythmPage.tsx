import { Badge, Button, Select, Slider, Switch, Text } from "@mantine/core";
import { useEffect, useMemo, useState, type ReactNode } from "react";

import {
  RHYTHM_BAND_COUNT,
  RHYTHM_RANGES,
  WEBHID_WARNING,
  type AppSettings,
  type RhythmSettings,
} from "../api/types";
import { PaneShell } from "../components/PaneShell";
import type { Page } from "../components/Shell";
import {
  useApp,
  useConfirm,
} from "../store/app";

interface Props {
  page: Page;
  onPage: (page: Page) => void;
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="control-row">
      <span className="control-label">{label}</span>
      <div className="control-value">{children}</div>
    </div>
  );
}

/** 21 段电平条：0–255 映射到高度，暂停/停止时全 0。 */
function Spectrum({ levels }: { levels: number[] }) {
  const bars = useMemo(
    () =>
      Array.from({ length: RHYTHM_BAND_COUNT }, (_, index) => {
        const value = levels[index] ?? 0;
        return Math.max(2, Math.round((value / 255) * 100));
      }),
    [levels],
  );
  return (
    <div className="rhythm-spectrum" aria-label="21 段电平">
      {bars.map((height, index) => (
        <div className="rhythm-spectrum-slot" key={index}>
          <span className="rhythm-spectrum-bar" style={{ height: `${height}%` }} />
          <span className="rhythm-spectrum-index">{index + 1}</span>
        </div>
      ))}
    </div>
  );
}

export function RhythmPage({ page, onPage }: Props) {
  const settings = useApp((state) => state.settings);
  const rhythm = useApp((state) => state.rhythm);
  const devices = useApp((state) => state.rhythmDevices);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const setRhythm = useApp((state) => state.setRhythm);
  const pauseRhythm = useApp((state) => state.pauseRhythm);
  const resumeRhythm = useApp((state) => state.resumeRhythm);
  const updateSettings = useApp((state) => state.updateSettings);
  const saveAndRestartRhythm = useApp((state) => state.saveAndRestartRhythm);
  const resetSettings = useApp((state) => state.resetSettings);
  const loadRhythmDevices = useApp((state) => state.loadRhythmDevices);
  const confirm = useConfirm((state) => state.confirm);

  const [draft, setDraft] = useState<AppSettings>(settings);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    void loadRhythmDevices();
  }, [loadRhythmDevices]);

  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  const canRun = snapshot.state === "ready" || rhythm.running;
  const controlsDisabled = busy !== null || !canRun;
  const running = rhythm.running && !rhythm.paused;

  const deviceOptions = useMemo(
    () => [
      { value: "", label: "跟随系统默认输出" },
      ...devices.map((device) => ({
        value: device.name,
        label: `${device.name}${device.is_default ? "（默认）" : ""}`,
      })),
    ],
    [devices],
  );

  function changeRhythm(patch: Partial<RhythmSettings>): void {
    setDraft((current) => ({
      ...current,
      rhythm: { ...current.rhythm, ...patch },
    }));
  }

  async function toggleRhythm(on: boolean): Promise<void> {
    if (on && !rhythm.running) {
      const ok = await confirm({
        title: "开始音乐律动？",
        body: `${WEBHID_WARNING}\n\n开始后键盘灯由系统输出回环接管，固件灯效暂时让出；停止或托盘退出会发送 0x26 交还。暂停只冻结灯光，停止才交还固件。`,
        confirmLabel: "开始律动",
      });
      if (!ok) {
        return;
      }
    }
    await setRhythm(on);
  }

  async function restoreDefaults(): Promise<void> {
    const ok = await confirm({
      title: "恢复默认律动设置？",
      body: "将律动参数恢复为固件默认（30 fps / gain 0.6 / desat 0.25 / tilt 16 dB / floor 0 / peak 1），回环设备改为跟随默认输出，并关闭开机自启。不会改动方案、键位或 EEPROM；若律动正在运行，会按默认参数重启一次。",
      confirmLabel: "恢复默认",
    });
    if (!ok) {
      return;
    }
    await resetSettings();
  }

  const stage = (
    <>
      <div className="stage-badges">
        <span>系统输出回环 · 21 段</span>
        <span>
          {rhythm.running
            ? `${rhythm.mode} · 目标 ${rhythm.target_fps} fps`
            : "未启动"}
        </span>
      </div>
      <Spectrum levels={rhythm.levels} />
      <div className="stage-hint">
        {rhythm.paused
          ? "暂停保持：采集线程仍在排空缓冲，不发 HID 帧，键盘保留最后一帧"
          : rhythm.running
            ? "柱子高度取 21 段电平； peak 只压发光亮度，不改变柱高"
            : "启动后柱子随系统输出实时跳动；静音时 0 包/s"}
      </div>
    </>
  );

  const submenu = (
    <>
      <div className="pane-menu" role="tablist" aria-label="律动分区">
        <span className="pane-menu-item is-active">调参与状态</span>
      </div>
      <div className="pane-submenu-note">
        M7：设备选择、参数、启停/暂停、21 段电平与包/s 统计；设置保存后下次启动生效。
      </div>
    </>
  );

  return (
    <PaneShell page={page} onPage={onPage} stage={stage} submenu={submenu}>
      <div className="pane-toolbar">
        <div className="pane-toolbar-left">
          <span className="pane-title">音乐律动</span>
          <Badge color={running ? "teal" : rhythm.paused ? "yellow" : "gray"} variant="light">
            {rhythm.paused ? "已暂停" : rhythm.running ? "运行中" : "已停止"}
          </Badge>
          {dirty ? (
            <Badge color="orange" variant="light">
              设置未保存
            </Badge>
          ) : null}
        </div>
        <div className="pane-toolbar-right">
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            onClick={() => {
              void loadRhythmDevices();
            }}
          >
            重读设备
          </Button>
        </div>
      </div>

      <div className="control-panel">
        <Row label="启停">
          <Switch
            size="md"
            checked={rhythm.running}
            disabled={controlsDisabled}
            onChange={(event) => {
              const checked = event.currentTarget.checked;
              void toggleRhythm(checked);
            }}
            aria-label="音乐律动开关"
          />
          <Button
            size="compact-xs"
            variant="light"
            disabled={!rhythm.running}
            onClick={() => {
              void (rhythm.paused ? resumeRhythm() : pauseRhythm());
            }}
          >
            {rhythm.paused ? "继续" : "暂停"}
          </Button>
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={!rhythm.running}
            onClick={() => {
              void setRhythm(false);
            }}
          >
            停止
          </Button>
        </Row>

        <Row label="状态">
          <span className="control-hint" data-testid="rhythm-stats">
            {rhythm.error
              ? rhythm.error
              : rhythm.running
                ? `${rhythm.fps.toFixed(1)} fps · ${rhythm.packets_per_second.toFixed(0)} 包/s · 累计 ${rhythm.frames_total} 帧 / ${rhythm.packets_total} 包`
                : "启动后由系统输出回环驱动 21 段频谱；静音时 0 包/s"}
          </span>
        </Row>
        <Row label="输出设备">
          <span className="control-hint">{rhythm.device ?? "跟随系统默认输出"}</span>
        </Row>

        <Row label="回环设备">
          <Select
            size="xs"
            w={260}
            data={deviceOptions}
            value={draft.rhythm.device ?? ""}
            onChange={(value) => {
              changeRhythm({ device: value ? value : null });
            }}
            aria-label="回环设备"
          />
          <span className="control-hint">选具体设备后不再随系统默认输出切换</span>
        </Row>

        <Row label={`目标帧率 ${draft.rhythm.fps}`}>
          <Slider
            className="control-slider"
            size="sm"
            {...RHYTHM_RANGES.fps}
            value={draft.rhythm.fps}
            onChange={(value) => {
              changeRhythm({ fps: value });
            }}
          />
          <span className="control-hint">compact ≤30，full ≤10</span>
        </Row>
        <Row label={`灵敏度 gain ${draft.rhythm.gain.toFixed(2)}`}>
          <Slider
            className="control-slider"
            size="sm"
            {...RHYTHM_RANGES.gain}
            value={draft.rhythm.gain}
            onChange={(value) => {
              changeRhythm({ gain: value });
            }}
          />
        </Row>
        <Row label={`去白 desat ${draft.rhythm.desat.toFixed(2)}`}>
          <Slider
            className="control-slider"
            size="sm"
            {...RHYTHM_RANGES.desat}
            value={draft.rhythm.desat}
            onChange={(value) => {
              changeRhythm({ desat: value });
            }}
          />
        </Row>
        <Row label={`低频补偿 tilt ${draft.rhythm.tilt_db.toFixed(0)} dB`}>
          <Slider
            className="control-slider"
            size="sm"
            {...RHYTHM_RANGES.tilt_db}
            value={draft.rhythm.tilt_db}
            onChange={(value) => {
              changeRhythm({ tilt_db: value });
            }}
          />
        </Row>
        <Row label={`噪声下限 floor ${draft.rhythm.floor.toFixed(2)}`}>
          <Slider
            className="control-slider"
            size="sm"
            {...RHYTHM_RANGES.floor}
            value={draft.rhythm.floor}
            onChange={(value) => {
              changeRhythm({ floor: value });
            }}
          />
        </Row>
        <Row label={`发光缩放 peak ${draft.rhythm.peak.toFixed(2)}`}>
          <Slider
            className="control-slider"
            size="sm"
            {...RHYTHM_RANGES.peak}
            value={draft.rhythm.peak}
            onChange={(value) => {
              changeRhythm({ peak: value });
            }}
          />
        </Row>

        <Row label="开机自启">
          <Switch
            size="md"
            checked={draft.autostart}
            onChange={(event) => {
              // React 19 会在事件派发后把 currentTarget 置空；setDraft 的 updater
              // 可能在下一次渲染才执行，所以必须先把 checked 取出来。
              const checked = event.currentTarget.checked;
              setDraft((current) => ({ ...current, autostart: checked }));
            }}
            aria-label="开机自启"
          />
          <Select
            size="xs"
            w={150}
            data={[
              { value: "normal", label: "普通模式" },
              { value: "rhythm", label: "律动模式" },
            ]}
            value={draft.startup_mode}
            onChange={(value) => {
              setDraft((current) => ({
                ...current,
                startup_mode: value === "rhythm" ? "rhythm" : "normal",
              }));
            }}
            aria-label="启动模式"
            disabled={!draft.autostart}
          />
          <span className="control-hint">仅 Windows：写当前用户 Run 项，关闭即删除</span>
        </Row>

        <Row label="保存设置">
          <Button
            size="compact-sm"
            color="nut"
            disabled={!dirty}
            onClick={() => {
              void updateSettings(draft);
            }}
          >
            保存
          </Button>
          <Button
            size="compact-sm"
            color="nut"
            variant="light"
            disabled={!dirty || !rhythm.running || busy !== null}
            onClick={() => {
              void saveAndRestartRhythm(draft);
            }}
            aria-label="保存并重启律动"
          >
            保存并重启
          </Button>
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={!dirty}
            onClick={() => {
              setDraft(settings);
            }}
          >
            放弃改动
          </Button>
          <Button
            size="compact-xs"
            variant="subtle"
            color="orange"
            disabled={busy !== null}
            onClick={() => {
              void restoreDefaults();
            }}
            aria-label="恢复默认设置"
          >
            恢复默认
          </Button>
          <span className="control-hint">运行中改参数后点「保存并重启」才会立即生效</span>
        </Row>

        <Row label="说明">
          <Text size="xs" c="dimmed" className="control-note">
            暂停保持最后一帧且包/s 为 0；停止发 0x26 把灯效交还固件。断连不会自动续播。
            开机自启 + 律动模式会在设备就绪后自动进入律动，失败只提示一次。
          </Text>
        </Row>
      </div>
    </PaneShell>
  );
}
