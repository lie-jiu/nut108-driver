import { useEffect, useState } from "react";

import { DockRow } from "../../layout/Dock";
import { useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { NumberInput } from "../../ui/NumberInput";
import { Switch } from "../../ui/Switch";
import { DeviceColors } from "./DeviceColors";

/** 设备设置：设备信息、休眠、灯色只读预览、能力。装饰灯已拆成舞台独立浮层。 */
export function DockDevice() {
  const snapshot = useApp((state) => state.snapshot);
  const capabilities = useApp((state) => state.capabilities);
  const sleep = useApp((state) => state.sleep);
  const busy = useApp((state) => state.busy);
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const writeSleep = useApp((state) => state.writeSleep);
  const ledPreview = useApp((state) => state.ledPreview);
  const setLedPreview = useApp((state) => state.setLedPreview);
  const confirm = useConfirm((state) => state.confirm);

  const keepLivePreview = useWorkspace((state) => state.keepLivePreview);
  const setKeepLivePreview = useWorkspace((state) => state.setKeepLivePreview);

  const [sleepDraft, setSleepDraft] = useState<number>(sleep ?? 7);

  useEffect(() => {
    if (sleep !== null) {
      setSleepDraft(sleep);
    }
  }, [sleep]);

  const deviceReady = snapshot.state === "ready";
  const disabled = !deviceReady || busy !== null;
  const readbackSupported = capabilities?.supports_led_readback === true;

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
    /* 设备身份（产品名 / VID:PID / 固件）在顶栏 ⓘ 弹层里，这里不再重复；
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

      <Field
        label="保持开启实时预览"
        className="w-64"
        testId="device-keep-preview"
        help="开启后，设备就绪且没有律动/贪吃蛇接管时自动把实时预览拉回来；只影响本机，不写设备。"
      >
        <div className="flex items-center justify-between gap-2">
          <span className="text-sm text-ink-2">
            {ledPreview ? "当前正在预览" : "当前未开启"}
          </span>
          <Switch
            checked={keepLivePreview}
            onChange={(checked) => {
              setKeepLivePreview(checked);
              if (checked && readbackSupported && deviceReady && !ledPreview && !rhythmRunning) {
                void setLedPreview(true);
              }
            }}
            label="保持开启实时预览"
            showLabel={false}
            disabled={!readbackSupported}
            testId="keep-live-preview-switch"
          />
        </div>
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
