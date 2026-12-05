/**
 * 实时灯效预览帧的模块级 store。
 *
 * 30 fps 的帧**不进 React**：3D 光晕与前灯条在 useFrame 里直接读缓冲区；
 * 只有 2D 回退（10 fps）与状态徽章用 hook 低频取快照。
 */
import { useEffect, useState, useSyncExternalStore } from "react";

import type { HsColor } from "../api/types";
import { KEY_LED_COUNT, LOGICAL_LED_COUNT, type LedFrame } from "../api/types";
import { ANCHOR_COUNT, ANCHOR_START_LOGICAL, hsToRgb, isLogicalLedLocked } from "../lib/paintLayer";

/** 超过这个时间没有新帧就当预览已停，回到记录色/草稿。 */
export const LIVE_FRAME_TTL_MS = 500;

const LIVE_COLOR_COUNT = LOGICAL_LED_COUNT * 3;
type Listener = () => void;

let current: LedFrame | null = null;
/** 未叠加上色层的原始帧；上色层变化时用它重新合成。 */
let currentRaw: LedFrame | null = null;
let receivedAt = 0;
let lastSeq = -1;
let frameTimes: number[] = [];
let measuredFps = 0;
const listeners = new Set<Listener>();

export interface LivePaintOverlay {
  mask: number[];
  colors: HsColor[];
  /** 全局亮度（固件 `hsv.v`，0–255）。 */
  value: number;
}

let paintOverlay: LivePaintOverlay | null = null;
/** 上色层版本：seq 不变但叠加内容变了时，2D 低频快照也要刷新。 */
let overlayVersion = 0;

/**
 * 律动镜像帧只包含基础层颜色；真机固件会在 `0x24`/`0x2A` 之后叠上色层。
 * 预览要看到同一结果，就在这里把锁定键覆写回去。固件回读帧（`0x2D`）已经
 * 包含上色层，不再重复叠加。
 */
function composePaint(frame: LedFrame): LedFrame {
  if (!paintOverlay || frame.source !== "stream") {
    return frame;
  }
  const colors = [...frame.colors];
  for (let led = 0; led < LOGICAL_LED_COUNT; led += 1) {
    if (!isLogicalLedLocked(paintOverlay.mask, led)) {
      continue;
    }
    const [r, g, b] = hsToRgb(paintOverlay.colors[led] ?? { h: 0, s: 0 }, paintOverlay.value);
    colors[led * 3] = r;
    colors[led * 3 + 1] = g;
    colors[led * 3 + 2] = b;
  }
  return { ...frame, colors };
}

/** 更新上色层；预览帧的下一次渲染就会按新内容合成。 */
export function setLivePaintOverlay(next: LivePaintOverlay | null): void {
  paintOverlay = next;
  overlayVersion += 1;
  if (currentRaw) {
    current = composePaint(currentRaw);
  }
  notify();
}

/** 2D 低频快照用它判断「帧没变但上色层变了」。 */
export function liveOverlayVersion(): number {
  return overlayVersion;
}

function notify(): void {
  for (const listener of listeners) {
    listener();
  }
}

/** 写入一帧；乱序/坏帧直接丢弃。 */
export function setLiveFrame(frame: LedFrame): void {
  // 后端停止/断连会发一帧 mode=effect 的全黑帧：它是「清空」信号，不是预览帧。
  if (frame.clear === true) {
    clearLiveFrame();
    return;
  }
  if (frame.seq <= lastSeq || frame.colors.length !== LIVE_COLOR_COUNT) {
    return;
  }
  lastSeq = frame.seq;
  currentRaw = frame;
  current = composePaint(frame);
  receivedAt = Date.now();
  frameTimes.push(receivedAt);
  frameTimes = frameTimes.filter((time) => receivedAt - time <= 1000);
  const span = receivedAt - (frameTimes[0] ?? receivedAt);
  measuredFps =
    frameTimes.length > 1 && span > 0
      ? Math.round(((frameTimes.length - 1) * 1000) / span)
      : 0;
  notify();
}

/** 停止/断连时清空；保留序号，避免迟到的旧帧再写进来。 */
export function clearLiveFrame(): void {
  current = null;
  currentRaw = null;
  frameTimes = [];
  measuredFps = 0;
  notify();
}

/** 3D/2D 共用的当前有效帧（过期返回 null）。 */
export function currentLiveFrame(): LedFrame | null {
  if (current === null || Date.now() - receivedAt > LIVE_FRAME_TTL_MS) {
    return null;
  }
  return current;
}

