import { Badge, Button, Select, Slider, Switch, Text } from "@mantine/core";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";

import {
  LIGHTING_EFFECTS,
  LIGHTING_RANGES,
  WEBHID_WARNING,
  type HsColor,
  type LightingState,
} from "../api/types";
import { KeyboardStage } from "../components/KeyboardStage";
import { PaneShell } from "../components/PaneShell";
import type { Page } from "../components/Shell";
import { hsToCss, hsToHsl, MATRIX_CELLS, shortKeyName } from "../lib/layout";
import { findKeyByIndex, useApp, useConfirm, type KeyboardKey } from "../store/app";
import { useWorkspace } from "../store/workspace";

type Section = "effect" | "paint" | "rhythm" | "arrow" | "read";

interface Props {
  page: Page;
  onPage: (page: Page) => void;
}

function Row({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <div className="control-row">
      <span className="control-label">{label}</span>
      <div className="control-value">{children}</div>
    </div>
  );
}

export function LightingPage({ page, onPage }: Props) {
  const layout = useApp((state) => state.layout);
  const keymap = useApp((state) => state.keymap);
  const keycodes = useApp((state) => state.keycodes);
  const lighting = useApp((state) => state.lighting);
  const rgb = useApp((state) => state.rgb);
  const rgbReadOnly = useApp((state) => state.rgbReadOnly);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLighting = useApp((state) => state.applyLighting);
  const applyRgb = useApp((state) => state.applyRgb);
  const readRgb = useApp((state) => state.readRgb);
  const rhythm = useApp((state) => state.rhythm);
  const setRhythm = useApp((state) => state.setRhythm);
  const capabilities = useApp((state) => state.capabilities);
  const pulseArrowLight = useApp((state) => state.pulseArrowLight);
  const confirm = useConfirm((state) => state.confirm);
  const viewMode = useWorkspace((state) => state.viewMode);
  const setViewMode = useWorkspace((state) => state.setViewMode);

  const [draft, setDraft] = useState<LightingState | null>(null);
  const [rgbDraft, setRgbDraft] = useState<HsColor[] | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [paint, setPaint] = useState<HsColor>({ h: 0, s: 220 });
  const [section, setSection] = useState<Section>("effect");
  const [record, setRecord] = useState(0);

  useEffect(() => {
    setDraft(lighting);
  }, [lighting]);

  useEffect(() => {
    setRgbDraft(rgb);
  }, [rgb]);

  // 只读分区查看记录 1-3 时，预览展示只读快照；涂色/写入始终指向记录 0 的 rgbDraft。
  const viewingReadOnly = section === "read" && record !== 0;
  const displayRgb = viewingReadOnly ? rgbReadOnly : rgbDraft;

  const disabled = snapshot.state !== "ready" || busy !== null;
  // 方向键装饰灯要固件 69.0.3+ 的 0x2C；老固件只提示，不假装成功
  const arrowSupported = capabilities?.supports_arrow_light === true;
  const arrowDisabled = disabled || !arrowSupported;

  const effectOptions = useMemo(() => {
    const options = LIGHTING_EFFECTS.map((item) => ({
      value: String(item.effect),
      label: `${item.label}（${item.effect}）`,
    }));
    if (draft && !LIGHTING_EFFECTS.some((item) => item.effect === draft.effect)) {
      options.push({ value: String(draft.effect), label: `未知效果（${draft.effect}）` });
    }
    return options;
  }, [draft]);

  const nameByRaw = useMemo(
    () => new Map(keycodes.map((entry) => [entry.raw, entry.name])),
    [keycodes],
  );

  const labelOf = useCallback(
    (key: KeyboardKey): string => {
      const raw = keymap?.keycodes[key.matrixCell] ?? 0;
      const name = nameByRaw.get(raw) ?? "KC_NO";
      return name === "KC_NO" ? "" : shortKeyName(name);
    },
    [keymap, nameByRaw],
  );

  const colorOf = useCallback(
    (key: KeyboardKey): string => {
      const cell = displayRgb?.[key.matrixCell];
      return cell ? hsToCss(cell) : "#2b2e35";
    },
    [displayRgb],
  );

  const colorOfHsl = useCallback(
    (key: KeyboardKey): [number, number, number] => {
      const cell = displayRgb?.[key.matrixCell];
      return cell ? hsToHsl(cell) : [0.58, 0.05, 0.18];
    },
    [displayRgb],
  );

  // 前脸灯条：RGB 记录第 6 行的 21 个锚点（cell 126–146）。
  // 固件把 99 颗侧灯从灯按 mirror_map 从这些锚点复制，所以它们就是灯条的颜色源。
  const anchorColors = useMemo(() => {
    if (!displayRgb) {
      return [];
    }
    return Array.from({ length: 21 }, (_, index) => {
      const color = displayRgb[126 + index];
      if (!color || color.s === 0) {
        return "#1a1a1a";
      }
      const hue = (color.h / 255) * 360;
      const sat = Math.max(0.45, (color.s / 255) * 100);
      return `hsl(${Math.round(hue)} ${Math.round(sat)}% 58%)`;
    });
  }, [displayRgb]);

  async function writeLighting(): Promise<void> {
    if (!draft) {
      return;
    }
    const ok = await confirm({
      title: "写入灯效并保存？",
      body: `${WEBHID_WARNING}\n\n将写入效果 ${draft.effect}、亮度 ${draft.brightness}、速度 ${draft.speed}、H${draft.color.h} S${draft.color.s}，并写入 EEPROM（有磨损寿命，避免频繁保存）。固件会量化亮度/饱和度，读回允许 ±4 容差。`,
      confirmLabel: "写入并保存",
    });
    if (!ok) {
      return;
    }
    await applyLighting(draft, true);
  }

  function paintKey(keyIndex: number): void {
    if (!layout) {
      return;
    }
    const key = findKeyByIndex(layout, keyIndex);
    if (!key) {
      return;
    }
    setRgbDraft((current) => {
      const next = current ? [...current] : new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 });
      next[key.matrixCell] = paint;
      return next;
    });
  }

  async function writeRgb(): Promise<void> {
    if (!rgbDraft) {
      return;
    }
    const ok = await confirm({
      title: "写入逐键颜色（147 格）并保存？",
      body: `${WEBHID_WARNING}\n\n将写入逐键颜色记录 0（固件实际渲染用的记录）的全部 147 格并保存到 EEPROM。整记录写入约需数秒；中途失败会停在当前格，可用「配置」页的备份恢复。\n\n记录 1/2/3 只读。`,
      confirmLabel: "写入 147 格",
      danger: true,
    });
    if (!ok) {
      return;
    }
    await applyRgb(rgbDraft, true);
  }

  async function toggleRhythm(on: boolean): Promise<void> {
    if (on) {
      const ok = await confirm({
        title: "开始音乐律动？",
        body: `${WEBHID_WARNING}\n\n开始后键盘灯由系统音乐接管，固件灯效暂时让出；停止或退出应用会发送 0x26 交还。播放音乐时才有频谱，静音时保持全黑。`,
        confirmLabel: "开始律动",
      });
      if (!ok) {
        return;
      }
    }
    await setRhythm(on);
  }

  if (!layout) {
    return <Text c="dimmed">正在加载布局…</Text>;
  }

  const stage = (
    <>
      <div className="stage-badges">
        <span>通道 3 · 效果 {draft?.effect ?? "—"}</span>
        <span>
          {viewingReadOnly ? "只读预览" : ""}
          {displayRgb ? `${displayRgb.length} 格` : "未读取"}
        </span>
      </div>

      <KeyboardStage
        layout={layout}
        selected={selected}
        onSelect={(keyIndex) => {
          setSelected(keyIndex);
          // 只读记录查看时点键帽不改草稿，避免误以为在编辑只读记录
          if (section === "paint") {
            paintKey(keyIndex);
          }
        }}
        colorOf={colorOf}
        colorOfHsl={colorOfHsl}
        labelOf={labelOf}
        anchorColors={anchorColors}
        view={viewMode}
        onViewChange={setViewMode}
      />

      <div className="stage-hint">
        {viewingReadOnly
          ? `正在预览只读记录 ${record}（不会改动草稿，也不能写入）`
          : section === "paint"
            ? "点键帽即用当前颜色涂色；改完点「写入 147 格」才落盘"
            : "3D 预览按记录 0 的 RGB 颜色渲染"}
      </div>
    </>
  );

  const submenu = (
    <>
      <div className="pane-menu" role="tablist" aria-label="灯效分区">
        <button
          type="button"
          className={section === "effect" ? "pane-menu-item is-active" : "pane-menu-item"}
          onClick={() => {
            setSection("effect");
          }}
        >
          灯效
          <span className="pane-menu-count">{draft ? draft.effect : "—"}</span>
        </button>
        <button
          type="button"
          className={section === "paint" ? "pane-menu-item is-active" : "pane-menu-item"}
          onClick={() => {
            setSection("paint");
          }}
        >
          逐键上色
          <span className="pane-menu-count">147</span>
        </button>
        <button
          type="button"
          className={section === "rhythm" ? "pane-menu-item is-active" : "pane-menu-item"}
          onClick={() => {
            setSection("rhythm");
          }}
        >
          音乐律动
          <span className="pane-menu-count">{rhythm.running ? "开" : "关"}</span>
        </button>
        <button
          type="button"
          className={section === "arrow" ? "pane-menu-item is-active" : "pane-menu-item"}
          onClick={() => {
            setSection("arrow");
          }}
        >
          方向键装饰
          <span className="pane-menu-count">{arrowSupported ? "2" : "—"}</span>
        </button>
        <button
          type="button"
          className={section === "read" ? "pane-menu-item is-active" : "pane-menu-item"}
          onClick={() => {
            setSection("read");
          }}
        >
          只读记录
          <span className="pane-menu-count">1–3</span>
        </button>
      </div>
      <div className="pane-submenu-note">
        通道 3 可写。方向键装饰灯由外部灯控芯片驱动，只能「切下一档 / 加亮度」（固件
        69.0.3 起）。改键页仍可把 RL1_MOD / RL1_VAI 分到顺手键。
      </div>
    </>
  );

  return (
    <PaneShell page={page} onPage={onPage} stage={stage} submenu={submenu}>
      <div className="pane-toolbar">
        <div className="pane-toolbar-left">
          <span className="pane-title">灯效</span>
          <Badge variant="light">{draft ? `效果 ${draft.effect}` : "未读取"}</Badge>
          {selected !== null ? (
            <Badge color="gray" variant="light">
              已选键 {selected}
            </Badge>
          ) : null}
        </div>
        <div className="pane-toolbar-right">
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={disabled}
            onClick={() => {
              void readRgb(0);
            }}
          >
            重读记录 0
          </Button>
        </div>
      </div>

      <div className="control-panel">
        {section === "effect" ? (
          <>
            <Row label="效果">
              <Select
                size="xs"
                w={220}
                data={effectOptions}
                value={draft ? String(draft.effect) : null}
                disabled={disabled || !draft}
                onChange={(value) => {
                  if (value !== null) {
                    setDraft((current) =>
                      current ? { ...current, effect: Number(value) } : current,
                    );
                  }
                }}
              />
            </Row>
            <Row label={`亮度 ${draft?.brightness ?? "—"}`}>
              <Slider
                className="control-slider"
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
            </Row>
            <Row label={`速度 ${draft?.speed ?? "—"}`}>
              <Slider
                className="control-slider"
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
            </Row>
            <Row label={`色相 H ${draft?.color.h ?? "—"}`}>
              <Slider
                className="control-slider"
                size="sm"
                min={0}
                max={255}
                value={draft?.color.h ?? 0}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) =>
                    current ? { ...current, color: { ...current.color, h: value } } : current,
                  );
                }}
              />
              <span
                className="swatch"
                style={{
                  background: hsToCss({ h: draft?.color.h ?? 0, s: draft?.color.s ?? 0 }),
                }}
              />
            </Row>
            <Row label={`饱和度 S ${draft?.color.s ?? "—"}`}>
              <Slider
                className="control-slider"
                size="sm"
                min={0}
                max={255}
                value={draft?.color.s ?? 0}
                disabled={disabled || !draft}
                onChange={(value) => {
                  setDraft((current) =>
                    current ? { ...current, color: { ...current.color, s: value } } : current,
                  );
                }}
              />
            </Row>
            <Row label="写入">
              <Button
                size="compact-sm"
                disabled={disabled || !draft}
                onClick={() => {
                  void writeLighting();
                }}
              >
                应用并保存
              </Button>
              <span className="control-hint">固件会量化亮度/S，读回容差 ±4</span>
            </Row>
          </>
        ) : null}

        {section === "paint" ? (
          <>
            <Row label={`色相 ${paint.h}`}>
              <Slider
                className="control-slider"
                size="sm"
                min={0}
                max={255}
                value={paint.h}
                onChange={(value) => {
                  setPaint((current) => ({ ...current, h: value }));
                }}
              />
              <span className="swatch" style={{ background: hsToCss(paint) }} />
            </Row>
            <Row label={`饱和度 ${paint.s}`}>
              <Slider
                className="control-slider"
                size="sm"
                min={0}
                max={255}
                value={paint.s}
                onChange={(value) => {
                  setPaint((current) => ({ ...current, s: value }));
                }}
              />
            </Row>
            <Row label="涂色">
              <Button
                size="compact-xs"
                variant="light"
                disabled={selected === null}
                onClick={() => {
                  if (selected !== null) {
                    paintKey(selected);
                  }
                }}
              >
                应用到选中键
              </Button>
              <Button
                size="compact-xs"
                variant="default"
                disabled={disabled}
                onClick={() => {
                  setRgbDraft(new Array<HsColor>(MATRIX_CELLS).fill(paint));
                }}
              >
                填充全部 147 格
              </Button>
              <Button
                size="compact-xs"
                variant="subtle"
                color="gray"
                disabled={disabled}
                onClick={() => {
                  setRgbDraft(new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 }));
                }}
              >
                清空
              </Button>
            </Row>
            <Row label="写入">
              <Button
                size="compact-sm"
                color="orange"
                disabled={disabled || !rgbDraft}
                onClick={() => {
                  void writeRgb();
                }}
              >
                写入 147 格并保存
              </Button>
              <span className="control-hint">
                只写记录 0；V（亮度）由全局亮度决定
              </span>
            </Row>
          </>
        ) : null}

        {section === "rhythm" ? (
          <>
            <Row label="音乐律动">
              <Switch
                size="md"
                checked={rhythm.running}
                disabled={busy !== null || (!rhythm.running && snapshot.state !== "ready")}
                onChange={(event) => {
                  void toggleRhythm(event.currentTarget.checked);
                }}
                aria-label="音乐律动开关"
              />
              <Badge color={rhythm.running ? "teal" : "gray"} variant="light">
                {rhythm.running ? `${rhythm.mode} 运行中` : "已停止"}
              </Badge>
            </Row>
            <Row label="输出设备">
              <span className="control-hint">{rhythm.device ?? "跟随系统默认输出"}</span>
            </Row>
            <Row label="实时状态">
              <span className="control-hint">
                {rhythm.running
                  ? `${rhythm.fps.toFixed(1)} fps · ${rhythm.packets_per_second.toFixed(0)} 包/s · 48 kHz / 21 段`
                  : "启动后由系统输出回环驱动 21 段频谱；静音时 0 包/s"}
              </span>
            </Row>
            {rhythm.error ? (
              <Row label="错误">
                <Text size="xs" c="red" className="control-note">
                  {rhythm.error}
                </Text>
              </Row>
            ) : null}
            <Row label="说明">
              <Text size="xs" c="dimmed" className="control-note">
                compact 模式只推 21 个锚点（3 包 + 电平 + 提交），键区由固件按列从下往上点亮；
                运行期间灯效写入会被禁用，停止后自动交还固件灯效。设备选择、gain / tilt / peak
                与 21 段电平已移到左侧「律动」页。
              </Text>
              <Button
                size="compact-xs"
                variant="subtle"
                color="gray"
                onClick={() => {
                  onPage("rhythm");
                }}
              >
                打开律动页
              </Button>
            </Row>
          </>
        ) : null}

        {section === "arrow" ? (
          <>
            <Row label="预设">
              <Button
                size="compact-sm"
                disabled={arrowDisabled}
                onClick={() => {
                  void pulseArrowLight("mode");
                }}
              >
                切到下一档
              </Button>
              <span className="control-hint">50 ms 脉冲，与按 Fn+[ 等价</span>
            </Row>
            <Row label="亮度">
              <Button
                size="compact-sm"
                disabled={arrowDisabled}
                onClick={() => {
                  void pulseArrowLight("brightness");
                }}
              >
                亮度 +
              </Button>
              <span className="control-hint">100 ms 脉冲，与按 Fn+] 等价</span>
            </Row>
            <Row label="说明">
              <Text size="xs" c="dimmed" className="control-note">
                方向键区的「⊐」形导光条与右上角方灯由外部灯控芯片驱动：固件只有一根
                D2，靠脉冲宽度下命令，所以只能「切下一档」和「加亮度」，不能直接选第
                N 档，也没有「亮度 −」。它们不在 130 颗逻辑灯里，推流与逐键上色都改不到。
                {arrowSupported
                  ? ""
                  : ` 当前固件${capabilities?.firmware_version ? ` ${capabilities.firmware_version.join(".")}` : ""}不支持 0x2C，刷 69.0.3+ 后可用。`}
              </Text>
            </Row>
          </>
        ) : null}

        {section === "read" ? (
          <>
            <Row label="读取记录">
              <Select
                size="xs"
                w={160}
                data={[
                  { value: "0", label: "记录 0（渲染）" },
                  { value: "1", label: "记录 1" },
                  { value: "2", label: "记录 2" },
                  { value: "3", label: "记录 3" },
                ]}
                value={String(record)}
                onChange={(value) => {
                  setRecord(value === null ? 0 : Number(value));
                }}
              />
              <Button
                size="compact-xs"
                disabled={disabled}
                onClick={() => {
                  void readRgb(record);
                }}
              >
                读取
              </Button>
            </Row>
            <Row label="说明">
              <Text size="xs" c="dimmed" className="control-note">
                记录 1/2/3 只读：用于备份与偏移校验，读取仅切换预览，不会覆盖记录 0
                的涂色草稿。写入永远只针对记录 0。
              </Text>
            </Row>
          </>
        ) : null}
      </div>
    </PaneShell>
  );
}
