import { describe, expect, it } from "vitest";

import fixture from "../../../fixtures/layout/nut108-layout.json";
import { cachePatch, findKeyByIndex, toKeyboardLayout } from "./app";

const layout = () => ({
  keys: fixture.keys.map((key) => ({
    key_index: key.key_index,
    matrix_cell: key.matrix_cell,
    logical_led: key.logical_led,
    x: key.x,
    y: key.y,
    w: key.w,
    h: key.h,
  })),
  width: Math.max(...fixture.keys.map((key) => key.x + key.w)),
  height: Math.max(...fixture.keys.map((key) => key.y + key.h)),
});

describe("显示布局", () => {
  it("剔除 ISO Enter 变体键（矩阵 cell 75），补回 Esc", () => {
    const result = toKeyboardLayout(layout());
    expect(result.keys).toHaveLength(109);
    expect(result.keys.some((key) => key.matrixCell === 75)).toBe(false);
    expect(result.keys.filter((key) => key.matrixCell === 0)).toHaveLength(1);
    // 3D/2D 用 keyIndex 当 React key 和选中依据，必须唯一
    expect(new Set(result.keys.map((key) => key.keyIndex)).size).toBe(result.keys.length);
  });

  it("尺寸按实际键位计算，不把变体键算进机身宽度", () => {
    const result = toKeyboardLayout(layout());
    expect(result.width).toBe(22.5);
    expect(result.height).toBe(6.5);
  });

  it("按 keyIndex 取键不落在数组下标偏移上", () => {
    const result = toKeyboardLayout(layout());
    // 下标 >=73 因剔除 cell 75 而偏移一位；keys[keyIndex] 取到的是下一个键
    expect(result.keys[73]?.keyIndex).toBe(74);
    for (const key of result.keys) {
      expect(findKeyByIndex(result, key.keyIndex)).toBe(key);
    }
    // phantom Esc keyIndex=109，落在下标 108；keys[109] 不存在
    const phantom = findKeyByIndex(result, 109);
    expect(phantom?.matrixCell).toBe(0);
    expect(result.keys[109]).toBeUndefined();
    expect(findKeyByIndex(result, 108)?.keyIndex).toBe(108);
    expect(findKeyByIndex(result, null)).toBeNull();
    expect(findKeyByIndex(null, 5)).toBeNull();
  });
});

describe("后台镜像缓存", () => {
  const empty = {
    keymap: null,
    lighting: null,
    rgb: [null, null, null, null],
    sleep: null,
    status: null,
    capabilities: null,
    mirror_rev: 0,
  };

  it("全空时返回 null——调用方据此去读设备", () => {
    // 这是回归用例：以前只看 `if (cache)`，空缓存也会对齐 revision，
    // 于是首次开窗 `refreshDeviceData()` 被去重挡掉，界面一台设备都不读。
    expect(cachePatch(empty)).toBeNull();
    expect(cachePatch(undefined)).toBeNull();
  });

  it("有值才生成补丁，且只取可写的记录 0", () => {
    const cells = [{ h: 0, s: 0 }];
    const patch = cachePatch({
      ...empty,
      keymap: { layers: 1, rows: 1, cols: 1, keycodes: [4] },
      sleep: 7,
      rgb: [cells, cells, null, null],
    });
    expect(patch).not.toBeNull();
    expect(patch?.sleep).toBe(7);
    expect(patch?.rgb).toBe(cells);
    expect(patch?.keymap?.keycodes).toEqual([4]);
  });

  it("休眠 0 分钟是有效值，不能被当成空", () => {
    expect(cachePatch({ ...empty, sleep: 0 })).toEqual({ sleep: 0 });
  });
});
