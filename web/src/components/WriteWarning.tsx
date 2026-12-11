import { useState } from "react";

import { WEBHID_WARNING } from "../api/types";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";

/** 「不再提示」持久化标记；只影响这台机器上的提示，不写设备。 */
const STORAGE_KEY = "nut108.write-warning-dismissed";

function wasDismissed(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function rememberDismissed(): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, "1");
  } catch {
    // localStorage 不可用时只是下次启动还会再提示一次
  }
}

/**
 * 启动时的官方网页驱动占用提示。
 *
 * 这条提示不再塞进每一个写操作确认框：写灯效等高频动作会被它拖慢，
 * 所以改为每次启动弹一次，并提供「不再提示」。
 */
export function WriteWarningDialog() {
  const [open, setOpen] = useState(() => !wasDismissed());

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
      }}
      title="写入前请关闭官方网页驱动"
      testId="write-warning-dialog"
      footer={
        <>
          <Button
            variant="ghost"
            data-testid="write-warning-never"
            onClick={() => {
              rememberDismissed();
              setOpen(false);
            }}
          >
            不再提示
          </Button>
          <Button
            variant="primary"
            data-testid="write-warning-ok"
            onClick={() => {
              setOpen(false);
            }}
          >
            我知道了
          </Button>
        </>
      }
    >
      <p className="text-sm leading-relaxed text-ink-2">{WEBHID_WARNING}</p>
    </Dialog>
  );
}