/** 订阅帧到达（不传帧内容，读取请走 currentLiveFrame）。 */
export function subscribeLiveFrame(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** 状态徽章用的低频快照。 */
export interface LivePreviewInfo {
  active: boolean;
  source: "stream" | "readback" | null;
  fps: number;
}

export function livePreviewInfo(): LivePreviewInfo {
  const frame = currentLiveFrame();
  return {
    active: frame !== null,
    source: frame?.source ?? null,
    fps: frame ? measuredFps : 0,
  };
}

// 低频快照的共享轮询器：徽章要完整 info，App 只要 active，但两者必须读同一份快照，
// 否则会出现「徽章已经显示新 source，App 还在用旧 active」这种半拍状态。
let currentInfo: LivePreviewInfo = livePreviewInfo();
const infoListeners = new Set<Listener>();
let infoTimer: number | null = null;

/** 值没变就不通知，订阅方也就不会重渲染。 */
function refreshPreviewInfo(): void {
  const next = livePreviewInfo();
  if (
    next.active === currentInfo.active &&
    next.source === currentInfo.source &&
    next.fps === currentInfo.fps
  ) {
    return;
  }
  currentInfo = next;
  for (const listener of infoListeners) {
    listener();
  }
}

function subscribePreviewInfo(listener: Listener): () => void {
  infoListeners.add(listener);
  // 挂载时先对齐一次，避免最多 400 ms 的陈旧状态。
  refreshPreviewInfo();
  if (infoTimer === null) {
    infoTimer = window.setInterval(refreshPreviewInfo, 400);
  }
  return () => {
    infoListeners.delete(listener);
    if (infoListeners.size === 0 && infoTimer !== null) {
      window.clearInterval(infoTimer);
      infoTimer = null;
    }
  };
}

/** 状态徽章：每 400 ms 刷一次，TTL 过期后自动熄灭。 */
export function useLivePreviewInfo(): LivePreviewInfo {
  return useSyncExternalStore(subscribePreviewInfo, () => currentInfo);
}

/** 只关心「有没有实时预览」时用它：fps 变化不会触发订阅方重渲染。 */
export function useLivePreviewActive(): boolean {
  return useSyncExternalStore(subscribePreviewInfo, () => currentInfo.active);
}

/**
 * Esc 的物理灯（10）不在 130 颗逻辑灯里，`0x2D` 没有它的字段。但固件补丁把
 * 物理 10 镜像到物理 11（即逻辑灯 0，`~` 键）：**Esc 灯显示的就是 0 号灯的颜色**，
 * 所以预览按 0 号灯渲染，和真机完全同源、稳定。
 *
 * 不要退回「借当前最亮键」：灯效逐帧变化时最亮键会换人，Esc 就跟着一颗一颗跳，
 * 看着像在闪（锁定态最亮的是那颗绿指示键，于是 UI 里 Esc「一直闪绿」，真机并没有）。
 */
export const ESC_MIRROR_LED_INDEX = 0;

/**
 * 每颗键在 `led-frame.colors` 里的逻辑灯序号。`logicalLed < 0` 是固件灯表里
 * 没有的键（当前只有显示层补的 Esc），走镜像源，不做逐帧猜测。
 */
export function liveLedIndex(keyIndex: number, logicalLed: number): number {
  return logicalLed < 0 ? ESC_MIRROR_LED_INDEX : keyIndex;
}

export type LiveKeyColors = Array<[number, number, number]>;

/** 2D 回退用：10 fps 取一次键区颜色，不追 30 fps 的 DOM 更新。 */
export function useLiveKeyColors(): LiveKeyColors | null {
  const [colors, setColors] = useState<LiveKeyColors | null>(null);
  useEffect(() => {
    let seenSeq = -1;
    let seenOverlay = -1;
    const refresh = () => {
      const frame = currentLiveFrame();
      if (frame === null) {
        seenSeq = -1;
        seenOverlay = -1;
        setColors((previous) => (previous === null ? previous : null));
        return;
      }
      const overlay = liveOverlayVersion();
      if (frame.seq === seenSeq && overlay === seenOverlay) {
        return;
      }
      seenSeq = frame.seq;
      seenOverlay = overlay;
      const next: LiveKeyColors = Array.from({ length: KEY_LED_COUNT }, (_, key) => [
        frame.colors[key * 3] ?? 0,
        frame.colors[key * 3 + 1] ?? 0,
        frame.colors[key * 3 + 2] ?? 0,
      ]);
      setColors(next);
    };
    refresh();
    const timer = window.setInterval(refresh, 100);
    return () => {
      window.clearInterval(timer);
    };
  }, []);
  return colors;
}

/**
 * 2D 回退的前灯条取色：与 `KeyGrid` 同频 10 fps，21 个锚点。
 * `gain` 与 3D 灯条共用预览增益，避免暗效果下灯条在 2D 里几乎全黑。
 */
export function useLiveAnchorColors(gain = 1): string[] | null {
  const [colors, setColors] = useState<string[] | null>(null);
  useEffect(() => {
    let seenSeq = -1;
    let seenOverlay = -1;
    const refresh = () => {
      const frame = currentLiveFrame();
      if (frame === null) {
        seenSeq = -1;
        seenOverlay = -1;
        setColors((previous) => (previous === null ? previous : null));
        return;
      }
      const overlay = liveOverlayVersion();
      if (frame.seq === seenSeq && overlay === seenOverlay) {
        return;
      }
      seenSeq = frame.seq;
      seenOverlay = overlay;
      setColors(
        Array.from({ length: ANCHOR_COUNT }, (_, anchor) =>
          liveRgbCss(frame, ANCHOR_START_LOGICAL + anchor, true, gain),
        ),
      );
    };
    refresh();
    const timer = window.setInterval(refresh, 100);
    return () => {
      window.clearInterval(timer);
    };
  }, [gain]);
  return colors;
}

/**
 * 把扁平 RGB 的某颗灯转成 CSS 颜色。
 *
 * `boost` 用于 3D 预览：真机在暗效果下锚点值只有 ~11/255，直接显示几乎全黑，
 * 人眼无法判断「有没有跟随」。gamma 0.45 只提亮显示，不改设备数据。
 */
export function liveRgbCss(
  frame: LedFrame,
  index: number,
  boost = false,
  gain = 1,
): string {
  const base = index * 3;
  const channel = (offset: number): number => {
    const value = frame.colors[base + offset] ?? 0;
    if (!boost) {
      return value;
    }
    return Math.min(255, Math.round(255 * Math.pow(value / 255, 0.45) * gain));
  };
  return `rgb(${channel(0)} ${channel(1)} ${channel(2)})`;
}
