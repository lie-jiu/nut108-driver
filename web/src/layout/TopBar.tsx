import { useEffect, useMemo } from "react";

import { STAGE_LABEL, type DeviceState } from "../api/types";
import type { SettingsSection } from "../features/settings/sections";
import { resolveFirmwareUpdateState } from "../lib/firmwareVersion";
import { useApp } from "../store/app";
import { useWorkspace, type ViewMode } from "../store/workspace";
import { Badge } from "../ui/Badge";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { GearIcon, InfoIcon, LayersIcon } from "../ui/icons";
import { Popover } from "../ui/Popover";
import { Tooltip } from "../ui/Tooltip";

const STATE_LABEL: Record<DeviceState, string> = {
  disconnected: "未连接",
  connecting: "连接中",
  ready: "已连接",
  servicing: "写入中",
};

const STATE_TONE = {
  disconnected: "neutral",
  connecting: "warning",
  ready: "success",
  servicing: "accent",
} as const;

interface Props {
  /** 打开设置抽屉；传分区时直接跳到对应分区。 */
  onOpenSettings: (section?: SettingsSection) => void;
  /** 顶栏宏入口：打开宏浮层。 */
  onOpenMacros: () => void;
  /** 3D 是否可用；不可用时禁用 3D 按钮（Stage 负责回退 2D）。 */
  webglAvailable: boolean;
}

/**
 * 顶栏：品牌、设备胶囊、3D/2D、连接/断开、设置入口。
 *
 * 只留全局动作与一个状态胶囊；产品名、VID:PID、固件版本这些「偶尔要看」的身份信息
 * 收进 ⓘ 弹层，不再用 11px 灰字常显在顶栏里跟主状态抢位置。
 */
