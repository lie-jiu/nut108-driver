import { useEffect, useMemo, useState } from "react";

import type { MacroAction } from "../../api/types";
import { DockRow } from "../../layout/Dock";
import { toKeycodeOptions } from "../../lib/keycodes";
import { encodedLength } from "../../lib/macros";
import { useDirtyMarker } from "../../lib/useDirtyMarker";
import { useApp, useConfirm } from "../../store/app";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Collapsible } from "../../ui/Collapsible";
import { Field } from "../../ui/Field";
import { MacroEditor } from "./MacroEditor";

function padToCount(macros: MacroAction[][], count: number): MacroAction[][] {
  return Array.from({ length: count }, (_, index) => macros[index] ?? []);
}

/** 宏上下文：槽位 + 动作编辑器 + 唯一主 CTA「写入键盘」。不再是底部抽屉。 */
export function DockMacros() {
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
  const macroDirty = useMemo(
    () =>
      macros !== null &&
      JSON.stringify(draft) !== JSON.stringify(padToCount(macros.macros, macros.count)),
    [draft, macros],
  );
  // 草稿是组件局部 state，切走即丢：卸载时把脏点一并清掉。
  useDirtyMarker("macros", macroDirty, false);

  const disabled = snapshot.state !== "ready" || busy !== null || !macros;
  const canWrite = !disabled && used <= capacity;

  function updateSlot(actions: MacroAction[]): void {
    setDraft((current) => {
      const next = [...current];
      next[slot] = actions;
      return next;
    });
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

  return (
    <DockRow
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <Badge tone={used > capacity ? "danger" : "neutral"}>
              <span className="num" data-testid="macro-used">
                缓冲 {used} / {capacity} 字节
              </span>
            </Badge>
            <span className="text-xs text-faint">
              {macros ? `编辑 ${macros.count} 条宏 · ${nonEmpty} 条非空` : "宏还没读取"}
              {macros?.warning ? ` · ${macros.warning}` : ""}
            </span>
          </div>
          <Button
            variant="ghost"
            size="md"
            disabled={disabled}
            data-testid="macro-reread"
            onClick={() => {
              void readMacros();
            }}
          >
            重读设备
          </Button>
          <Button
            variant="primary"
            size="lg"
            disabled={!canWrite}
            data-testid="macro-write"
            onClick={() => {
              void write();
            }}
          >
            写入键盘
          </Button>
        </>
      }
    >
      {!macros ? (
        <Field label="宏" className="w-72" testId="macro-empty">
          <span className="text-sm text-ink-2">宏还没读取。连接设备后重试，或直接点「重读设备」。</span>
          <Button
            size="sm"
            variant="ghost"
            className="w-fit"
            data-testid="macro-read"
            onClick={() => {
              void readMacros();
            }}
          >
            读取宏
          </Button>
        </Field>
      ) : (
        <>
          <Field label="槽位" className="w-72" testId="macro-slots">
            <div className="flex max-h-[26vh] flex-wrap gap-1 overflow-y-auto" role="tablist" aria-label="宏槽位">
              {draft.map((macro, index) => (
                <button
                  key={index}
                  type="button"
                  role="tab"
                  aria-selected={index === slot}
                  data-testid={`macro-slot-${index}`}
                  className={`num flex h-8 min-w-[44px] items-center justify-center gap-1 rounded-sm border px-2 text-xs transition-colors duration-[var(--dur-fast)] ${
                    index === slot
                      ? "border-accent bg-accent-soft text-accent"
                      : "border-stroke bg-surface-2 text-ink-2 hover:text-ink"
                  }`}
                  onClick={() => {
                    setSlot(index);
                  }}
                >
                  M{index}
                  {macro.length > 0 ? <span className="text-[10px] text-faint">{macro.length}</span> : null}
                </button>
              ))}
            </div>
          </Field>

          <MacroEditor
            slot={slot}
            actions={draft[slot] ?? []}
            keycodeOptions={keycodeOptions}
            disabled={disabled}
            onChange={updateSlot}
          />

          <Collapsible
            title="编码说明"
            className="w-72 shrink-0"
            testId="macro-help-toggle"
          >
            <div className="flex flex-col gap-1 text-xs text-faint">
              <span>
                每个控制码前必须带 0x01 前缀：点按 = 01 01 + 键码，按下 = 01 02，抬起 = 01 03，延迟 =
                01 04 + 十进制数字 + 7C。每条宏以 00 结尾；容量按设备实读，不按 QMK 默认硬编码。
              </span>
              <span className="text-warning">
                中文输入法会吞宏里的 Enter；验证播放时先切英文。
              </span>
            </div>
          </Collapsible>
        </>
      )}
    </DockRow>
  );
}
