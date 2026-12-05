import { useConfirm } from "../store/app";
import { WriteWarning } from "../components/WriteWarning";
import { Button } from "./Button";
import { Dialog } from "./Dialog";

/**
 * 全局确认框：所有写设备动作都必须先经过它。
 *
 * 取消路径必须零写命令 —— 这一点由 `tools/ui-smoke.mjs` 用
 * `window.__nut108Mock.calls` 计数守住，重构时不要绕过。
 */
export function ConfirmDialog() {
  const pending = useConfirm((state) => state.pending);
  const settle = useConfirm((state) => state.settle);

  return (
    <Dialog
      open={pending !== null}
      onOpenChange={(open) => {
        if (!open) {
          settle(false);
        }
      }}
      title={pending?.title ?? ""}
      testId="confirm-dialog"
      footer={
        <>
          <Button
            variant="ghost"
            data-testid="confirm-cancel"
            onClick={() => {
              settle(false);
            }}
          >
            取消
          </Button>
          <Button
            variant={pending?.danger ? "danger" : "primary"}
            data-testid="confirm-ok"
            onClick={() => {
              settle(true);
            }}
          >
            {pending?.confirmLabel ?? "确认"}
          </Button>
        </>
      }
    >
      {pending ? (
        <>
          <p className="text-sm leading-relaxed whitespace-pre-wrap text-ink-2">{pending.body}</p>
          <WriteWarning />
        </>
      ) : null}
    </Dialog>
  );
}
