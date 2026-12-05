import { useMemo } from "react";

import { DockRow } from "../../layout/Dock";
import { MATRIX_CELLS } from "../../lib/layout";
import { useApp, useConfirm } from "../../store/app";
import { useWorkspace } from "../../store/workspace";
import { Badge } from "../../ui/Badge";
import { Button } from "../../ui/Button";
import { Field } from "../../ui/Field";
import { useRemapChanged, useRemapDraft } from "./remapDraft";

/** 改键上下文：层选择 + 草稿摘要 + 丢弃 + 唯一主 CTA「应用本层」。 */
export function DockRemap() {
  const keymap = useApp((state) => state.keymap);
  const snapshot = useApp((state) => state.snapshot);
  const busy = useApp((state) => state.busy);
  const applyLayer = useApp((state) => state.applyLayer);
  const confirm = useConfirm((state) => state.confirm);

  const selectedKey = useWorkspace((state) => state.selectedKey);

  const layer = useRemapDraft((state) => state.layer);
  const draft = useRemapDraft((state) => state.draft);
  const setLayer = useRemapDraft((state) => state.setLayer);
  const clear = useRemapDraft((state) => state.clear);
  const changed = useRemapChanged();

  const layerCount = keymap?.layers ?? 5;
  const disabled = snapshot.state !== "ready" || busy !== null;

  const base = useMemo(() => {
    if (!keymap) {
      return [] as number[];
    }
    const cells = keymap.rows * keymap.cols;
    const start = layer * cells;
    return keymap.keycodes.slice(start, start + cells);
  }, [keymap, layer]);

  async function apply(): Promise<void> {
    if (!keymap) {
      return;
    }
    const keys = base.map((raw, index) => draft.get(index) ?? raw);
    const ok = await confirm({
      title: `写入第 ${layer} 层键位？`,
      body: `本次将改动 ${changed} 个键位；写入后会逐键读回比对，不一致立即报错。`,
      confirmLabel: "写入并读回",
    });
    if (!ok) {
      return;
    }
    const diffs = await applyLayer(layer, keys);
    if (diffs !== null && diffs.length === 0) {
      clear();
    }
  }

  return (
    <DockRow
      actions={
        <>
          <div className="flex flex-col items-end gap-1">
            <Badge tone={changed > 0 ? "accent" : "neutral"}>
              {changed > 0 ? `${changed} 处待写入` : "无改动"}
            </Badge>
            <span className="text-xs text-faint">
              {selectedKey === null
                ? "点键帽选中，再在右侧面板里挑功能"
                : `已选中键位 ${selectedKey}；右侧面板可改功能`}
            </span>
          </div>
          <Button
            variant="ghost"
            size="md"
            disabled={draft.size === 0}
            data-testid="remap-discard"
            onClick={clear}
          >
            丢弃草稿
          </Button>
          <Button
            variant="primary"
            size="lg"
            data-testid="apply-layer"
            disabled={disabled || changed === 0}
            onClick={() => {
              void apply();
            }}
          >
            应用本层
          </Button>
        </>
      }
    >
      <Field
        label="编辑层"
        className="w-72"
        testId="remap-layers"
        hint="层号 0 基：第 0 层是基础层；切换层会清空当前草稿"
      >
        <div className="flex items-center gap-1" role="tablist" aria-label="键位层">
          {Array.from({ length: layerCount }, (_, index) => (
            <button
              key={index}
              type="button"
              role="tab"
              data-testid={`layer-tab-${index}`}
              aria-selected={index === layer}
              aria-label={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
              title={index === 0 ? "第 0 层（基础层）" : `第 ${index} 层`}
              className={`h-9 min-w-[44px] rounded-sm border text-sm transition-colors duration-[var(--dur-fast)] ${
                index === layer
                  ? "border-accent bg-accent-soft text-accent"
                  : "border-stroke bg-surface-2 text-ink-2 hover:text-ink"
              }`}
              onClick={() => {
                setLayer(index);
              }}
            >
              {index}
            </button>
          ))}
        </div>
      </Field>

      <Field label="当前层" className="w-56" testId="remap-summary">
        <span className="num text-sm text-ink">
          第 {layer} 层 · {keymap ? `${base.length} 个矩阵槽位` : `${MATRIX_CELLS} 个矩阵槽位（未读取）`}
        </span>
        <span className="text-xs text-faint">
          写入后逐键读回比对，不一致立即报错；应用前自动备份当前键位。
        </span>
      </Field>
    </DockRow>
  );
}
