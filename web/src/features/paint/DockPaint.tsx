import { useMemo } from "react";

import type { HsColor } from "../../api/types";
import { DockRow } from "../../layout/Dock";
import { hsToCss } from "../../lib/layout";
import { buildPaintLayer } from "../../lib/paintLayer";
import { useDirtyMarker } from "../../lib/useDirtyMarker";
import { findKeyByIndex, useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { HueSlider } from "../../ui/HueSlider";
import { Select } from "../../ui/Select";
import { Switch } from "../../ui/Switch";
import { PaintSwatches } from "./PaintSwatches";

const RECORD_OPTIONS = [
  { value: "0", label: "记录 0（渲染 / 可写）" },
  { value: "1", label: "记录 1（只读）" },
  { value: "2", label: "记录 2（只读）" },
  { value: "3", label: "记录 3（只读）" },
];

/** 上色上下文：画笔、上色层开关、快捷颜色、记录读写。 */
export function DockPaint() {
  const rgb = useApp((state) => state.rgb);
  const rgbReadOnly = useApp((state) => state.rgbReadOnly);
  const layout = useApp((state) => state.layout);
  const snapshot = useApp((state) => state.snapshot);
  const capabilities = useApp((state) => state.capabilities);
  const busy = useApp((state) => state.busy);
  const applyRgb = useApp((state) => state.applyRgb);
  const readRgb = useApp((state) => state.readRgb);
  const clearPaintLayer = useApp((state) => state.clearPaintLayer);
  const notify = useApp((state) => state.notify);
  const confirm = useConfirm((state) => state.confirm);

  const selectedKey = useWorkspace((state) => state.selectedKey);
  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const setRgbDraft = useWorkspace((state) => state.setRgbDraft);
  const paintColor = useWorkspace((state) => state.paintColor);
  const setPaintColor = useWorkspace((state) => state.setPaintColor);
  const paintErase = useWorkspace((state) => state.paintErase);
  const setPaintErase = useWorkspace((state) => state.setPaintErase);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const setPaintEnabled = useWorkspace((state) => state.setPaintEnabled);
  const rgbRecord = useWorkspace((state) => state.rgbRecord);
  const setRgbRecord = useWorkspace((state) => state.setRgbRecord);
  const fillRgb = useWorkspace((state) => state.fillRgb);
  const clearRgb = useWorkspace((state) => state.clearRgb);

  const deviceReady = snapshot.state === "ready";
  const disabled = !deviceReady || busy !== null;
  const recordIsWritable = rgbRecord === 0;
  const supportsPaintLayer = capabilities?.supports_paint_layer === true;
  const selected = findKeyByIndex(layout, selectedKey);

  // 「已锁定且与设备记录 0 不同」才算未保存：未锁定的格子不参与下推，不算脏。
  const paintUnsaved = useMemo(() => {
    if (!rgbDraft) {
      return false;
    }
    return paintLocked.some((locked, cell) => {
      if (!locked) {
        return false;
      }
      const draftColor = rgbDraft[cell];
      if (!draftColor) {
        return false;
      }
      const savedColor = rgb?.[cell];
      if (!savedColor) {
        return true;
      }
      return draftColor.h !== savedColor.h || draftColor.s !== savedColor.s;
    });
  }, [rgbDraft, paintLocked, rgb]);
  // `rgbDraft` 存在 workspace store（还落盘），切走仍在：脏点留着。
  useDirtyMarker("paint", paintUnsaved, true);

  const paintWire = useMemo(
    () => (rgbDraft && layout ? buildPaintLayer(layout, paintLocked, rgbDraft) : null),
    [layout, paintLocked, rgbDraft],
  );

  function selectPaintPreset(color: HsColor): void {
    // 只改画笔颜色；选中的键不被自动上色，避免「切颜色」把当前选中键也涂掉。
    setPaintColor(color);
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

  async function writePainted(): Promise<void> {
    if (!rgbDraft) {
      return;
    }
    const ok = await confirm({
      title: "写入逐键颜色（147 格）并保存？",
      body: "将写入逐键颜色记录 0（固件实际渲染用的记录）的全部 147 格并保存到 EEPROM。整记录写入约需数秒；中途失败会停在当前格，可用方案里的配置备份恢复。\n\n记录 1/2/3 只读。",
      confirmLabel: "写入 147 格",
      danger: true,
    });
    if (!ok) {
      return;
    }
    await applyRgb(rgbDraft, true);
  }

  return (
    <DockRow
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <span className="text-xs text-ink-2">
              {rgbDraft ? `${rgbDraft.length} 格草稿` : "未读取"} ·{" "}
              {rgbRecord === 0 ? "只写记录 0" : "只读预览，不能写入"}
              {rgbRecord !== 0 && rgbReadOnly ? ` · 已读 ${rgbReadOnly.length} 格` : ""}
            </span>
            <span className="text-xs text-faint">
              {selected
                ? `键位 ${selectedKey} · 矩阵槽位 ${selected.matrixCell}${
                    paintLocked[selected.matrixCell] ? " · 已锁定" : ""
                  }`
                : "尚未选中键"}
            </span>
          </div>
          <Button
            variant="ghost"
            size="md"
            disabled={disabled}
            data-testid="paint-read-record"
            onClick={() => {
              void readRecord();
            }}
          >
            读取记录
          </Button>
          <Button
            variant="danger"
            size="lg"
            disabled={disabled || !rgbDraft || !recordIsWritable}
            data-testid="paint-write-record"
            onClick={() => {
              void writePainted();
            }}
          >
            写入 147 格
          </Button>
        </>
      }
    >
      <Field label="画笔" className="w-56" testId="paint-color">
        <div className="flex items-center gap-2">
          <span
            className="h-5 w-5 shrink-0 rounded-xs border border-stroke-strong"
            style={{
              background: paintErase
                ? "linear-gradient(135deg, transparent 44%, var(--error) 44%, var(--error) 56%, transparent 56%), var(--surface-0)"
                : hsToCss(paintColor),
            }}
            aria-hidden="true"
          />
          <span className="num text-xs text-ink-2">
            {paintErase ? "删除色" : `H ${paintColor.h} · S ${paintColor.s}`}
          </span>
        </div>
        <HueSlider
          kind="hue"
          value={paintColor.h}
          min={0}
          max={255}
          step={1}
          ariaLabel="画笔色相"
          disabled={!recordIsWritable}
          testId="paint-hue"
          onChange={(value) => {
            setPaintColor({ ...paintColor, h: value });
          }}
        />
        <HueSlider
          kind="saturation"
          value={paintColor.s}
          min={0}
          max={255}
          step={1}
          hue={paintColor.h}
          ariaLabel="画笔饱和度"
          disabled={!recordIsWritable}
          testId="paint-saturation"
          onChange={(value) => {
            setPaintColor({ ...paintColor, s: value });
          }}
        />
        <span className="text-xs text-faint">
          在模型上点键帽或前灯条即涂色；选用删除色后，点一处清除一处。
        </span>
      </Field>

      <Field
        label="上色层"
        className="w-64"
        testId="paint-layer"
        help={
          supportsPaintLayer
            ? "固件会在每帧效果之后覆写锁定键与前灯条，所以切换灯效或律动都不会改掉已上色的位置。"
            : "当前固件没有上色层，切到动态效果或律动会覆盖已上色键。"
        }
        value={
          <Badge tone={supportsPaintLayer ? "success" : "neutral"}>
            {supportsPaintLayer
              ? `${paintWire?.lockedAddressable ?? 0} 个可寻址灯位`
              : "需固件 69.2.0+"}
          </Badge>
        }
      >
        <Switch
          checked={paintEnabled}
          onChange={setPaintEnabled}
          label="动态灯效 / 律动下保持颜色"
          disabled={!supportsPaintLayer}
          testId="paint-layer-switch"
        />
      </Field>

      <Field label="快捷颜色" className="w-72" testId="paint-presets">
        <PaintSwatches
          active={paintColor}
          eraseActive={paintErase}
          disabled={!recordIsWritable}
          onPick={selectPaintPreset}
          onErase={() => {
            setPaintErase(true);
          }}
        />
        <div className="flex flex-wrap gap-1.5">
          <Button
            size="sm"
            variant="ghost"
            disabled={!recordIsWritable}
            data-testid="paint-fill-all"
            onClick={() => {
              fillRgb(paintColor);
            }}
          >
            填充全部
          </Button>
          <Button
            size="sm"
            variant="subtle"
            disabled={!recordIsWritable}
            data-testid="paint-clear"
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
        </div>
      </Field>

      <Field label="记录" className="w-48" testId="paint-record">
        <Select
          value={String(rgbRecord)}
          options={RECORD_OPTIONS}
          ariaLabel="RGB 记录"
          testId="paint-record-select"
          disabled={disabled}
          onChange={(value) => {
            setRgbRecord(Number(value));
          }}
        />
      </Field>
    </DockRow>
  );
}
