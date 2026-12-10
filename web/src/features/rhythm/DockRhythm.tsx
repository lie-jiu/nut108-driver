import { useEffect, useMemo, useState } from "react";

import { RHYTHM_RANGES, type AppSettings } from "../../api/types";
import { useDirtyMarker } from "../../lib/useDirtyMarker";
import { DockRow } from "../../layout/Dock";
import { useApp, useConfirm } from "../../store/app";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { Select } from "../../ui/Select";
import { Slider } from "../../ui/Slider";
import { RhythmLivePanel } from "./RhythmLivePanel";

/** 律动上下文：实时状态 + 频谱（固定 240px）+ 音频响应 + 频谱塑形 + 保存参数。 */
export function DockRhythm() {
  const settings = useApp((state) => state.settings);
  const devices = useApp((state) => state.rhythmDevices);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const loadRhythmDevices = useApp((state) => state.loadRhythmDevices);
  const updateSettings = useApp((state) => state.updateSettings);
  const saveAndRestartRhythm = useApp((state) => state.saveAndRestartRhythm);
  const resetSettings = useApp((state) => state.resetSettings);
  const confirm = useConfirm((state) => state.confirm);

  const [draft, setDraft] = useState<AppSettings>(settings);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    // 回环设备枚举走 WASAPI COM，等到真正切到律动上下文再做，别拖慢首屏 3D。
    void loadRhythmDevices();
  }, [loadRhythmDevices]);

  const deviceReady = snapshot.state === "ready";
  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);

  const deviceOptions = useMemo(
    () => [
      { value: "__default__", label: "跟随系统默认输出" },
      ...devices.map((device) => ({
        value: device.name,
        label: `${device.name}${device.is_default ? "（默认）" : ""}`,
      })),
    ],
    [devices],
  );

  // 草稿是组件局部 state，切走即丢：卸载时把脏点一并清掉。
  useDirtyMarker("rhythm", dirty, false);

  function changeRhythm(patch: Partial<AppSettings["rhythm"]>): void {
    setDraft((current) => ({
      ...current,
      rhythm: { ...current.rhythm, ...patch },
    }));
  }

  async function save(restart: boolean): Promise<void> {
    if (!dirty) {
      return;
    }
    if (restart && useApp.getState().rhythm.running) {
      if (await saveAndRestartRhythm(draft)) {
        setDraft(useApp.getState().settings);
      }
      return;
    }
    if (await updateSettings(draft)) {
      setDraft(useApp.getState().settings);
    }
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
    setDraft(useApp.getState().settings);
  }

  return (
    <DockRow
      center
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <span className="text-xs text-ink-2">{dirty ? "有未保存的改动" : "参数已同步"}</span>
            <span className="text-xs text-faint">
              {rhythmRunning ? "改完点「保存并重启」生效" : "启动律动时读取参数"}
            </span>
          </div>
          <Button
            variant="subtle"
            size="md"
            disabled={!dirty}
            data-testid="rhythm-discard"
            onClick={() => {
              setDraft(settings);
            }}
          >
            放弃改动
          </Button>
          <Button
            variant="subtle"
            size="md"
            disabled={busy !== null}
            data-testid="rhythm-restore-defaults"
            aria-label="恢复默认设置"
            onClick={() => {
              void restoreDefaults();
            }}
          >
            恢复默认
          </Button>
          <Button
            variant="primary"
            size="lg"
            disabled={busy !== null || !dirty}
            data-testid="rhythm-save"
            onClick={() => {
              void save(rhythmRunning);
            }}
          >
            {rhythmRunning ? "保存并重启" : "保存参数"}
          </Button>
        </>
      }
    >
      <RhythmLivePanel busy={busy !== null} deviceReady={deviceReady} />

      <Field
        label="音频响应"
        className="w-56"
        testId="rhythm-response"
        dense
        help="回环设备决定频谱来源；目标帧率是每秒钟推送多少次，灵敏度把输入电平放大，越高越容易亮满。运行中改完要点「保存并重启」才生效。"
      >
        <Select
          value={draft.rhythm.device ?? "__default__"}
          options={deviceOptions}
          ariaLabel="回环设备"
          testId="rhythm-device-select"
          disabled={busy !== null}
          onChange={(value) => {
            changeRhythm({ device: value === "__default__" ? null : value });
          }}
        />
        <Slider
          value={draft.rhythm.fps}
          {...RHYTHM_RANGES.fps}
          ariaLabel="目标帧率"
          testId="rhythm-fps"
          onChange={(value) => {
            changeRhythm({ fps: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">目标帧率</span>
          <span className="num text-ink-2">{draft.rhythm.fps} fps</span>
        </span>
        <Slider
          value={draft.rhythm.gain}
          {...RHYTHM_RANGES.gain}
          ariaLabel="灵敏度 gain"
          testId="rhythm-gain"
          onChange={(value) => {
            changeRhythm({ gain: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">灵敏度</span>
          <span className="num text-ink-2">{draft.rhythm.gain.toFixed(2)}</span>
        </span>
      </Field>

      <Field
        label="频谱塑形"
        className="w-64"
        testId="rhythm-shaping"
        dense
        help="低频补偿 tilt：低音增益（dB）；噪声下限 floor：低于它的电平按静音处理；发光缩放 peak：整体亮度系数；去饱和 desat：高频段越亮越偏白。"
      >
        <Slider
          value={draft.rhythm.tilt_db}
          {...RHYTHM_RANGES.tilt_db}
          ariaLabel="低频补偿 tilt"
          testId="rhythm-tilt"
          onChange={(value) => {
            changeRhythm({ tilt_db: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">低频补偿</span>
          <span className="num text-ink-2">{draft.rhythm.tilt_db.toFixed(0)} dB</span>
        </span>
        <Slider
          value={draft.rhythm.floor}
          {...RHYTHM_RANGES.floor}
          ariaLabel="噪声下限 floor"
          testId="rhythm-floor"
          onChange={(value) => {
            changeRhythm({ floor: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">噪声下限</span>
          <span className="num text-ink-2">{draft.rhythm.floor.toFixed(2)}</span>
        </span>
        <Slider
          value={draft.rhythm.peak}
          {...RHYTHM_RANGES.peak}
          ariaLabel="发光缩放 peak"
          testId="rhythm-peak"
          onChange={(value) => {
            changeRhythm({ peak: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">发光缩放</span>
          <span className="num text-ink-2">{draft.rhythm.peak.toFixed(2)}</span>
        </span>
        <Slider
          value={draft.rhythm.desat}
          {...RHYTHM_RANGES.desat}
          ariaLabel="去饱和 desat"
          testId="rhythm-desat"
          onChange={(value) => {
            changeRhythm({ desat: value });
          }}
        />
        <span className="flex items-baseline justify-between gap-2 text-xs leading-tight">
          <span className="text-faint">去饱和</span>
          <span className="num text-ink-2">{draft.rhythm.desat.toFixed(2)}</span>
        </span>
      </Field>
    </DockRow>
  );
}
