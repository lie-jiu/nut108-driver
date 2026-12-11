import { useCallback } from "react";

import { useApp, useConfirm } from "../../store/app";
import { useWorkspace, type WorkspaceMode } from "../../store/workspace";

/**
 * 切换底栏模式的守卫。
 *
 * 固件灯效与音乐律动仍是互斥的基础层：切走前若律动/贪吃蛇在接管键盘灯，先确认再停止，
 * 并把灯光交还固件。上色层是独立图层（`0x2F`），不再是一个模式，切模式不影响它。
 */
export function useModeSwitch(): (next: WorkspaceMode) => Promise<void> {
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const snakeRunning = useApp((state) => state.snake.running);
  const setRhythm = useApp((state) => state.setRhythm);
  const setSnake = useApp((state) => state.setSnake);
  const confirm = useConfirm((state) => state.confirm);
  const setMode = useWorkspace((state) => state.setMode);

  return useCallback(
    async (next: WorkspaceMode) => {
      const current = useWorkspace.getState().mode;
      if (next === current) {
        return;
      }
      if (snakeRunning && next !== "snake") {
        const ok = await confirm({
          title: "停止贪吃蛇并切换？",
          body: "贪吃蛇正在接管键盘灯，切到其他模式前需要先停止（会发送 0x26 把灯光交还固件）。停止后原灯效会恢复。",
          confirmLabel: "停止并切换",
        });
        if (!ok) {
          return;
        }
        await setSnake(false);
      } else if (rhythmRunning && next !== "rhythm") {
        const ok = await confirm({
          title: "停止音乐律动并切换？",
          body: "律动正在接管键盘灯，切到其他模式前需要先停止律动（会发送 0x26 把灯光交还固件）。停止后原灯效会恢复。",
          confirmLabel: "停止并切换",
        });
        if (!ok) {
          return;
        }
        await setRhythm(false);
      }
      setMode(next);
    },
    [rhythmRunning, snakeRunning, confirm, setRhythm, setSnake, setMode],
  );
}
