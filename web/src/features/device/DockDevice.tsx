import { useEffect, useState } from "react";

import { DockRow } from "../../layout/Dock";
import { useApp, useConfirm } from "../../store/app";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { NumberInput } from "../../ui/NumberInput";
import { ArrowLight } from "./ArrowLight";
import { DeviceColors } from "./DeviceColors";

/** 设备上下文：设备信息、休眠、灯色只读预览、装饰灯。刷机已独立成「刷机」页（见 `DfuPage`）。 */
export function DockDevice() {
  const snapshot = useApp((state) => state.snapshot);
  const capabilities = useApp((state) => state.capabilities);
  const sleep = useApp((state) => state.sleep);
  const busy = useApp((state) => state.busy);
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const writeSleep = useApp((state) => state.writeSleep);
  const confirm = useConfirm((state) => state.confirm);

  const [sleepDraft, setSleepDraft] = useState<number>(sleep ?? 7);

  useEffect(() => {
    if (sleep !== null) {
      setSleepDraft(sleep);
    }
  }, [sleep]);

  const device = snapshot.device;
  const deviceReady = snapshot.state === "ready";
  const disabled = !deviceReady || busy !== null;

  async function writeSleepMinutes(): Promise<void> {
    const ok = await confirm({
      title: "写入休眠时间？",
      body: `将把休眠时间设为 ${sleepDraft} 分钟并读回校验。`,
      confirmLabel: "写入",
    });
    if (ok) {
      await writeSleep(sleepDraft);
    }
  }

  return (
    /* 设备身份（产品名 / VID:PID / 固件）在顶栏 ⓘ 弹层里，坞里不再重复一遍；
       这一页没有全局 CTA，每项写入各自带按钮，所以不占右侧动作列。 */
    <DockRow>
      <Field
        label="休眠"
        className="w-48"
        testId="device-sleep"
        help={`单位分钟，0 = 不休眠；写入后会读回校验。当前 ${sleep === null ? "—" : `${sleep} 分钟`}`}
      >
        <div className="flex items-center gap-2">
          <NumberInput
            value={sleepDraft}
            min={0}
            max={255}
            suffix="分钟"
            aria-label="休眠分钟"
            data-testid="sleep-input"
            disabled={disabled}
            onChange={(value) => {
              setSleepDraft(Math.max(0, Math.min(255, Math.round(value))));
            }}
          />
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled}
            data-testid="sleep-write"
            onClick={() => {
              void writeSleepMinutes();
            }}
          >
            写入
          </Button>
        </div>
      </Field>

      <DeviceColors disabled={disabled} rhythmRunning={rhythmRunning} />
      <ArrowLight disabled={disabled} />

      <Field label="设备信息" className="w-48" testId="device-identity">
        <span className="text-sm text-ink">{device?.product_name || "NUT108"}</span>
        <span className="num text-xs text-faint">
          {device
            ? `VID:PID ${device.vendor_id.toString(16).toUpperCase()}:${device.product_id
                .toString(16)
                .toUpperCase()} · 固件 ${device.firmware_version ?? "—"}`
            : "未连接 · 当前为预览模型"}
        </span>
      </Field>

      <Field label="能力" className="w-56" testId="device-capabilities">
        <div className="flex flex-col gap-1 text-xs text-ink-2">
          <span>
            上色层：{capabilities?.supports_paint_layer ? "支持（69.2.0+）" : "不支持"}
          </span>
          <span>
            灯色回读：{capabilities?.supports_led_readback ? "支持（69.1.0+）" : "不支持"}
          </span>
          <span>装饰灯：{capabilities?.supports_arrow_light ? "支持（69.0.3+）" : "不支持"}</span>
          <span>设备状态：{capabilities?.supports_device_status ? "支持（69.1.0+）" : "不支持"}</span>
        </div>
      </Field>
    </DockRow>
  );
}
