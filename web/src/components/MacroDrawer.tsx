import {
  ActionIcon,
  Badge,
  Button,
  Group,
  NumberInput,
  Select,
  Text,
} from "@mantine/core";
import { useEffect, useMemo, useState } from "react";

import type { MacroAction } from "../api/types";
import { toKeycodeOptions } from "../lib/keycodes";
import { actionBytes, encodedLength } from "../lib/macros";
import { useApp, useConfirm } from "../store/app";
import { KeyboardIcon } from "./icons";

const KIND_OPTIONS = [
  { value: "tap", label: "点按" },
  { value: "down", label: "按下" },
  { value: "up", label: "抬起" },
  { value: "delay", label: "延迟" },
];

function padToCount(macros: MacroAction[][], count: number): MacroAction[][] {
  return Array.from({ length: count }, (_, index) => macros[index] ?? []);
}

function ChevronIcon({ open }: { open: boolean }) {
  return (
    <svg
      viewBox="0 0 24 24"
      width="16"
      height="16"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      className={open ? "macro-chevron is-open" : "macro-chevron"}
      aria-hidden
    >
      <path d="m6 14 6-6 6 6" />
    </svg>
  );
}

/**
 * 底部宏抽屉：收起时只留一条细栏；展开后是覆盖在灯效栏之上的浮层。
 *
 * 灯效栏始终留在 DOM 里，宏抽屉只盖住它；收起后灯效栏的草稿、当前模式
 * 和滚动位置都原样恢复，两套编辑状态互不影响。
 */
export function MacroDrawer({ open, onToggle }: { open: boolean; onToggle: () => void }) {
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
  const nonEmpty = draft.filter((macro) => macro.length > 0).length;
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
    if (!macros || used > capacity) {
      return;
    }
    const ok = await confirm({
      title: "写入宏缓冲？",
      body: `将覆盖设备上全部 ${macros.count} 条宏（当前草稿 ${nonEmpty} 条非空，占用 ${used} / ${capacity} 字节）。写入后逐字节读回比对。`,
      confirmLabel: "写入宏",
    });
    if (ok) {
      await writeMacros(draft);
    }
  }

  const actions = draft[slot] ?? [];
  const canWrite = !disabled && used <= capacity;

  return (
    <section
      className={open ? "macro-drawer is-open" : "macro-drawer"}
      aria-label="宏编辑抽屉"
      data-testid="macro-drawer"
    >
      {open ? (
        <div className="macro-drawer-panel">
          <div className="macro-drawer-head">
            <div className="macro-drawer-title">
              <span className="macro-drawer-eyebrow">底部抽屉</span>
              <b>宏编辑</b>
              <span>
                覆盖在灯效栏上方 · 收起后灯效设置原样保留
              </span>
            </div>
            <Group gap="xs" wrap="nowrap">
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
                disabled={!canWrite}
                data-testid="macro-write"
                onClick={() => {
                  void write();
                }}
              >
                写入键盘
              </Button>
            </Group>
          </div>

          <div className="macro-drawer-body">
            {!macros ? (
              <div className="macro-empty">
                <Text size="sm" c="dimmed">
                  宏还没读取。连接设备后重试，或直接点「重读设备」。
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
            ) : (
              <>
                <div className="macro-slots" role="tablist" aria-label="宏槽位">
                  {draft.map((macro, index) => (
                    <button
                      key={index}
                      type="button"
                      role="tab"
                      aria-selected={index === slot}
                      className={index === slot ? "macro-slot is-active" : "macro-slot"}
                      onClick={() => {
                        setSlot(index);
                      }}
                    >
                      <span>M{index}</span>
                      {macro.length > 0 ? <i className="macro-slot-dot" /> : null}
                      <span className="macro-slot-count">{macro.length}</span>
                    </button>
                  ))}
                </div>

                <div className="macro-editor">
                  <div className="macro-editor-head">
                    <div className="macro-editor-copy">
                      <Text size="sm" fw={600}>
                        M{slot} 的动作
                      </Text>
                      <Text size="xs" c="dimmed">
                        {actions.length} 个动作 ·{" "}
                        {actions.reduce((sum, action) => sum + actionBytes(action), 0)} 字节
                        {" · "}
                        <span data-testid="macro-used">
                          缓冲 {used} / {capacity} 字节
                        </span>
                      </Text>
                    </div>
                    <Group gap="xs">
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
                    {actions.map((action, index) => (
                      <Group key={index} gap="xs" wrap="nowrap" className="macro-row">
                        <Text size="xs" c="dimmed" w={22}>
                          {index + 1}
                        </Text>
                        <Select
                          size="xs"
                          w={88}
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
                            w={112}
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
                  </div>
                </div>

                <div className="macro-help">
                  <Text size="sm" fw={600}>
                    编码说明
                  </Text>
                  <Text size="xs" c="dimmed">
                    每个控制码前必须带 0x01 前缀：点按 = 01 01 + 键码，按下 = 01 02，抬起 =
                    01 03，延迟 = 01 04 + 十进制数字 + 7C。每条宏以 00 结尾；容量按设备实读，不按 QMK
                    默认硬编码。
                  </Text>
                  <Text size="xs" c="orange">
                    中文输入法会吞宏里的 Enter；验证播放时先切英文。
                  </Text>
                </div>
              </>
            )}
          </div>
        </div>
      ) : null}

      <button
        type="button"
        className="macro-drawer-handle"
        aria-expanded={open}
        aria-label={open ? "收起宏抽屉" : "展开宏抽屉"}
        data-testid="macro-toggle"
        onClick={onToggle}
      >
        <span className="macro-handle-icon" aria-hidden>
          <KeyboardIcon size={15} />
        </span>
        <span className="macro-handle-title">宏</span>
        <span className="macro-handle-summary">
          {macros ? `M${slot} · ${used} / ${capacity} 字节` : "未读取"}
        </span>
        {macros && macros.warning ? <Badge color="orange" size="xs">注意</Badge> : null}
        <span className="macro-handle-spacer" />
        <span className="macro-handle-hint">
          {open
            ? "覆盖灯效栏 · 点此收起"
            : macros
              ? `点此展开，编辑 ${macros.count} 条宏`
              : "点此展开编辑宏"}
        </span>
        <ChevronIcon open={open} />
      </button>
    </section>
  );
}
