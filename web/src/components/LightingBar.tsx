import { Badge, Button, Group, Popover, Select, Slider, Switch, Text } from "@mantine/core";
import { useEffect, useMemo, useRef, useState } from "react";

import {
  LIGHTING_RANGES,
  RHYTHM_RANGES,
  type AppSettings,
  type HsColor,
  type LightingState,
} from "../api/types";
import { findKeyByIndex, useApp, useConfirm } from "../store/app";
import { useWorkspace } from "../store/workspace";
import { hsToCss } from "../lib/layout";
import { buildPaintLayer } from "../lib/paintLayer";
import { SparkIcon } from "./icons";
import {
  effectOfMode,
  lightingModeFromEffect,
  lightingModeLabel,
  type LightingModeKey,
  type LightingModeOption,
} from "../lib/lightingModes";
import { Spectrum } from "./Spectrum";

interface Props {
  mode: LightingModeKey;
  modes: LightingModeOption[];
  onModeChange: (mode: LightingModeKey) => void;
}

/**
 * Mantine v9 的滑条轨道底色画在 `.mantine-Slider-track::before` 上，
 * 内联 background 会被它盖住，所以渐变要走 CSS 类（见 styles.css 的 .is-hue / .is-sat）。
 */
function MiniSlider({
  label,
  value,
  min,
  max,
  step,
  disabled,
  hue,
  satEnd,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  disabled?: boolean;
  /** 色相条：整条彩虹渐变。 */
  hue?: boolean;
  /** 饱和度条：从灰渐变到该色相的全饱和色。 */
  satEnd?: string;
  onChange: (value: number) => void;
}) {
  const className = ["lb-mini", hue ? "is-hue" : "", satEnd ? "is-sat" : ""]
    .filter(Boolean)
    .join(" ");
  return (
    <div
      className={className}
      {...(satEnd ? { style: { "--sat-end": satEnd } as React.CSSProperties } : {})}
    >
      <span className="lb-mini-label">{label}</span>
      <Slider
        className="lb-mini-slider"
        size="xs"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled === true}
        onChange={onChange}
        aria-label={label}
        {...(hue || satEnd ? { styles: { bar: { background: "transparent" } } } : {})}
      />
    </div>
  );
}

const PAINT_PRESETS: HsColor[] = [
  { h: 0, s: 235 },
  { h: 20, s: 235 },
  { h: 36, s: 235 },
  { h: 56, s: 235 },
  { h: 90, s: 230 },
  { h: 128, s: 225 },
  { h: 168, s: 225 },
  { h: 196, s: 230 },
  { h: 222, s: 230 },
  { h: 246, s: 220 },
];

/** 装饰灯预览色：硬件无读回，纯本地示意，绝不写设备。 */
const ARROW_LIGHT_SWATCHES = [
  { value: "#3ad9ef", label: "青（默认）" },
  { value: "#ff4d4f", label: "红" },
  { value: "#3ddc84", label: "绿" },
  { value: "#4a7dff", label: "蓝" },
  { value: "#c04bff", label: "紫" },
  { value: "#ffffff", label: "白" },
  { value: "#000000", label: "关" },
] as const;

const FALLBACK_LIGHTING: LightingState = {
  effect: 2,
  brightness: 127,
  speed: 51,
  color: { h: 8, s: 220 },
};

/**
 * 律动实时面板：唯一订阅完整 `rhythm` 的地方。
 *
 * 后端每 100 ms 推一次 21 段电平，`rhythm` 对象因此每 100 ms 换新。
 * 把这块单独拆出来，整栏（Slider/Select/Popover）就不会跟着 10 Hz 重建。
 * 只在律动模式挂载——切到灯效/涂色时连订阅都没有。
 */
