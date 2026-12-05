import { afterEach, describe, expect, it } from "vitest";

import type { LedFrame } from "../api/types";
import {
  ESC_MIRROR_LED_INDEX,
  clearLiveFrame,
  currentLiveFrame,
  liveLedIndex,
  setLiveFrame,
  setLivePaintOverlay,
} from "./liveFrame";

let nextSeq = 1;

function frame(source: "stream" | "readback", color: [number, number, number] = [1, 2, 3]): LedFrame {
  const colors = new Array<number>(130 * 3).fill(0);
  for (let led = 0; led < 130; led += 1) {
    colors[led * 3] = color[0];
    colors[led * 3 + 1] = color[1];
    colors[led * 3 + 2] = color[2];
  }
  nextSeq += 1;
  return {
    source,
    seq: nextSeq,
    colors,
    levels: null,
    mode: "compact",
    at_ms: Date.now(),
    clear: false,
  };
}

function onlyLed0Locked(): void {
  const mask = new Array<number>(17).fill(0);
  mask[0] = 1;
  const colors = Array.from({ length: 130 }, () => ({ h: 0, s: 0 }));
  colors[0] = { h: 0, s: 255 };
  setLivePaintOverlay({ mask, colors, value: 255 });
}

// store 是模块级单例：清帧并复位上色层，别让用例之间互相污染。
afterEach(() => {
  clearLiveFrame();
  setLivePaintOverlay(null);
});

describe("实时预览的灯号取值", () => {
  it("普通键用自己的逻辑灯序号", () => {
    expect(liveLedIndex(0, 0)).toBe(0);
    expect(liveLedIndex(37, 37)).toBe(37);
  });

  it("读不到灯的键（Esc，logicalLed = -1）走 0 号灯", () => {
    // 固件把物理 10 镜像到物理 11（逻辑灯 0），所以 Esc 显示的就是 0 号灯的颜色。
    expect(ESC_MIRROR_LED_INDEX).toBe(0);
    expect(liveLedIndex(109, -1)).toBe(0);
    // 不能返回 keyIndex：109 落在 130 颗逻辑灯里是第 0 颗侧灯锚点，不是 Esc。
    expect(liveLedIndex(109, -1)).not.toBe(109);
  });
});

describe("律动预览叠加上色层", () => {
  it("stream 帧会把锁定键覆写成上色颜色", () => {
    clearLiveFrame();
    onlyLed0Locked();
    setLiveFrame(frame("stream"));

    const live = currentLiveFrame();
    expect(live).not.toBeNull();
    expect(live?.colors.slice(0, 3)).toEqual([255, 0, 0]);
    // 未锁定的 1 号灯保持基础层颜色。
    expect(live?.colors.slice(3, 6)).toEqual([1, 2, 3]);
  });

  it("readback 帧已经包含固件上色层，不重复叠加", () => {
    clearLiveFrame();
    onlyLed0Locked();
    setLiveFrame(frame("readback", [9, 8, 7]));

    const live = currentLiveFrame();
    expect(live?.colors.slice(0, 3)).toEqual([9, 8, 7]);
  });

  it("上色层变化但 seq 不变时，当前帧立即重算", () => {
    // 不手动清上色层：靠 afterEach 复位，顺便验证用例之间没有残留。
    setLiveFrame(frame("stream"));

    onlyLed0Locked();
    const live = currentLiveFrame();
    expect(live?.colors.slice(0, 3)).toEqual([255, 0, 0]);

    setLivePaintOverlay(null);
    expect(currentLiveFrame()?.colors.slice(0, 3)).toEqual([1, 2, 3]);
  });

  it("锁定灯没有对应颜色时涂黑，不回落到基础层", () => {
    const mask = new Array<number>(17).fill(0);
    mask[0] = 1;
    setLivePaintOverlay({ mask, colors: [], value: 255 });
    setLiveFrame(frame("stream"));

    expect(currentLiveFrame()?.colors.slice(0, 3)).toEqual([0, 0, 0]);
  });

  it("亮度为 0 时锁定键不出光", () => {
    const mask = new Array<number>(17).fill(0);
    mask[0] = 1;
    setLivePaintOverlay({ mask, colors: [{ h: 0, s: 255 }], value: 0 });
    setLiveFrame(frame("stream"));

    expect(currentLiveFrame()?.colors.slice(0, 3)).toEqual([0, 0, 0]);
  });
});
