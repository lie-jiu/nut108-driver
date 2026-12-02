import { Button, Group, Text, Tooltip } from "@mantine/core";
import type { ReactElement } from "react";

import { STAGE_LABEL, type DeviceState } from "../api/types";
import { useApp } from "../store/app";

export type Page = "keymap" | "lighting" | "rhythm" | "macro" | "profiles";

const PAGE_LABEL: Record<Page, string> = {
  keymap: "改键",
  lighting: "灯效",
  rhythm: "律动",
  macro: "宏",
  profiles: "配置",
};

const STATE_LABEL: Record<DeviceState, string> = {
  disconnected: "未连接",
  connecting: "连接中",
  ready: "已连接",
  servicing: "写入中",
};

function KeymapIcon() {
  return (
    <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" strokeWidth="1.7">
      <rect x="2.5" y="5.5" width="19" height="13" rx="2.5" />
      <path d="M6 9.5h.01M9.5 9.5h.01M13 9.5h.01M16.5 9.5h.01M20 9.5h.01M6 12.8h.01M9.5 12.8h.01M13 12.8h.01M16.5 12.8h.01M20 12.8h.01M8 16h8" />
    </svg>
  );
}

function LightingIcon() {
  return (
    <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" strokeWidth="1.7">
      <path d="M9 18h6M10 21h4" />
      <path d="M12 3a6 6 0 0 0-3.6 10.8c.6.5 1.1 1.2 1.1 2V16h5v-.2c0-.8.5-1.5 1.1-2A6 6 0 0 0 12 3Z" />
    </svg>
  );
}

function RhythmIcon() {
  return (
    <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" strokeWidth="1.7">
      <path d="M3 13h2l2-6 3 12 3-15 3 12 2-5h3" />
    </svg>
  );
}

function MacroIcon() {
  return (
    <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" strokeWidth="1.7">
      <rect x="3" y="4.5" width="18" height="15" rx="2.5" />
      <path d="M7.5 9.5h4M7.5 13h6M7.5 16.5h3.5" />
      <path d="m15.5 11 3 2.5-3 2.5" />
    </svg>
  );
}

function ProfilesIcon() {
  return (
    <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" strokeWidth="1.7">
      <path d="M5 3.5h10l4 4v13H5z" />
      <path d="M15 3.5v4h4M8 12h8M8 15.5h8M8 8.5h4" />
    </svg>
  );
}

const PAGE_ICON: Record<Page, () => ReactElement> = {
  keymap: KeymapIcon,
  lighting: LightingIcon,
  rhythm: RhythmIcon,
  macro: MacroIcon,
  profiles: ProfilesIcon,
};

/** VIA GlobalMenu 风格顶栏：浅灰底、深色图标、中间设备信息。 */
export function Titlebar() {
  const snapshot = useApp((state) => state.snapshot);
  const connect = useApp((state) => state.connect);
  const disconnect = useApp((state) => state.disconnect);
  const busy = useApp((state) => state.busy);
  const version = useApp((state) => state.version);
  const device = snapshot.device;

  return (
    <header className="globalmenu">
      <div className="brand">
        <span className="brand-mark">N</span>
        <span className="brand-name">NUT108</span>
        <span className="brand-sub">VIA compatible</span>
      </div>

      <div className="titlebar-device">
        <span className={`device-dot is-${snapshot.state}`} />
        <span className="device-name" data-testid="device-state">
          {device
            ? `${STATE_LABEL[snapshot.state]} · ${device.product_name || "NUT108"}`
            : STATE_LABEL[snapshot.state]}
        </span>
        {device ? (
          <span className="device-meta">
            VID:PID {device.vendor_id.toString(16).toUpperCase()}:
            {device.product_id.toString(16).toUpperCase()} · VIA {device.via_protocol} ·{" "}
            {device.firmware_kind}
          </span>
        ) : (
          <span className="device-meta">{STATE_LABEL[snapshot.state]}</span>
        )}
      </div>

      <Group gap="xs" wrap="nowrap" className="globalmenu-right">
        <Text size="xs" className="globalmenu-version" visibleFrom="sm">
          v{version}
        </Text>
        {snapshot.state === "disconnected" ? (
          <Button
            size="compact-xs"
            className="globalmenu-action"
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
            color="dark"
            disabled={snapshot.state === "servicing"}
            onClick={() => {
              void disconnect();
            }}
          >
            断开
          </Button>
        )}
      </Group>
    </header>
  );
}

/** VIA MenuCell：底部面板左侧的模块图标栏。 */
export function PaneRail({ page, onPage }: { page: Page; onPage: (page: Page) => void }) {
  const snapshot = useApp((state) => state.snapshot);

  return (
    <nav className="pane-rail" aria-label="模块">
      <div className="pane-rail-group">
        {(Object.keys(PAGE_LABEL) as Page[]).map((key) => {
          const Icon = PAGE_ICON[key];
          return (
            <Tooltip key={key} label={PAGE_LABEL[key]} position="right" withArrow>
              <button
                type="button"
                className={key === page ? "pane-rail-item is-active" : "pane-rail-item"}
                aria-label={PAGE_LABEL[key]}
                aria-current={key === page ? "page" : undefined}
                onClick={() => {
                  onPage(key);
                }}
              >
                <Icon />
              </button>
            </Tooltip>
          );
        })}
      </div>
      <div className="pane-rail-foot">
        <span className={`device-dot is-${snapshot.state}`} title={STATE_LABEL[snapshot.state]} />
      </div>
    </nav>
  );
}

export function StatusBar() {
  const busy = useApp((state) => state.busy);
  const progress = useApp((state) => state.progress);
  const lastError = useApp((state) => state.lastError);
  const snapshot = useApp((state) => state.snapshot);

  const progressText =
    progress && progress.status === "started" ? ` · ${STAGE_LABEL[progress.stage]}…` : "";
  const text = lastError
    ? `错误：${lastError}`
    : busy
      ? `${busy}${progressText}`
      : snapshot.state === "ready"
        ? "就绪（空闲时不轮询设备）"
        : "等待设备";

  return (
    <footer className={lastError ? "statusbar is-error" : "statusbar"}>
      <span>{text}</span>
      <span className="statusbar-meta">
        {snapshot.device ? `协议 ${snapshot.device.via_protocol}` : "协议 —"} · rev{" "}
        {snapshot.revision}
      </span>
    </footer>
  );
}