export function TopBar({ onOpenSettings, onOpenMacros, webglAvailable }: Props) {
  const snapshot = useApp((state) => state.snapshot);
  const connect = useApp((state) => state.connect);
  const disconnect = useApp((state) => state.disconnect);
  const busy = useApp((state) => state.busy);
  const progress = useApp((state) => state.progress);
  const deviceStatus = useApp((state) => state.deviceStatus);
  const refreshDeviceStatus = useApp((state) => state.refreshDeviceStatus);
  const firmwareCatalog = useApp((state) => state.firmwareCatalog);
  const firmwareLatest = useApp((state) => state.firmwareLatest);
  const viewMode = useWorkspace((state) => state.viewMode);
  const setViewMode = useWorkspace((state) => state.setViewMode);
  const device = snapshot.device;

  // 2 秒轮询一次状态（一包 0x2E，约 3 ms）。只读、不进写事务；设备未就绪时不发。
  useEffect(() => {
    if (snapshot.state !== "ready") {
      return;
    }
    void refreshDeviceStatus();
    const timer = window.setInterval(() => {
      void refreshDeviceStatus();
    }, 2000);
    return () => {
      window.clearInterval(timer);
    };
  }, [snapshot.state, refreshDeviceStatus]);

  const statusText = (() => {
    if (!device || !deviceStatus) {
      return null;
    }
    const parts: string[] = [];
    if (deviceStatus.connection === "usb") {
      parts.push("USB 有线");
    } else if (deviceStatus.connection === "wireless24") {
      parts.push("2.4G");
    } else if (deviceStatus.connection === "bluetooth") {
      parts.push(`蓝牙${deviceStatus.bluetooth_channel ?? ""}（不支持）`);
    } else {
      parts.push("未知连接");
    }
    // 电量只在无线已连接时可信：USB 直连下固件值是初值 100
    if (deviceStatus.transport === "wireless" && deviceStatus.module === "connected") {
      parts.push(`${deviceStatus.battery}%`);
    }
    if (deviceStatus.full) {
      parts.push("已充满");
    } else if (deviceStatus.charging) {
      parts.push("充电中");
    }
    return parts.join(" · ");
  })();

  const progressText =
    progress && progress.status === "started" ? ` · ${STAGE_LABEL[progress.stage]}` : "";

  // 「有新固件」从常驻 Toast 改成顶栏胶囊：不用点开任何页面就知道，也不会挡住舞台。
  const update = useMemo(
    () =>
      resolveFirmwareUpdateState({
        deviceVersion: device?.firmware_version ?? null,
        deviceKind: device?.firmware_kind ?? null,
        bundledVersion:
          firmwareCatalog?.entries.find((entry) => entry.id === "update")?.version ?? null,
        remoteVersion: firmwareLatest?.version ?? null,
      }),
    [device?.firmware_version, device?.firmware_kind, firmwareCatalog, firmwareLatest],
  );

  return (
    <header className="topbar-surface flex h-[var(--topbar-h)] shrink-0 items-center">
      <div className="mx-auto flex w-full max-w-[var(--shell-max)] items-center gap-3 px-[var(--gutter-x)]">
      <div className="flex shrink-0 items-center gap-2">
        <span
          aria-hidden="true"
          className="flex h-7 w-7 items-center justify-center rounded-sm bg-accent font-brand text-sm font-medium text-accent-ink"
        >
          N
        </span>
        <div className="flex flex-col leading-tight">
          <span className="font-brand text-sm text-ink">NUT108</span>
          <span className="hidden text-xs text-faint sm:inline">键盘工作台</span>
        </div>
      </div>

      <div className="flex min-w-0 items-center gap-2">
        <Badge tone={STATE_TONE[snapshot.state]} testId="device-state">
          <span
            aria-hidden="true"
            className="mr-1.5 inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-current align-middle"
          />
          {STATE_LABEL[snapshot.state]}
          {statusText ? (
            <span data-testid="device-status-badge" className="text-ink-2">
              {" "}
              · {statusText}
            </span>
          ) : null}
        </Badge>

        {device ? (
          <Popover
            trigger={
              <IconButton label="设备详情" data-testid="device-details">
                <InfoIcon size={16} />
              </IconButton>
            }
          >
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between gap-2">
                <span className="text-sm text-ink">
                  {device.product_name || "NUT108"}
                </span>
                <Badge tone={STATE_TONE[snapshot.state]}>{STATE_LABEL[snapshot.state]}</Badge>
              </div>
              {statusText ? <span className="num text-ink-2">{statusText}</span> : null}
              <dl className="num grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                <dt className="text-faint">VID:PID</dt>
                <dd className="text-ink-2">
                  {device.vendor_id.toString(16).toUpperCase()}:
                  {device.product_id.toString(16).toUpperCase()}
                </dd>
                <dt className="text-faint">固件</dt>
                <dd className="text-ink-2">{device.firmware_version ?? "—"}</dd>
              </dl>
              <Button
                size="sm"
                variant="ghost"
                className="w-full"
                onClick={() => {
                  onOpenSettings("device");
                }}
              >
                打开设备设置
              </Button>
            </div>
          </Popover>
        ) : (
          <span className="hidden truncate text-xs text-faint lg:inline">
            当前仅预览模型，插上键盘后点「连接键盘」
          </span>
        )}

        {update.outdated && update.targetVersion ? (
          <button
            type="button"
            className="hidden shrink-0 items-center gap-1.5 rounded-pill border border-stroke bg-surface-2 px-2 py-0.5 text-xs text-warning transition-colors duration-[var(--dur-fast)] hover:bg-surface-3 sm:inline-flex"
            data-testid="firmware-chip"
            onClick={() => {
              onOpenSettings("flash");
            }}
          >
            固件 {update.targetVersion} 可用
          </button>
        ) : null}
      </div>

      <div className="ml-auto flex shrink-0 items-center gap-2">
        {busy ? (
          <span className="hidden text-xs text-ink-2 lg:inline" role="status">
            {busy}
            {progressText}
          </span>
        ) : null}

        <div className="flex items-center rounded-sm border border-stroke p-0.5" role="group" aria-label="画布视图">
          {(["3d", "2d"] as ViewMode[]).map((mode) => (
            <button
              key={mode}
              type="button"
              aria-pressed={viewMode === mode}
              disabled={mode === "3d" && !webglAvailable}
              className="h-7 rounded-xs px-2 text-xs text-ink-2 transition-colors duration-[var(--dur-fast)] hover:text-ink aria-pressed:bg-accent-soft aria-pressed:text-accent disabled:cursor-not-allowed disabled:opacity-40"
              onClick={() => {
                setViewMode(mode);
              }}
            >
              {mode.toUpperCase()}
            </button>
          ))}
        </div>

        {snapshot.state === "disconnected" ? (
          <Button
            variant="primary"
            size="sm"
            disabled={busy === "正在连接设备…"}
            onClick={() => {
              void connect();
            }}
          >
            连接键盘
          </Button>
        ) : (
          <Button
            variant="ghost"
            size="sm"
            disabled={snapshot.state === "servicing"}
            onClick={() => {
              void disconnect();
            }}
          >
            断开
          </Button>
        )}

        <Tooltip label="宏编辑器" side="bottom">
          <IconButton label="宏编辑器" data-testid="open-macros" onClick={onOpenMacros}>
            <LayersIcon size={18} />
          </IconButton>
        </Tooltip>

        <Tooltip label="设置" side="bottom">
          <IconButton
            label="设置"
            data-testid="open-settings"
            onClick={() => {
              onOpenSettings();
            }}
          >
            <GearIcon size={18} />
          </IconButton>
        </Tooltip>
      </div>
      </div>
    </header>
  );
}
