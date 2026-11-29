import { Badge, Button, Group, Stack, Text, Title } from "@mantine/core";

import { STAGE_LABEL, type DeviceState } from "../api/types";
import { useApp } from "../store/app";

export type Page = "keymap" | "lighting" | "macro" | "profiles";

const PAGE_LABEL: Record<Page, string> = {
  keymap: "改键",
  lighting: "灯效",
  macro: "宏",
  profiles: "配置",
};

const STATE_LABEL: Record<DeviceState, string> = {
  disconnected: "未连接",
  connecting: "连接中",
  ready: "已连接",
  servicing: "写入中",
};

const STATE_COLOR: Record<DeviceState, string> = {
  disconnected: "red",
  connecting: "yellow",
  ready: "teal",
  servicing: "blue",
};

export function Titlebar({ page }: { page: Page }) {
  const snapshot = useApp((state) => state.snapshot);
  const connect = useApp((state) => state.connect);
  const disconnect = useApp((state) => state.disconnect);
  const busy = useApp((state) => state.busy);
  const version = useApp((state) => state.version);
  const device = snapshot.device;

  return (
    <header className="titlebar">
      <Group gap="sm">
        <Title order={4}>NUT108 键盘驱动</Title>
        <Text size="xs" c="dimmed">
          {PAGE_LABEL[page]}
        </Text>
      </Group>
      <Group gap="xs">
        <Badge color={STATE_COLOR[snapshot.state]} variant="light" data-testid="device-state">
          {STATE_LABEL[snapshot.state]}
          {device ? ` · ${device.product_id.toString(16).toUpperCase()}` : ""}
        </Badge>
        {device ? (
          <Text size="xs" c="dimmed">
            VIA {device.via_protocol} · {device.firmware_kind}
          </Text>
        ) : null}
        <Text size="xs" c="dimmed">
          v{version}
        </Text>
        {snapshot.state === "disconnected" ? (
          <Button
            size="compact-sm"
            variant="light"
            loading={busy === "正在连接设备…"}
            onClick={() => {
              void connect();
            }}
          >
            连接键盘
          </Button>
        ) : (
          <Button
            size="compact-sm"
            variant="subtle"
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

export function NavRail({ page, onPage }: { page: Page; onPage: (page: Page) => void }) {
  const snapshot = useApp((state) => state.snapshot);
  const device = snapshot.device;
  const profiles = useApp((state) => state.profiles);
  const portable = useApp((state) => state.portable);

  return (
    <nav className="navrail">
      <Stack gap={4}>
        {(Object.keys(PAGE_LABEL) as Page[]).map((key) => (
          <button
            type="button"
            key={key}
            className={key === page ? "nav-item is-active" : "nav-item"}
            onClick={() => {
              onPage(key);
            }}
          >
            {PAGE_LABEL[key]}
          </button>
        ))}
      </Stack>
      <div className="nav-summary">
        <Text size="xs" c="dimmed">
          设备
        </Text>
        <Text size="sm">{device ? device.product_name || "NUT108" : "未连接"}</Text>
        {device ? (
          <>
            <Text size="xs" c="dimmed">
              VID:PID {device.vendor_id.toString(16).toUpperCase()}:
              {device.product_id.toString(16).toUpperCase()}
            </Text>
            <Text size="xs" c="dimmed">
              固件 {device.firmware_version ?? "—"}
            </Text>
          </>
        ) : null}
        <Text size="xs" c="dimmed" mt={8}>
          方案 {profiles.length} 个{portable ? " · 便携模式" : ""}
        </Text>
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
