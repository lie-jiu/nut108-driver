import { useCallback } from "react";

import { useApp, useConfirm } from "../../store/app";
import { useWorkspace, type WorkspaceMode } from "../../store/workspace";

/**
 * 切换一级上下文的守卫。
 *
 * 基础层（固件灯效 / 音乐律动）仍互斥；上色层是独立图层，所以在支持 `0x2F` 的
 * 固件上进入「上色」不会停律动、也不关实时预览 —— 回读帧本身已经包含锁定键。
 * 老固件（< 69.2.0）没有上色层，保留原来的互斥行为：进上色前停律动、关预览。
 */
export function useModeSwitch(): (next: WorkspaceMode) => Promise<void> {
  const rhythmRunning = useApp((state) => state.rhythm.running);
  const snakeRunning = useApp((state) => state.snake.running);
  const ledPreview = useApp((state) => state.ledPreview);
  const capabilities = useApp((state) => state.capabilities);
  const setRhythm = useApp((state) => state.setRhythm);
  const setSnake = useApp((state) => state.setSnake);
  const setLedPreview = useApp((state) => state.setLedPreview);
  const confirm = useConfirm((state) => state.confirm);
  const setMode = useWorkspace((state) => state.setMode);

  const supportsPaintLayer = capabilities?.supports_paint_layer === true;

  return useCallback(
    async (next: WorkspaceMode) => {
      const current = useWorkspace.getState().mode;
      if (next === current) {
        return;
      }
      const enteringLegacyPaint = next === "paint" && !supportsPaintLayer;
      if (snakeRunning && next !== "snake") {
        const ok = await confirm({
          title: "停止贪吃蛇并切换？",
          body: "贪吃蛇正在接管键盘灯，切到其他上下文前需要先停止（会发送 0x26 把灯光交还固件）。停止后原灯效会恢复。",
          confirmLabel: "停止并切换",
        });
        if (!ok) {
          return;
        }
        await setSnake(false);
      } else if (
        rhythmRunning &&
        next !== "rhythm" &&
        !(next === "paint" && supportsPaintLayer)
      ) {
        const ok = await confirm({
          title: "停止音乐律动并切换？",
          body: "律动正在接管键盘灯，切到其他上下文前需要先停止律动（会发送 0x26 把灯光交还固件）。停止后原灯效会恢复。",
          confirmLabel: "停止并切换",
        });
        if (!ok) {
          return;
        }
        await setRhythm(false);
      } else if (enteringLegacyPaint && ledPreview) {
        const ok = await confirm({
          title: "关闭实时预览并进入单键上色？",
          body: "当前固件不支持上色层（需要 69.2.0+）。实时预览会覆盖键帽，涂色时看不到自己上的颜色；进入单键上色前先关掉预览。",
          confirmLabel: "关闭预览并切换",
        });
        if (!ok) {
          return;
        }
        await setLedPreview(false);
      }
      setMode(next);
    },
    [
      rhythmRunning,
      snakeRunning,
      ledPreview,
      supportsPaintLayer,
      confirm,
      setRhythm,
      setSnake,
      setLedPreview,
      setMode,
    ],
  );
}
