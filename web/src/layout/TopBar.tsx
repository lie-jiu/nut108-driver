import { useEffect } from "react";

import { STAGE_LABEL, type DeviceState } from "../api/types";
import { useApp } from "../store/app";
import { useWorkspace, type ViewMode } from "../store/workspace";
import { Badge } from "../ui/Badge";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { GearIcon } from "../ui/icons";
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
  onOpenSettings: () => void;
  /** 3D 是否可用；不可用时禁用 3D 按钮（Stage 负责回退 2D）。 */
  webglAvailable: boolean;
}

/** 顶栏：品牌、设备胶囊、3D/2D、连接/断开、设置入口。只放全局动作。 */
export function TopBar({ onOpenSettings, webglAvailable }: Props) {
  const snapshot = useApp((state) => state.snapshot);
  const connect = useApp((state) => state.connect);
  const disconnect = useApp((state) => state.disconnect);
  const busy = useApp((state) => state.busy);
  const progress = useApp((state) => state.progress);
  const deviceStatus = useApp((state) => state.deviceStatus);
  const refreshDeviceStatus = useApp((state) => state.refreshDeviceStatus);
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

  return (
    <header className="topbar-surface flex h-[var(--topbar-h)] shrink-0 items-center gap-4 px-4">
      <div className="flex shrink-0 items-center gap-2">
        <span
          aria-hidden="true"
          className="flex h-7 w-7 items-center justify-center rounded-sm bg-accent font-brand text-sm font-semibold text-accent-ink"
        >
          N
        </span>
        <div className="flex flex-col leading-tight">
          <span className="font-brand text-sm text-ink">NUT108</span>
          <span className="hidden text-xs text-faint sm:inline">键盘工作台</span>
        </div>
      </div>

      <div className="flex min-w-0 items-center gap-2">
        <span className="flex min-w-0 max-w-[46vw]">
          <Badge tone={STATE_TONE[snapshot.state]} testId="device-state">
            {device
              ? `${STATE_LABEL[snapshot.state]} · ${device.product_name || "NUT108"}`
              : STATE_LABEL[snapshot.state]}
          </Badge>
        </span>
        {statusText ? (
          <span className="hidden md:flex">
            <Badge tone="neutral" testId="device-status-badge">
              {statusText}
            </Badge>
          </span>
        ) : null}
        {device ? (
          <span className="num hidden truncate text-xs text-faint xl:inline">
            VID:PID {device.vendor_id.toString(16).toUpperCase()}:
            {device.product_id.toString(16).toUpperCase()} · 固件{" "}
            {device.firmware_version ?? "—"}
          </span>
        ) : (
          <span className="hidden truncate text-xs text-faint xl:inline">
            当前仅预览模型，插上键盘后点「连接键盘」
          </span>
        )}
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

        <Tooltip label="设置" side="bottom">
          <IconButton label="设置" data-testid="open-settings" onClick={onOpenSettings}>
            <GearIcon size={18} />
          </IconButton>
        </Tooltip>
      </div>
    </header>
  );
}
