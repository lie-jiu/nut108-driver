import fixture from "../../../fixtures/layout/nut108-layout.json";
import type { KeyLayout } from "../api/types";
import { toKeyboardLayout } from "../store/app";

/**
 * 启动兜底布局：3D 模型与设备连接状态解耦。
 *
 * `get_bootstrap` 本身总会带布局；这里再留一份构建期打进前端的 fixture，
 * 让后端读取失败或设备未插时也不会出现空白主视图。
 */
const rawLayout: KeyLayout = {
  keys: fixture.keys.map((key) => ({
    key_index: key.key_index,
    matrix_cell: key.matrix_cell,
    logical_led: key.logical_led,
    x: key.x,
    y: key.y,
    w: key.w,
    h: key.h,
  })),
  width: fixture.keys.reduce((max, key) => Math.max(max, key.x + key.w), 0),
  height: fixture.keys.reduce((max, key) => Math.max(max, key.y + key.h), 0),
};

export const FALLBACK_LAYOUT = toKeyboardLayout(rawLayout);
