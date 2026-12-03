import { Button, Text, Tooltip } from "@mantine/core";
import { useEffect } from "react";

import { STAGE_LABEL, type DeviceState } from "../api/types";
import { useApp } from "../store/app";

const STATE_LABEL: Record<DeviceState, string> = {
  disconnected: "未连接",
  connecting: "连接中",
  ready: "已连接",
  servicing: "写入中",
};

function GearIcon() {
  return (
    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.7">
      <circle cx="12" cy="12" r="3.2" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06-2.87 2.87-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21h-4v-.05a1.7 1.7 0 0 0-1-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06-2.87-2.87.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.55-1H3v-4h.05a1.7 1.7 0 0 0 1.55-1 1.7 1.7 0 0 0-.34-1.87l-.06-.06 2.87-2.87.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.55V3h4v.05a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06 2.87 2.87-.06.06A1.7 1.7 0 0 0 19.4 9a1.7 1.7 0 0 0 1.55 1H21v4h-.05a1.7 1.7 0 0 0-1.55 1Z" />
    </svg>
  );
}

/** 单页工作台顶栏：品牌、设备状态、连接动作、统一设置入口。 */
export function WorkspaceBar({ onOpenSettings }: { onOpenSettings: () => void }) {
  const snapshot = useApp((state) => state.snapshot);
  const connect = useApp((state) => state.connect);
  const disconnect = useApp((state) => state.disconnect);
  const busy = useApp((state) => state.busy);
  const progress = useApp((state) => state.progress);
  const version = useApp((state) => state.version);
  const deviceStatus = useApp((state) => state.deviceStatus);
  const refreshDeviceStatus = useApp((state) => state.refreshDeviceStatus);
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

  const statusBadge = (() => {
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
    <header className="wb">
      <div className="wb-brand">
        <span className="wb-mark">N</span>
        <div className="wb-brand-copy">
          <span className="wb-name">NUT108</span>
          <span className="wb-sub">键盘工作台</span>
        </div>
      </div>

      <div className="wb-device">
        <span className={`device-dot is-${snapshot.state}`} />
        <span className="wb-device-name" data-testid="device-state">
          {device
            ? `${STATE_LABEL[snapshot.state]} · ${device.product_name || "NUT108"}`
            : STATE_LABEL[snapshot.state]}
        </span>
        {statusBadge ? (
          <span className="wb-status-badge" data-testid="device-status-badge">
            {statusBadge}
          </span>
        ) : null}
        {device ? (
          <span className="wb-device-meta">
            VID:PID {device.vendor_id.toString(16).toUpperCase()}:
            {device.product_id.toString(16).toUpperCase()} · 固件 {device.firmware_version ?? "—"}
          </span>
        ) : (
          <span className="wb-device-meta">当前仅预览模型，插上键盘后点「连接键盘」</span>
        )}
      </div>

      <div className="wb-actions">
        {busy ? (
          <span className="wb-busy" role="status">
            {busy}
            {progressText}
          </span>
        ) : null}
        <Text size="xs" className="wb-version" visibleFrom="md">
          v{version || "—"}
        </Text>
        {snapshot.state === "disconnected" ? (
          <Button
            size="compact-xs"
            className="wb-connect"
            loading={busy === "正在连接设备…"}
            onClick={() => {
              void connect();
            }}
          >
            连接键盘
          </Button>
        ) : (
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={snapshot.state === "servicing"}
            onClick={() => {
              void disconnect();
            }}
          >
            断开
          </Button>
        )}
        <Tooltip label="设置" position="bottom-end" withArrow>
          <button
            type="button"
            className="wb-icon-btn"
            aria-label="设置"
            data-testid="open-settings"
            onClick={onOpenSettings}
          >
            <GearIcon />
          </button>
        </Tooltip>
      </div>
    </header>
  );
}