function RhythmLivePanel({
  busy,
  deviceReady,
  onModeChange,
}: {
  busy: boolean;
  deviceReady: boolean;
  onModeChange: (mode: LightingModeKey) => void;
}) {
  const rhythm = useApp((state) => state.rhythm);
  const setRhythm = useApp((state) => state.setRhythm);
  const pauseRhythm = useApp((state) => state.pauseRhythm);
  const resumeRhythm = useApp((state) => state.resumeRhythm);
  const confirm = useConfirm((state) => state.confirm);

  async function toggleRhythm(on: boolean): Promise<void> {
    // 用 getState 读最新值：事件回调不把整个 rhythm 对象拖进依赖。
    if (on && !useApp.getState().rhythm.running) {
      const ok = await confirm({
        title: "开始音乐律动？",
        body: `开始后键盘灯由系统输出回环接管，固件灯效暂时让出；停止或退出应用会发送 0x26 交还。暂停只冻结灯光，停止才交还固件。`,
        confirmLabel: "开始律动",
      });
      if (!ok) {
        return;
      }
    }
    await setRhythm(on);
    if (on) {
      onModeChange("rhythm");
    }
  }

  return (
    <div className="lb-block lb-rhythm-live">
      <div className="lb-block-title">
        实时状态
        <Badge
          color={rhythm.running ? (rhythm.paused ? "yellow" : "teal") : "gray"}
          variant="light"
        >
          {rhythm.paused ? "已暂停" : rhythm.running ? "运行中" : "已停止"}
        </Badge>
      </div>
      <Spectrum compact levels={rhythm.levels} />
      <div className="lb-stats" data-testid="rhythm-stats">
        {rhythm.error
          ? rhythm.error
          : rhythm.running
            ? `${rhythm.fps.toFixed(1)} fps · ${rhythm.packets_per_second.toFixed(0)} 包/s · 累计 ${rhythm.frames_total.toLocaleString("zh-CN")} 帧${rhythm.paused ? "（已暂停，键盘保留最后一帧）" : ""}`
            : "启动后由系统输出回环驱动 21 段频谱；静音时 0 包/s"}
      </div>
      <div className="lb-inline-actions">
        <Switch
          size="sm"
          checked={rhythm.running}
          disabled={busy || (!rhythm.running && !deviceReady)}
          onChange={(event) => {
            void toggleRhythm(event.currentTarget.checked);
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
      </div>
    </div>
  );
}

/**
 * 底部灯效设置栏。所有模式互斥，只渲染当前模式的一份配置；
 * 切换时整个配置区重新挂载并做一次淡入/位移动画，不会留下旧控件。
 */
export function LightingBar({ mode, modes, onModeChange }: Props) {
  const lighting = useApp((state) => state.lighting);
  const rgb = useApp((state) => state.rgb);
  const rgbReadOnly = useApp((state) => state.rgbReadOnly);
  const layout = useApp((state) => state.layout);
  // 只订阅 running 布尔：完整 rhythm（levels/fps/…）由 RhythmLivePanel 自己订阅。
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const settings = useApp((state) => state.settings);
  const devices = useApp((state) => state.rhythmDevices);
  const snapshot = useApp((state) => state.snapshot);
  const capabilities = useApp((state) => state.capabilities);
  const deviceColors = useApp((state) => state.deviceColors);
  const deviceStatus = useApp((state) => state.deviceStatus);
  const ledPreview = useApp((state) => state.ledPreview);
  const setLedPreview = useApp((state) => state.setLedPreview);
  const readDeviceColors = useApp((state) => state.readDeviceColors);
  const busy = useApp((state) => state.busy);
  const applyLighting = useApp((state) => state.applyLighting);
  const applyRgb = useApp((state) => state.applyRgb);
  const applyPaintLayer = useApp((state) => state.applyPaintLayer);
  const clearPaintLayer = useApp((state) => state.clearPaintLayer);
  const readRgb = useApp((state) => state.readRgb);
  const loadRhythmDevices = useApp((state) => state.loadRhythmDevices);
  const setRhythm = useApp((state) => state.setRhythm);
  const updateSettings = useApp((state) => state.updateSettings);
  const saveAndRestartRhythm = useApp((state) => state.saveAndRestartRhythm);
  const resetSettings = useApp((state) => state.resetSettings);
  const pulseArrowLight = useApp((state) => state.pulseArrowLight);
  const notify = useApp((state) => state.notify);
  const confirm = useConfirm((state) => state.confirm);

  const selectedKey = useWorkspace((state) => state.selectedKey);
  const effectsExpanded = useWorkspace((state) => state.effectsExpanded);
  const setEffectsExpanded = useWorkspace((state) => state.setEffectsExpanded);
  const arrowLightColor = useWorkspace((state) => state.arrowLightColor);
  const setArrowLightColor = useWorkspace((state) => state.setArrowLightColor);
  const previewGain = useWorkspace((state) => state.previewGain);
  const setPreviewGain = useWorkspace((state) => state.setPreviewGain);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const setRgbDraft = useWorkspace((state) => state.setRgbDraft);
  const paintColor = useWorkspace((state) => state.paintColor);
  const setPaintColor = useWorkspace((state) => state.setPaintColor);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const setPaintEnabled = useWorkspace((state) => state.setPaintEnabled);
  const unlockKey = useWorkspace((state) => state.unlockKey);
  const rgbRecord = useWorkspace((state) => state.rgbRecord);
  const setRgbRecord = useWorkspace((state) => state.setRgbRecord);
  const paintKey = useWorkspace((state) => state.paintKey);
  const fillRgb = useWorkspace((state) => state.fillRgb);
  const clearRgb = useWorkspace((state) => state.clearRgb);

  const [draft, setDraft] = useState<LightingState | null>(lighting);
  const [rhythmDraft, setRhythmDraft] = useState<AppSettings>(settings);
  const lastPaintKey = useRef("");

  const modeKind = mode === "rhythm" || mode === "paint" ? mode : "effect";
  const activeEffect = effectOfMode(mode) ?? draft?.effect ?? FALLBACK_LIGHTING.effect;
  const isSolid = activeEffect === 2;
  const deviceReady = snapshot.state === "ready";
  const disabled = !deviceReady || busy !== null;
  const arrowSupported = capabilities?.supports_arrow_light === true;
  const readbackSupported = capabilities?.supports_led_readback === true;

  useEffect(() => {
    setDraft(lighting);
  }, [lighting]);

  useEffect(() => {
    const effect = effectOfMode(mode);
    if (effect === null) {
      return;
    }
    setDraft((current) => ({
      ...(current ?? lighting ?? FALLBACK_LIGHTING),
      effect,
    }));
  }, [mode, lighting]);

  useEffect(() => {
    setRhythmDraft(settings);
  }, [settings]);

  useEffect(() => {
    // 只做首次种子：上色层是主机侧真相，后续设备读回不覆盖用户草稿。
    if (rgb && !useWorkspace.getState().rgbDraft) {
      setRgbDraft(rgb);
    }
  }, [rgb, setRgbDraft]);

  useEffect(() => {
    // 回环设备枚举走 WASAPI COM，等到真正切到律动模式再做，别拖慢首屏 3D。
    if (modeKind === "rhythm") {
      void loadRhythmDevices();
    }
  }, [modeKind, loadRhythmDevices]);

  const dirtyRhythm = JSON.stringify(rhythmDraft) !== JSON.stringify(settings);
  const selected = findKeyByIndex(layout, selectedKey);
  const recordIsWritable = rgbRecord === 0;
  const supportsPaintLayer = capabilities?.supports_paint_layer === true;

  // 上色层只在固件支持时下发；mask/颜色按 147 格草稿压成 130 逻辑灯。
  const paintWire = useMemo(
    () => (rgbDraft && layout ? buildPaintLayer(layout, paintLocked, rgbDraft) : null),
    [layout, paintLocked, rgbDraft],
  );

  useEffect(() => {
    // 律动推流期间 actor 处于 servicing；上色层仍可写（actor 串行插在帧间）。
    const writable =
      snapshot.state === "ready" || snapshot.state === "servicing";
    if (!supportsPaintLayer || !paintWire || !writable) {
      if (snapshot.state === "disconnected" || snapshot.state === "connecting") {
        lastPaintKey.current = "";
      }
      return;
    }
    const key = JSON.stringify({
      mask: paintWire.mask,
      colors: paintWire.colors,
      enabled: paintEnabled,
    });
    if (key === lastPaintKey.current) {
      return;
    }
    // 画笔连续点选时合并成一次下发，避免每次点击都打 10 个 HID 包。
    const timer = window.setTimeout(() => {
      void applyPaintLayer(paintWire.mask, paintWire.colors, paintEnabled).then(
        (ok) => {
          // 成功后记住内容；失败不记，下一次编辑或重连会重试。
          if (ok) {
            lastPaintKey.current = key;
          }
        },
      );
    }, 250);
    return () => {
      window.clearTimeout(timer);
    };
  }, [
    supportsPaintLayer,
    paintWire,
    paintEnabled,
    snapshot.state,
    applyPaintLayer,
  ]);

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

  const quickModes = modes.filter((item) => item.group === "quick");
  const effectModes = modes.filter((item) => item.group === "effects");
  const activeLabel = lightingModeLabel(mode, modes);
  const dynamicActive = effectModes.some((item) => item.value === mode);
  // 设备实际效果名：官方 16 项里显示中文名，未知效果的回退文案本身已是「设备效果 N」。
  const deviceEffectLabel = lighting
    ? lightingModeLabel(lightingModeFromEffect(lighting.effect), modes)
    : "—";
  const deviceEffectBadge = deviceEffectLabel.startsWith("设备效果")
    ? deviceEffectLabel
    : `设备效果 · ${deviceEffectLabel}`;

  function changeRhythm(patch: Partial<AppSettings["rhythm"]>): void {
    setRhythmDraft((current) => ({
      ...current,
      rhythm: { ...current.rhythm, ...patch },
    }));
  }

  async function writeLighting(): Promise<void> {
    if (!draft) {
      return;
    }
    const effect = effectOfMode(mode);
    if (effect === null) {
      return;
    }
    const payload: LightingState = { ...draft, effect };
    const ok = await confirm({
      title: `写入「${activeLabel}」并保存？`,
      body: `将写入效果 ${payload.effect}、亮度 ${payload.brightness}${
        isSolid ? "" : `、速度 ${payload.speed}`
      }、颜色 H${payload.color.h} S${payload.color.s}，并写入 EEPROM（有磨损寿命，避免频繁保存）。固件会量化亮度/饱和度，读回允许 ±4 容差。`,
      confirmLabel: "写入并保存",
    });
    if (!ok) {
      return;
    }
    await applyLighting(payload, true);
  }

  async function writePainted(): Promise<void> {
    if (!rgbDraft) {
      return;
    }
    const ok = await confirm({
      title: "写入逐键颜色（147 格）并保存？",
      body: `将写入逐键颜色记录 0（固件实际渲染用的记录）的全部 147 格并保存到 EEPROM。整记录写入约需数秒；中途失败会停在当前格，可用设置里的配置备份恢复。\n\n记录 1/2/3 只读。`,
      confirmLabel: "写入 147 格",
      danger: true,
    });
    if (!ok) {
      return;
    }
    await applyRgb(rgbDraft, true);
  }

  /**
   * 切换模式。
   *
   * 基础层（固件灯效 / 音乐律动）仍互斥；上色层是独立图层，所以在支持
   * `0x2F` 的固件上，进入「单键上色」不会停律动、也不关实时预览——回读帧
   * 本身已经包含锁定键，涂色时看到的就是最终效果。
   *
   * 老固件（< 69.2.0）没有上色层，保留原来的互斥行为：进涂色前停律动、
   * 关预览，并提示升级。
   */
  async function switchMode(next: LightingModeKey): Promise<void> {
    if (next === mode) {
      return;
    }
    const enteringLegacyPaint = next === "paint" && !supportsPaintLayer;
    if (
      rhythmRunning &&
      next !== "rhythm" &&
      !(next === "paint" && supportsPaintLayer)
    ) {
      const ok = await confirm({
        title: "停止音乐律动并切换灯效？",
        body: "律动正在接管键盘灯，切到其他灯效前需要先停止律动（会发送 0x26 把灯光交还固件）。停止后原灯效会恢复。",
        confirmLabel: "停止并切换",
      });
      if (!ok) {
        return;
      }
      await setRhythm(false);
    } else if (enteringLegacyPaint && ledPreview) {
      const ok = await confirm({
        title: "关闭实时预览并进入单键上色？",
        body: "当前固件不支持上色层（需要 69.2.0+）。实时预览会覆盖键帽，涂色时看不到自己上的颜色；进入单键上色前先关掉预览。",
        confirmLabel: "关闭预览并切换",
      });
      if (!ok) {
        return;
      }
      await setLedPreview(false);
    }
    onModeChange(next);
  }

  async function saveRhythm(restart: boolean): Promise<void> {
    if (!dirtyRhythm) {
      return;
    }
    if (restart && useApp.getState().rhythm.running) {
      if (await saveAndRestartRhythm(rhythmDraft)) {
        setRhythmDraft(useApp.getState().settings);
      }
      return;
    }
    if (await updateSettings(rhythmDraft)) {
      setRhythmDraft(useApp.getState().settings);
    }
  }

  async function restoreRhythmDefaults(): Promise<void> {
    const ok = await confirm({
      title: "恢复默认律动设置？",
      body: "将律动参数恢复为固件默认（30 fps / gain 0.6 / desat 0.25 / tilt 16 dB / floor 0 / peak 1），回环设备改为跟随默认输出，并关闭开机自启。不会改动方案、键位或 EEPROM；若律动正在运行，会按默认参数重启一次。",
      confirmLabel: "恢复默认",
    });
    if (!ok) {
      return;
    }
    await resetSettings();
    setRhythmDraft(useApp.getState().settings);
  }

  function applyPaintToSelection(): void {
    if (!selected || !recordIsWritable) {
      return;
    }
    paintKey(selected.matrixCell);
    notify("info", `已把当前颜色涂到键位 ${selectedKey}`);
  }

  function selectPaintPreset(color: HsColor): void {
    setPaintColor(color);
    if (selected && recordIsWritable) {
      paintKey(selected.matrixCell, color);
    }
  }

  async function readRecord(): Promise<void> {
    await readRgb(rgbRecord);
    if (rgbRecord === 0) {
      // 记录 0 是固件渲染的逐键颜色，读回后同步进上色层草稿并重推。
      // 图层关闭时锁定键读到的是基础灯效色，必须保留草稿里的原始颜色，
      // 否则一次读回就把上色层的颜色抹掉了。
      const cells = useApp.getState().rgb;
      if (cells) {
        const workspace = useWorkspace.getState();
        const merged = cells.map((color, cell) =>
          workspace.paintLocked[cell] && !workspace.paintEnabled
            ? (workspace.rgbDraft?.[cell] ?? color)
            : color,
        );
        setRgbDraft(merged);
      }
    } else {
      notify("info", `正在预览只读记录 ${rgbRecord}`);
    }
  }

  return (
    <section className={`lighting-bar is-${modeKind}`} aria-label="灯效设置" data-testid="lighting-bar">
      <header className="lb-head">
        <div className="lb-title">
          <span className="lb-glyph" aria-hidden>
            <SparkIcon size={15} />
          </span>
          <div>
            <b>灯效</b>
            <span>{activeLabel}</span>
          </div>
        </div>

        <div className="lb-modes" role="tablist" aria-label="灯效模式">
          <span className="lb-mode-group-label">常用</span>
          {quickModes.map((item) => (
            <button
              key={item.value}
              type="button"
              role="tab"
              aria-selected={item.value === mode}
              data-testid={`lighting-mode-${item.value.replace(":", "-")}`}
              className={[
                "lb-mode",
                item.value === mode ? "is-active" : "",
                item.value === "rhythm" && rhythmRunning ? "is-live" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              onClick={() => {
                void switchMode(item.value);
              }}
            >
              {item.label}
              {item.value === "rhythm" && rhythmRunning ? <i className="lb-live-dot" /> : null}
            </button>
          ))}
          <span className="lb-mode-sep" aria-hidden />
          <button
            type="button"
            className={effectsExpanded ? "lb-mode-group-toggle is-open" : "lb-mode-group-toggle"}
            data-testid="toggle-dynamic-effects"
            aria-expanded={effectsExpanded}
            aria-label={effectsExpanded ? "收起动态灯效" : "展开动态灯效"}
            onClick={() => {
              setEffectsExpanded(!effectsExpanded);
            }}
          >
            <span>动态</span>
            <span className="lb-group-summary">
              {effectsExpanded ? "收起" : dynamicActive ? activeLabel : `${effectModes.length} 项`}
            </span>
            <span className="lb-group-chevron" aria-hidden>
              ⌄
            </span>
          </button>
          {effectsExpanded
            ? effectModes.map((item) => (
                <button
                  key={item.value}
                  type="button"
                  role="tab"
                  aria-selected={item.value === mode}
                  data-testid={`lighting-mode-${item.value.replace(":", "-")}`}
                  className={item.value === mode ? "lb-mode is-active" : "lb-mode"}
                  onClick={() => {
                    void switchMode(item.value);
                  }}
                >
                  {item.label}
                </button>
              ))
            : null}
        </div>

        <div className="lb-head-tools">
          <Badge color={deviceReady ? "teal" : "gray"} variant="light">
            {deviceReady
              ? deviceEffectBadge
              : snapshot.state === "servicing"
                ? "设备忙碌 · 律动/写入中"
                : "未连接 · 预览"}
          </Badge>
          <Popover width={300} position="top-end" shadow="md" withinPortal>
            <Popover.Target>
              <Button size="compact-xs" variant="subtle" color="gray" className="lb-util">
                装饰灯
              </Button>
            </Popover.Target>
            <Popover.Dropdown className="arrow-light-pop">
              <Text size="sm" fw={600}>
                方向键装饰灯
              </Text>
              <Text size="xs" c="dimmed" className="arrow-light-note">
                这两组灯由键盘上的独立灯控芯片驱动，没有读回通道：只能「切到下一档」和
                「加亮度」，效果等同于按 Fn+[ / Fn+]。
              </Text>
              <Text size="xs" c="dimmed" className="arrow-light-note">
                下面的色板只改 3D 预览颜色（仅示意，不写设备）；它们不在 130 颗逻辑灯里，
                逐键上色和「填充全部」都改不到。
              </Text>
              <div className="arrow-swatch-row" aria-label="装饰灯预览颜色">
                {ARROW_LIGHT_SWATCHES.map((swatch) => (
                  <button
                    type="button"
                    key={swatch.value}
                    className={`arrow-swatch${arrowLightColor === swatch.value ? " is-active" : ""}`}
                    title={swatch.label}
                    aria-label={`装饰灯预览色：${swatch.label}`}
                    aria-pressed={arrowLightColor === swatch.value}
                    data-testid={`arrow-swatch-${swatch.value.slice(1)}`}
                    style={{ background: swatch.value }}
                    onClick={() => {
                      setArrowLightColor(swatch.value);
                    }}
                  />
                ))}
              </div>
              <Group gap="xs" mt="sm">
                <Button
                  size="compact-sm"
                  disabled={disabled || !arrowSupported}
                  onClick={() => {
                    void pulseArrowLight("mode");
                  }}
                >
                  切到下一档
                </Button>
                <Button
                  size="compact-sm"
                  variant="default"
                  disabled={disabled || !arrowSupported}
                  onClick={() => {
                    void pulseArrowLight("brightness");
                  }}
                >
                  亮度 +
                </Button>
              </Group>
              <Text size="xs" c={arrowSupported ? "dimmed" : "orange"} mt="sm">
                {arrowSupported
                  ? "点按立即生效，不写 EEPROM。"
                  : `当前固件${capabilities?.firmware_version ? ` ${capabilities.firmware_version.join(".")}` : ""}不支持装饰灯控制，刷 69.0.3 及以上版本后可用。`}
              </Text>
            </Popover.Dropdown>
          </Popover>
          <Popover width={330} position="top-end" shadow="md" withinPortal>
            <Popover.Target>
              <Button
                size="compact-xs"
                variant="subtle"
                color="gray"
                className="lb-util"
                data-testid="open-device-colors"
              >
                灯色
              </Button>
            </Popover.Target>
            <Popover.Dropdown className="device-colors-pop">
              <Group justify="space-between" align="center" gap="xs">
                <Text size="sm" fw={600}>
                  设备当前灯色
                </Text>
                <Button
                  size="compact-xs"
                  variant="default"
                  disabled={disabled || !readbackSupported || rhythmRunning}
                  onClick={() => {
                    void readDeviceColors();
                  }}
                >
                  读取灯色
                </Button>
              </Group>
              <Text size="xs" c="dimmed" mt={4}>
                {rhythmRunning
                  ? "律动运行中不能读，先停止律动"
                  : readbackSupported
                    ? "只读预览，不写设备；覆盖 109 颗按键灯 + 21 个灯条锚点"
                    : "需要固件 69.1.0+"}
              </Text>
              <Group justify="space-between" align="center" mt="xs" gap="xs">
                <div>
                  <Text size="xs" fw={600}>
                    实时预览
                  </Text>
                  <Text size="xs" c="dimmed">
                    {deviceStatus?.transport === "wireless"
                      ? "2.4G 约 1 Hz，可能有顿挫"
                      : "USB 约 30 Hz；律动时自动让路"}
                  </Text>
                </div>
                <Switch
                  size="xs"
                  aria-label="实时灯效预览开关"
                  data-testid="led-preview-switch"
                  checked={ledPreview}
                  disabled={disabled || !readbackSupported || rhythmRunning}
                  onChange={(event) => {
                    void setLedPreview(event.currentTarget.checked);
                  }}
                />
              </Group>
              <div className="lb-preview-gain">
                <div className="lb-preview-gain-head">
                  <Text size="xs">预览增益（仅显示）</Text>
                  <Text size="xs" c="dimmed">
                    {previewGain.toFixed(1)}×
                  </Text>
                </div>
                <Slider
                  size="xs"
                  min={1}
                  max={4}
                  step={0.5}
                  value={previewGain}
                  onChange={setPreviewGain}
                  aria-label="预览增益"
                  className="lb-preview-gain-slider"
                />
                <Text size="xs" c="dimmed">
                  暗色灯效下预览会偏暗，可调高增益；只影响显示，不写设备。
                </Text>
              </div>
              {deviceColors ? (
                <div
                  className="lb-color-strip"
                  data-testid="device-color-strip"
                  aria-label="设备当前灯色"
                >
                  {deviceColors.map((color, index) => (
                    <span
                      key={index}
                      title={`灯 ${index}: rgb(${color[0]}, ${color[1]}, ${color[2]})`}
                      style={{ background: `rgb(${color[0]}, ${color[1]}, ${color[2]})` }}
                    />
                  ))}
                </div>
              ) : (
                <Text size="xs" c="dimmed" mt={8}>
                  读取后显示 130 颗逻辑灯的当前颜色
                </Text>
              )}
            </Popover.Dropdown>
          </Popover>
        </div>
      </header>

      <div className="lb-body" key={mode}>
        {modeKind === "effect" ? (
          <div
            className={`lb-config lb-effect${isSolid ? " is-three-col" : ""}`}
            data-testid="lighting-config-effect"
          >
            <div className="lb-block" data-testid="lighting-brightness">
              <div className="lb-block-title">
                亮度 <b>{draft?.brightness ?? "—"}</b>
              </div>
              <Slider
                className="lb-slider is-bright"
                size="sm"
                min={LIGHTING_RANGES.brightness.min}
                max={LIGHTING_RANGES.brightness.max}
                step={LIGHTING_RANGES.brightness.step}
                value={draft?.brightness ?? 0}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) => (current ? { ...current, brightness: value } : current));
                }}
              />
              <span className="lb-hint">固件量化亮度；读回允许 ±4 容差</span>
            </div>

            {isSolid ? null : (
              <div className="lb-block" data-testid="lighting-speed">
                <div className="lb-block-title">
                  速度 <b>{draft?.speed ?? "—"}</b>
                </div>
                <Slider
                  className="lb-slider"
                  size="sm"
                  min={LIGHTING_RANGES.speed.min}
                  max={LIGHTING_RANGES.speed.max}
                  step={LIGHTING_RANGES.speed.step}
                  value={draft?.speed ?? 51}
                  disabled={disabled || !draft}
                  onChange={(value) => {
                    setDraft((current) => (current ? { ...current, speed: value } : current));
                  }}
                />
                <span className="lb-hint">速度只对动态效果有效；单色常亮没有速度项</span>
              </div>
            )}

            <div className="lb-block lb-block-color" data-testid="lighting-color">
              <div className="lb-block-title">
                颜色
                <span
                  className="lb-swatch"
                  style={{ background: hsToCss(draft?.color ?? FALLBACK_LIGHTING.color) }}
                />
              </div>
              <MiniSlider
                label={`色相 H ${draft?.color.h ?? "—"}`}
                value={draft?.color.h ?? 0}
                min={0}
                max={255}
                step={1}
                disabled={disabled || !draft}
                hue
                onChange={(value) => {
                  setDraft((current) =>
                    current ? { ...current, color: { ...current.color, h: value } } : current,
                  );
                }}
              />
              <MiniSlider
                label={`饱和度 S ${draft?.color.s ?? "—"}`}
                value={draft?.color.s ?? 0}
                min={0}
                max={255}
                step={1}
                disabled={disabled || !draft}
                satEnd={`hsl(${Math.round(((draft?.color.h ?? 0) / 255) * 360)} 100% 55%)`}
                onChange={(value) => {
                  setDraft((current) =>
                    current ? { ...current, color: { ...current.color, s: value } } : current,
                  );
                }}
              />
            </div>

            <div className="lb-block lb-block-actions">
              <div className="lb-action-copy">
                <b>{activeLabel}</b>
                <span>
                  {deviceReady
                    ? `设备当前效果 ${lighting?.effect ?? "—"}`
                    : "模型可预览；连接设备后才能写入"}
                </span>
              </div>
              <Button
                size="compact-sm"
                disabled={disabled || !draft}
                onClick={() => {
                  void writeLighting();
                }}
              >
                应用并保存
              </Button>
              <span className="lb-hint">写入前请关闭官方网页驱动，避免两边互相覆盖</span>
            </div>
          </div>
        ) : null}

        {modeKind === "rhythm" ? (
          <div className="lb-config lb-rhythm" data-testid="lighting-config-rhythm">
            <RhythmLivePanel
              busy={busy !== null}
              deviceReady={deviceReady}
              onModeChange={onModeChange}
            />

            <div className="lb-block">
              <div className="lb-block-title">音频响应</div>
              <Select
                size="xs"
                label="回环设备"
                data={deviceOptions}
                value={rhythmDraft.rhythm.device ?? ""}
                disabled={busy !== null}
                onChange={(value) => {
                  changeRhythm({ device: value ? value : null });
                }}
                aria-label="回环设备"
              />
              <MiniSlider
                label={`目标帧率 ${rhythmDraft.rhythm.fps}`}
                value={rhythmDraft.rhythm.fps}
                {...RHYTHM_RANGES.fps}
                onChange={(value) => {
                  changeRhythm({ fps: value });
                }}
              />
              <MiniSlider
                label={`灵敏度 gain ${rhythmDraft.rhythm.gain.toFixed(2)}`}
                value={rhythmDraft.rhythm.gain}
                {...RHYTHM_RANGES.gain}
                onChange={(value) => {
                  changeRhythm({ gain: value });
                }}
              />
            </div>

            <div className="lb-block">
              <div className="lb-block-title">频谱塑形</div>
              <MiniSlider
                label={`低频补偿 tilt ${rhythmDraft.rhythm.tilt_db.toFixed(0)} dB`}
                value={rhythmDraft.rhythm.tilt_db}
                {...RHYTHM_RANGES.tilt_db}
                onChange={(value) => {
                  changeRhythm({ tilt_db: value });
                }}
              />
              <MiniSlider
                label={`噪声下限 floor ${rhythmDraft.rhythm.floor.toFixed(2)}`}
                value={rhythmDraft.rhythm.floor}
                {...RHYTHM_RANGES.floor}
                onChange={(value) => {
                  changeRhythm({ floor: value });
                }}
              />
              <MiniSlider
                label={`发光缩放 peak ${rhythmDraft.rhythm.peak.toFixed(2)}`}
                value={rhythmDraft.rhythm.peak}
                {...RHYTHM_RANGES.peak}
                onChange={(value) => {
                  changeRhythm({ peak: value });
                }}
              />
              <MiniSlider
                label={`去饱和 desat ${rhythmDraft.rhythm.desat.toFixed(2)}`}
                value={rhythmDraft.rhythm.desat}
                {...RHYTHM_RANGES.desat}
                onChange={(value) => {
                  changeRhythm({ desat: value });
                }}
              />
            </div>

            <div className="lb-block lb-block-actions">
              <div className="lb-action-copy">
                <b>律动参数</b>
                <span>{dirtyRhythm ? "有未保存的改动" : "参数已同步"}</span>
              </div>
              <Button
                size="compact-sm"
                disabled={busy !== null || !dirtyRhythm}
                onClick={() => {
                  void saveRhythm(rhythmRunning);
                }}
              >
                {rhythmRunning ? "保存并重启" : "保存参数"}
              </Button>
              <Group gap={6}>
                <Button
                  size="compact-xs"
                  variant="subtle"
                  color="gray"
                  disabled={!dirtyRhythm}
                  onClick={() => {
                    setRhythmDraft(settings);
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
                    void restoreRhythmDefaults();
                  }}
                  aria-label="恢复默认设置"
                >
                  恢复默认
                </Button>
              </Group>
              <span className="lb-hint">
                参数只在启动律动时读取；运行中改完点「保存并重启」立即生效。
              </span>
            </div>
          </div>
        ) : null}

        {modeKind === "paint" ? (
          <div className="lb-config lb-paint" data-testid="lighting-config-paint">
            <div className="lb-block lb-block-color" data-testid="paint-color">
              <div className="lb-block-title">
                画笔
                <span className="lb-swatch" style={{ background: hsToCss(paintColor) }} />
              </div>
              <MiniSlider
                label={`色相 H ${paintColor.h}`}
                value={paintColor.h}
                min={0}
                max={255}
                step={1}
                disabled={!recordIsWritable}
                hue
                onChange={(value) => {
                  setPaintColor({ ...paintColor, h: value });
                }}
              />
              <MiniSlider
                label={`饱和度 S ${paintColor.s}`}
                value={paintColor.s}
                min={0}
                max={255}
                step={1}
                disabled={!recordIsWritable}
                satEnd={`hsl(${Math.round((paintColor.h / 255) * 360)} 100% 55%)`}
                onChange={(value) => {
                  setPaintColor({ ...paintColor, s: value });
                }}
              />
              <span className="lb-hint">在模型上点键帽即涂色；也可先选中再点下方按钮</span>
            </div>

            <div className="lb-block" data-testid="paint-layer">
              <div className="lb-block-title">
                上色层
                <Badge color={supportsPaintLayer ? "teal" : "gray"} variant="light">
                  {supportsPaintLayer
                    ? `${paintWire?.lockedAddressable ?? 0} 个可寻址灯位`
                    : "需固件 69.2.0+"}
                </Badge>
              </div>
              <Group justify="space-between" align="center" gap="xs">
                <div>
                  <Text size="xs" fw={600}>
                    动态灯效 / 律动下保持颜色
                  </Text>
                  <Text size="xs" c="dimmed">
                    {supportsPaintLayer
                      ? "固件在每帧效果之后覆写锁定键；切换灯效或律动都不会改掉它们。"
                      : "当前固件没有上色层，切到动态效果或律动会覆盖已上色键。"}
                  </Text>
                </div>
                <Switch
                  size="xs"
                  aria-label="上色层开关"
                  data-testid="paint-layer-switch"
                  checked={paintEnabled}
                  disabled={!supportsPaintLayer}
                  onChange={(event) => {
                    setPaintEnabled(event.currentTarget.checked);
                  }}
                />
              </Group>
            </div>

            <div className="lb-block">
              <div className="lb-block-title">快捷颜色</div>
              <div className="lb-palette">
                {PAINT_PRESETS.map((color) => (
                  <button
                    key={`${color.h}-${color.s}`}
                    type="button"
                    aria-label={`选择颜色 H${color.h} S${color.s}`}
                    className="lb-paint-swatch"
                    style={{ background: hsToCss(color) }}
                    disabled={!recordIsWritable}
                    onClick={() => {
                      selectPaintPreset(color);
                    }}
                  />
                ))}
              </div>
              <Group gap={6} mt="xs">
                <Button
                  size="compact-xs"
                  variant="light"
                  disabled={!selected || !recordIsWritable}
                  onClick={applyPaintToSelection}
                >
                  涂到选中键
                </Button>
                <Button
                  size="compact-xs"
                  variant="default"
                  disabled={!selected || !recordIsWritable}
                  onClick={() => {
                    if (selected) {
                      unlockKey(selected.matrixCell);
                    }
                  }}
                >
                  解锁选中键
                </Button>
                <Button
                  size="compact-xs"
                  variant="default"
                  disabled={!recordIsWritable}
                  onClick={() => {
                    fillRgb(paintColor);
                  }}
                >
                  填充全部
                </Button>
                <Button
                  size="compact-xs"
                  variant="subtle"
                  color="gray"
                  disabled={!recordIsWritable}
                  onClick={() => {
                    clearRgb();
                    if (
                      supportsPaintLayer &&
                      (snapshot.state === "ready" || snapshot.state === "servicing")
                    ) {
                      // 固件 CLEAR 会强制启用图层，这里带上当前开关状态一起恢复。
                      void clearPaintLayer(useWorkspace.getState().paintEnabled);
                    }
                  }}
                >
                  清空图层
                </Button>
              </Group>
              <span className="lb-hint">
                {selected
                  ? `键位 ${selectedKey} · 矩阵槽位 ${selected.matrixCell}${
                      paintLocked[selected.matrixCell] ? " · 已锁定" : ""
                    }`
                  : "尚未选中键"}
              </span>
            </div>

            <div className="lb-block lb-block-actions">
              <div className="lb-block-title">记录与写入</div>
              <Select
                size="xs"
                data={[
                  { value: "0", label: "记录 0（渲染 / 可写）" },
                  { value: "1", label: "记录 1（只读）" },
                  { value: "2", label: "记录 2（只读）" },
                  { value: "3", label: "记录 3（只读）" },
                ]}
                value={String(rgbRecord)}
                disabled={disabled}
                onChange={(value) => {
                  setRgbRecord(value === null ? 0 : Number(value));
                }}
                aria-label="RGB 记录"
              />
              <Group gap={6} mt={6}>
                <Button
                  size="compact-xs"
                  variant="default"
                  disabled={disabled}
                  onClick={() => {
                    void readRecord();
                  }}
                >
                  读取记录
                </Button>
                <Button
                  size="compact-xs"
                  color="orange"
                  disabled={disabled || !rgbDraft || !recordIsWritable}
                  onClick={() => {
                    void writePainted();
                  }}
                >
                  写入 147 格
                </Button>
              </Group>
              <span className="lb-hint">
                {rgbDraft ? `${rgbDraft.length} 格草稿` : "未读取"} ·{" "}
                {rgbRecord === 0 ? "只写记录 0" : "只读预览，不能写入"}
                {rgbRecord !== 0 && rgbReadOnly ? ` · 已读 ${rgbReadOnly.length} 格` : ""}
              </span>
            </div>
          </div>
        ) : null}
      </div>
    </section>
  );
}
