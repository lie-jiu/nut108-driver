import {
  ActionIcon,
  Badge,
  Button,
  Group,
  NumberInput,
  Select,
  Stack,
  Text,
} from "@mantine/core";
import { useEffect, useMemo, useState } from "react";

import { WEBHID_WARNING, type MacroAction } from "../api/types";
import { PaneShell } from "../components/PaneShell";
import type { Page } from "../components/Shell";
import { toKeycodeOptions } from "../lib/keycodes";
import { actionBytes, encodedLength } from "../lib/macros";
import { useApp, useConfirm } from "../store/app";

const KIND_OPTIONS = [
  { value: "tap", label: "点按" },
  { value: "down", label: "按下" },
  { value: "up", label: "抬起" },
  { value: "delay", label: "延迟" },
];

function padToCount(macros: MacroAction[][], count: number): MacroAction[][] {
  return Array.from({ length: count }, (_, index) => macros[index] ?? []);
}

interface Props {
  page: Page;
  onPage: (page: Page) => void;
}

export function MacroPage({ page, onPage }: Props) {
  const macros = useApp((state) => state.macros);
  const keycodes = useApp((state) => state.keycodes);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const writeMacros = useApp((state) => state.writeMacros);
  const readMacros = useApp((state) => state.readMacros);
  const confirm = useConfirm((state) => state.confirm);

  const [draft, setDraft] = useState<MacroAction[][]>([]);
  const [slot, setSlot] = useState(0);

  useEffect(() => {
    if (macros) {
      setDraft(padToCount(macros.macros, macros.count));
    }
  }, [macros]);

  const keycodeOptions = useMemo(() => toKeycodeOptions(keycodes), [keycodes]);

  const used = useMemo(() => encodedLength(draft), [draft]);
  const capacity = macros?.capacity ?? 0;
  const disabled = snapshot.state !== "ready" || busy !== null || !macros;

  function updateSlot(actions: MacroAction[]): void {
    setDraft((current) => {
      const next = [...current];
      next[slot] = actions;
      return next;
    });
  }

  function updateAction(index: number, action: MacroAction): void {
    const actions = [...(draft[slot] ?? [])];
    actions[index] = action;
    updateSlot(actions);
  }

  async function write(): Promise<void> {
    if (!macros) {
      return;
    }
    const nonEmpty = draft.filter((macro) => macro.length > 0).length;
    if (used > capacity) {
      return;
    }
    const ok = await confirm({
      title: "写入宏缓冲？",
      body: `${WEBHID_WARNING}\n\n将覆盖设备上全部 ${macros.count} 条宏（当前草稿 ${nonEmpty} 条非空，占用 ${used} / ${capacity} 字节）。写入后逐字节读回比对。`,
      confirmLabel: "写入宏",
    });
    if (!ok) {
      return;
    }
    await writeMacros(draft);
  }

  if (!macros) {
    return (
      <PaneShell page={page} onPage={onPage}>
        <div className="pane-empty">
          <Text c="dimmed">
            宏还没读取。确认设备已连接后重试，或点下方按钮。
          </Text>
          <Button
            size="compact-sm"
            variant="light"
            onClick={() => {
              void readMacros();
            }}
          >
            读取宏
          </Button>
        </div>
      </PaneShell>
    );
  }

  const actions = draft[slot] ?? [];

  const submenu = (
    <>
      <div className="pane-menu" role="tablist" aria-label="宏槽位">
        {draft.map((macro, index) => (
          <button
            key={index}
            type="button"
            className={index === slot ? "pane-menu-item is-active" : "pane-menu-item"}
            onClick={() => {
              setSlot(index);
            }}
          >
            M{index}
            {macro.length > 0 ? <span className="pane-menu-dot" /> : null}
            <span className="pane-menu-count">{macro.length}</span>
          </button>
        ))}
      </div>
      <div className="pane-submenu-foot">
        {used} / {capacity} 字节
      </div>
    </>
  );

  return (
    <PaneShell page={page} onPage={onPage} submenu={submenu}>
      <div className="pane-toolbar">
        <div className="pane-toolbar-left">
          <span className="pane-title">宏 · M{slot}</span>
          <Badge color={used > capacity ? "red" : "gray"} variant="light">
            {used} / {capacity} 字节
          </Badge>
          {macros.warning ? (
            <Text size="xs" c="orange">
              {macros.warning}
            </Text>
          ) : null}
        </div>
        <div className="pane-toolbar-right">
          <Button
            size="compact-xs"
            variant="subtle"
            color="gray"
            disabled={disabled}
            onClick={() => {
              void readMacros();
            }}
          >
            重读设备
          </Button>
          <Button
            size="compact-sm"
            color="orange"
            disabled={disabled || used > capacity}
            onClick={() => {
              void write();
            }}
          >
            写入键盘
          </Button>
        </div>
      </div>

      <div className="macro-layout">
        <div className="macro-editor">
          <div className="macro-editor-head">
            <Text size="sm" fw={600}>
              M{slot} 的动作
            </Text>
            <Group gap="xs">
              <Text size="xs" c="dimmed">
                {actions.length} 个动作 ·{" "}
                {actions.reduce((sum, action) => sum + actionBytes(action), 0)} 字节
              </Text>
              <Button
                size="compact-xs"
                variant="light"
                disabled={disabled}
                onClick={() => {
                  updateSlot([...actions, { kind: "tap", keycode: 0x04 }]);
                }}
              >
                + 动作
              </Button>
              <Button
                size="compact-xs"
                variant="subtle"
                color="red"
                disabled={disabled || actions.length === 0}
                onClick={() => {
                  updateSlot([]);
                }}
              >
                清空本条
              </Button>
            </Group>
          </div>

          <div className="macro-list">
            <Stack gap={6}>
              {actions.map((action, index) => (
                <Group key={index} gap="xs" wrap="nowrap" className="macro-row">
                  <Text size="xs" c="dimmed" w={22}>
                    {index + 1}
                  </Text>
                  <Select
                    size="xs"
                    w={92}
                    data={KIND_OPTIONS}
                    value={action.kind}
                    disabled={disabled}
                    onChange={(value) => {
                      if (value === action.kind) {
                        return;
                      }
                      if (value === "delay") {
                        updateAction(index, { kind: "delay", ms: 50 });
                      } else {
                        const keycode = action.kind === "delay" ? 0x04 : action.keycode;
                        updateAction(index, {
                          kind: value === "down" ? "down" : value === "up" ? "up" : "tap",
                          keycode,
                        });
                      }
                    }}
                  />
                  {action.kind === "delay" ? (
                    <NumberInput
                      size="xs"
                      w={110}
                      min={0}
                      max={65535}
                      value={action.ms}
                      disabled={disabled}
                      onChange={(value) => {
                        const ms = typeof value === "number" ? value : Number(value) || 0;
                        updateAction(index, { kind: "delay", ms });
                      }}
                    />
                  ) : (
                    <Select
                      size="xs"
                      style={{ flex: 1 }}
                      searchable
                      limit={40}
                      data={keycodeOptions}
                      value={String(action.keycode)}
                      disabled={disabled}
                      onChange={(value) => {
                        if (value !== null) {
                          updateAction(index, { kind: action.kind, keycode: Number(value) });
                        }
                      }}
                    />
                  )}
                  <ActionIcon
                    size="sm"
                    variant="subtle"
                    color="red"
                    disabled={disabled}
                    aria-label="删除动作"
                    onClick={() => {
                      updateSlot(actions.filter((_, position) => position !== index));
                    }}
                  >
                    ×
                  </ActionIcon>
                </Group>
              ))}
              {actions.length === 0 ? (
                <Text size="xs" c="dimmed">
                  空宏。加动作后写入，设备上这条宏就是空的。
                </Text>
              ) : null}
            </Stack>
          </div>
        </div>

        <div className="macro-help">
          <Stack gap="xs">
            <Text size="sm" fw={600}>
              编码说明
            </Text>
            <Text size="xs" c="dimmed">
              每个控制码前必须带 0x01 前缀：点按 = 01 01 + 键码，按下 = 01 02，抬起 = 01 03，延迟 = 01 04 + 十进制数字 + 7C。
            </Text>
            <Text size="xs" c="dimmed">
              每条宏以 00 结尾；缓冲最后一个是「写入完成」标记，必须以 0 收尾。本机容量来自设备（实测 16 条 / 1380 字节），不按 QMK 默认 510 硬编码。
            </Text>
            <Text size="xs" c="orange">
              中文输入法会吞宏里的 Enter；验证播放时先切英文。
            </Text>
            <Text size="xs" c="dimmed">
              文本输入（Text）暂不支持：官方编码没有独立文本动作，避免伪造能力。
            </Text>
          </Stack>
        </div>
      </div>
    </PaneShell>
  );
}
