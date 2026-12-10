import { useEffect, useMemo, useRef, useState } from "react";

import type { HsColor } from "../../api/types";
import { buildPaintLayer, paintValueFromBrightness } from "../../lib/paintLayer";
import { useApp } from "../../store/app";
import { setLivePaintOverlay } from "../../store/liveFrame";
import { useWorkspace } from "../../store/workspace";

/** 固件里**已经生效**的上色层；只由成功下发的结果更新。 */
interface AppliedPaint {
  mask: number[];
  colors: HsColor[];
  enabled: boolean;
}

/**
 * 上色层同步：常驻在 AppShell 上，不随上下文卸载。
 *
 * 上色层是独立图层（固件 69.2.0+ `0x2F`），在动态灯效/律动下也要保持锁定键的颜色，
 * 所以「推固件」和「叠进实时预览」都不能只在「上色」上下文里跑。
 */
export function usePaintLayerSync(): void {
  const layout = useApp((state) => state.layout);
  const rgb = useApp((state) => state.rgb);
  const lighting = useApp((state) => state.lighting);
  const capabilities = useApp((state) => state.capabilities);
  const snapshot = useApp((state) => state.snapshot);
  const applyPaintLayer = useApp((state) => state.applyPaintLayer);

  const rgbDraft = useWorkspace((state) => state.rgbDraft);
  const setRgbDraft = useWorkspace((state) => state.setRgbDraft);
  const paintLocked = useWorkspace((state) => state.paintLocked);
  const paintEnabled = useWorkspace((state) => state.paintEnabled);
  const paintSuppressed = useApp((state) => state.paintSuppressed);

  const lastPaintKey = useRef("");
  /** 预览只叠「固件确认过」的内容，不叠草稿——失败时不能让预览替真机说谎。 */
  const [applied, setApplied] = useState<AppliedPaint | null>(null);
  const supportsPaintLayer = capabilities?.supports_paint_layer === true;
  /** VIA 亮度（0–255）；未知时不猜，宁可不叠上色层。 */
  const brightness = lighting?.brightness ?? null;

  useEffect(() => {
    // 只做首次种子：上色层是主机侧真相，后续设备读回不覆盖用户草稿。
    if (rgb && !useWorkspace.getState().rgbDraft) {
      setRgbDraft(rgb);
    }
  }, [rgb, setRgbDraft]);

  // 上色层只在固件支持时下发；mask/颜色按 147 格草稿压成 130 逻辑灯。
  const paintWire = useMemo(
    () => (rgbDraft && layout ? buildPaintLayer(layout, paintLocked, rgbDraft) : null),
    [layout, paintLocked, rgbDraft],
  );

  useEffect(() => {
    // 律动镜像帧只是基础层；把上色层叠回去，UI 才和真机固件的结果一致。
    // 固件回读帧（readback）已经包含上色层，liveFrame 内部不会重复叠加。
    // 亮度是 VIA 口径（0–255），上色层吃的是 `hsv.v`（0–102），必须换算。
    if (paintSuppressed || !supportsPaintLayer || !applied || !applied.enabled || brightness === null) {
      setLivePaintOverlay(null);
      return;
    }
    setLivePaintOverlay({
      mask: applied.mask,
      colors: applied.colors,
      value: paintValueFromBrightness(brightness),
    });
    return () => {
      setLivePaintOverlay(null);
    };
  }, [paintSuppressed, supportsPaintLayer, applied, brightness]);

  useEffect(() => {
    // 贪吃蛇运行期间不推上色层：0x2F 会盖在 0x24 推流帧上，锁定的键会挡住蛇。
    // 停止后本效果会自动重跑，把本地草稿重新推回固件。
    if (paintSuppressed) {
      lastPaintKey.current = "";
      setApplied(null);
      return;
    }
    // 律动推流期间 actor 处于 servicing；上色层仍可写（actor 串行插在帧间）。
    const writable: boolean =
      snapshot.state === "ready" || snapshot.state === "servicing";
    if (!supportsPaintLayer || !paintWire || !writable) {
      if (snapshot.state === "disconnected" || snapshot.state === "connecting") {
        lastPaintKey.current = "";
        // 断连/重连后固件侧状态未知（键盘重新上电会丢 RAM 里的图层），
        // 先按「没有上色层」显示，等重新下发成功再叠。
        setApplied(null);
      }
      return;
    }
    const key = JSON.stringify({
      mask: paintWire.mask,
      colors: paintWire.colors,
      enabled: paintEnabled,
    });
    if (key === lastPaintKey.current) {
      return;
    }
    // 画笔连续点选时合并成一次下发，避免每次点击都打 10 个 HID 包。
    const timer = window.setTimeout(() => {
      void applyPaintLayer(paintWire.mask, paintWire.colors, paintEnabled).then((ok) => {
        // 成功后记住内容；失败不记，下一次编辑或重连会重试。
        if (ok) {
          lastPaintKey.current = key;
          setApplied({
            mask: paintWire.mask,
            colors: paintWire.colors,
            enabled: paintEnabled,
          });
        }
      });
    }, 250);
    return () => {
      window.clearTimeout(timer);
    };
  }, [
    paintSuppressed,
    supportsPaintLayer,
    paintWire,
    paintEnabled,
    snapshot.state,
    applyPaintLayer,
  ]);
}
