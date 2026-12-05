import { useState } from "react";

import { Button } from "./Button";
import { Dialog } from "./Dialog";

interface Props {
  open: boolean;
  title: string;
  label: string;
  initialValue: string;
  onConfirm: (value: string) => void;
  onClose: () => void;
  testId?: string;
}

/**
 * 单行文本输入弹窗：方案命名、导入导出路径等「一句话就能说清」的输入。
 * 调用方在不需要时直接卸载本组件，输入内容不会跨次保留。
 */
export function PromptDialog({
  open,
  title,
  label,
  initialValue,
  onConfirm,
  onClose,
  testId = "prompt",
}: Props) {
  const [value, setValue] = useState(initialValue);

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          onClose();
        }
      }}
      title={title}
      testId={`${testId}-dialog`}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button
            variant="primary"
            data-testid={`${testId}-confirm`}
            onClick={() => {
              onConfirm(value);
            }}
          >
            确定
          </Button>
        </>
      }
    >
      <label className="flex flex-col gap-1.5">
        <span className="text-xs text-ink-2">{label}</span>
        <input
          type="text"
          value={value}
          autoFocus
          data-testid={`${testId}-input`}
          className="h-9 rounded-sm border border-stroke-strong bg-surface-0 px-3 text-sm text-ink transition-colors duration-[var(--dur-fast)] hover:border-accent"
          onChange={(event) => {
            setValue(event.target.value);
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              onConfirm(value);
            }
          }}
        />
      </label>
    </Dialog>
  );
}
