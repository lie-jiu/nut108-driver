/**
 * 浏览器预览用的假设备。
 *
 * 只在 `pnpm dev` 且没有 Tauri 宿主时启用：让 UI 能完整点通（改键、灯效、宏、
 * 方案），不冒充真机验收。所有数值都标了来源或明确写成示例。
 */
/* oxlint-disable no-underscore-dangle -- 调试句柄沿用 `__TAURI_INTERNALS__` 的双下划线惯例 */
import fixture from "../../../fixtures/layout/nut108-layout.json";

import type {
  AppSettings,
  ApplyOutcome,
  ApplyReport,
  Bootstrap,
  DeviceCapabilities,
  DeviceInfo,
  HsColor,
  KeyLayout,
  Keymap,
  KeycodeEntry,
  LedFrame,
  LightingState,
  MacroAction,
  MacroView,
  ProfileListing,
  ProfileSummary,
  RhythmDeviceInfo,
  RhythmStatus,
  SnakeStatus,
  Snapshot,
} from "./types";
import { RHYTHM_BAND_COUNT, RHYTHM_DEFAULTS, SNAKE_DEFAULTS } from "./types";
import { VIA_CUSTOM_KEYCODES } from "../lib/keycodes";

type Listener = (payload: unknown) => void;

const listeners = new Map<string, Set<Listener>>();

function emit(event: string, payload: unknown): void {
  for (const listener of listeners.get(event) ?? []) {
    listener(payload);
  }
}

export function mockListen(event: string, handler: (payload: unknown) => void): () => void {
  const set = listeners.get(event) ?? new Set<Listener>();
  set.add(handler);
  listeners.set(event, set);
  return () => {
    set.delete(handler);
  };
}

const MATRIX_CELLS = 147;
const LAYERS = 5;

function idleSnake(): SnakeStatus {
  return {
    running: false,
    mode: "full",
    target_fps: SNAKE_DEFAULTS.fps,
    fps: 0,
    length: 0,
    steps_total: 0,
    frames_total: 0,
    packets_total: 0,
    error: null,
  };
}

function idleRhythm(): RhythmStatus {
  return {
    running: false,
    paused: false,
    mode: "compact",
    target_fps: RHYTHM_DEFAULTS.fps,
    fps: 0,
    packets_per_second: 0,
    device: null,
    levels: new Array<number>(RHYTHM_BAND_COUNT).fill(0),
    frames_total: 0,
    packets_total: 0,
    error: null,
  };
}

/** 每个命令的调用次数；冒烟脚本用 `window.__nut108Mock.calls` 断言「零写命令」。 */
const calls: Record<string, number> = {};
if (typeof window !== "undefined") {
  (window as unknown as { __nut108Mock?: unknown }).__nut108Mock = { calls };
}

interface MockProfile {
  id: string;
  name: string;
  updated_at: string;
  source: "capture" | "import" | "official-import" | "duplicate";
  partial: boolean;
  keymap: number[][];
  lighting: LightingState;
  rgb: HsColor[];
  macros: MacroAction[][];
  sleep: number;
}

const state = {
  connected: false,
  revision: 1,
  keymap: Array.from({ length: LAYERS }, () => new Array<number>(MATRIX_CELLS).fill(0)),
  lighting: {
    effect: 45,
    brightness: 127,
    speed: 175,
    color: { h: 4, s: 0 },
  } as LightingState,
  rgb: Array.from({ length: MATRIX_CELLS }, (_, cell) => ({
    h: Math.round((cell * 255) / MATRIX_CELLS),
    s: 200,
  })) as HsColor[],
  /** 上色层：17 字节 mask + 130 颗逻辑灯颜色；mock 只存不算。 */
  paintMask: new Array<number>(17).fill(0) as number[],
  paintColors: Array.from({ length: 130 }, () => ({ h: 0, s: 0 })) as HsColor[],
  macros: [
    [
      { kind: "tap", keycode: 0x0b },
      { kind: "delay", ms: 120 },
      { kind: "tap", keycode: 0x28 },
    ],
    [{ kind: "down", keycode: 0xe1 }, { kind: "tap", keycode: 0x1e }, { kind: "up", keycode: 0xe1 }],
  ] as MacroAction[][],
  sleep: 7,
  rhythm: idleRhythm(),
  snake: idleSnake(),
  settings: {
    rhythm: { ...RHYTHM_DEFAULTS },
    autostart: false,
    startup_mode: "normal",
  } as AppSettings,
  devices: [
    { name: "扬声器 (测试输出)", id: "mock-default", is_default: true },
    { name: "耳机 (USB)", id: "mock-headset", is_default: false },
  ] as RhythmDeviceInfo[],
  /** 方向键装饰灯：外部芯片没有读回通道，这里只记「按了几次」便于肉眼核对。 */
  arrowLight: { mode: 0, brightness: 0 },
  profiles: [] as MockProfile[],
};

let rhythmTimer: ReturnType<typeof setInterval> | null = null;
let ledPreviewTimer: ReturnType<typeof setInterval> | null = null;
let snakeTimer: ReturnType<typeof setInterval> | null = null;
let snakeHead = 0;
let snakeLength = 3;
/** 用户点击放置的苹果；`null` 表示还没放。 */
let snakeFood: number | null = null;
let snakeHue: number = SNAKE_DEFAULTS.hue;
let snakeSaturation: number = SNAKE_DEFAULTS.saturation;
let ledSeq = 0;

/** 浏览器预览用的最小 HSV→RGB；只为了 mock 帧有颜色，不追求与固件一致。 */
function mockBandColor(band: number, level: number, tick: number): [number, number, number] {
  const hue = ((band * 37 + tick * 9) % 360) / 60;
  const saturation = 0.85;
  const value = 0.35 + (level / 255) * 0.65;
  const sector = Math.floor(hue) % 6;
  const fraction = hue - Math.floor(hue);
  const p = value * (1 - saturation);
  const q = value * (1 - saturation * fraction);
  const t = value * (1 - saturation * (1 - fraction));
  const table: Array<[number, number, number]> = [
    [value, t, p],
    [q, value, p],
    [p, value, t],
    [p, q, value],
    [t, p, value],
    [value, p, q],
  ];
  const rgb = table[sector] ?? [value, p, p];
  return [rgb[0], rgb[1], rgb[2]].map((channel) =>
    Math.round(channel * 255),
  ) as [number, number, number];
}

/** 按 fixture 的固件表展开 130 颗逻辑灯，形状与真实 `led-frame` 一致。 */
function mockLedFrame(levels: number[], tick: number): LedFrame {
  const colors = new Array<number>(130 * 3).fill(0);
  const anchors = (fixture as unknown as { anchors: unknown[] }).anchors;
  for (let band = 0; band < anchors.length; band += 1) {
    const [red, green, blue] = mockBandColor(band, levels[band] ?? 0, tick);
    const base = (109 + band) * 3;
    colors[base] = red;
    colors[base + 1] = green;
    colors[base + 2] = blue;
  }
  const table = fixture as unknown as {
    key_anchor: Array<{ anchor_index: number }>;
    key_rank: number[];
    anchor_key_count: number[];
  };
  table.key_anchor.forEach((link, key) => {
    const anchor = link.anchor_index;
    const lit = Math.round(((levels[anchor] ?? 0) * (table.anchor_key_count[anchor] ?? 0)) / 255);
    if ((table.key_rank[key] ?? 255) >= lit) {
      return;
    }
    const from = (109 + anchor) * 3;
    colors[key * 3] = colors[from] ?? 0;
    colors[key * 3 + 1] = colors[from + 1] ?? 0;
    colors[key * 3 + 2] = colors[from + 2] ?? 0;
  });
  ledSeq += 1;
  return {
    source: "stream",
    seq: ledSeq,
    colors,
    levels: [...levels],
    mode: "compact",
    at_ms: Date.now(),
  };
}

function fakeLevels(tick: number): number[] {
  return Array.from({ length: RHYTHM_BAND_COUNT }, (_, band) =>
    Math.max(0, Math.round(70 + 62 * Math.sin((tick + band * 2) / 3.5))),
  );
}

function startRhythmTimer(): void {
  stopRhythmTimer();
  let tick = 0;
  rhythmTimer = setInterval(() => {
    if (!state.rhythm.running || state.rhythm.paused) {
      return;
    }
    state.rhythm.levels = fakeLevels(tick++);
    state.rhythm.fps = state.rhythm.target_fps;
    state.rhythm.packets_per_second = state.rhythm.target_fps * 5;
    state.rhythm.frames_total += 1;
    state.rhythm.packets_total += 5;
    emit("rhythm-status-changed", { ...state.rhythm });
    emit("led-frame", mockLedFrame(state.rhythm.levels, tick));
  }, 120);
}

function stopRhythmTimer(): void {
  if (rhythmTimer !== null) {
    clearInterval(rhythmTimer);
    rhythmTimer = null;
  }
}

function startLedPreviewTimer(): void {
  stopLedPreviewTimer();
  let tick = 0;
  ledPreviewTimer = setInterval(() => {
    if (!state.connected || state.rhythm.running) {
      return;
    }
    const levels = fakeLevels(tick++);
    emit("led-frame", {
      ...mockLedFrame(levels, tick),
      source: "readback",
      mode: "effect",
      levels: null,
    });
  }, 120);
}

function stopLedPreviewTimer(): void {
  if (ledPreviewTimer !== null) {
    clearInterval(ledPreviewTimer);
    ledPreviewTimer = null;
  }
}

/** 贪吃蛇用的简化 HSV→RGB；hue/saturation 是 0–255。 */
function mockSnakeColor(hue: number, saturation: number, value: number): [number, number, number] {
  const h = (hue / 255) * 6;
  const sector = Math.floor(h) % 6;
  const f = h - Math.floor(h);
  const s = saturation / 255;
  const p = value * (1 - s);
  const q = value * (1 - s * f);
  const t = value * (1 - s * (1 - f));
  const table: Array<[number, number, number]> = [
    [value, t, p],
    [q, value, p],
    [p, value, t],
    [p, q, value],
    [t, p, value],
    [value, p, q],
  ];
  const [red, green, blue] = table[sector] ?? [value, p, p];
  return [red, green, blue].map((channel) => Math.round(channel * 255)) as [
    number,
    number,
    number,
  ];
}

/** 浏览器预览用的贪吃蛇帧：身体沿逻辑灯 0–108 前进，苹果由用户点击放置。 */
function mockSnakeFrame(
  head: number,
  length: number,
  food: number | null,
  hue: number,
  saturation: number,
): LedFrame {
  const colors = new Array<number>(130 * 3).fill(0);
  for (let index = 0; index < length; index += 1) {
    const node = (head - index + 1090) % 109;
    const [red, green, blue] = mockSnakeColor(
      (hue + (index === 0 ? 20 : 0)) & 255,
      saturation,
      index === 0 ? 1 : 0.72,
    );
    colors[node * 3] = red;
    colors[node * 3 + 1] = green;
    colors[node * 3 + 2] = blue;
  }
  if (food !== null) {
    colors[food * 3] = 255;
    colors[food * 3 + 1] = 0;
    colors[food * 3 + 2] = 0;
  }

  const filled = Math.ceil((length * 21) / 109);
  const [barRed, barGreen, barBlue] = mockSnakeColor(hue, saturation, 0.8);
  for (let anchor = 0; anchor < filled && anchor < 21; anchor += 1) {
    const base = (109 + anchor) * 3;
    colors[base] = barRed;
    colors[base + 1] = barGreen;
    colors[base + 2] = barBlue;
  }

  ledSeq += 1;
  return {
    source: "stream",
    seq: ledSeq,
    colors,
    levels: null,
    mode: "full",
    at_ms: Date.now(),
  };
}

function startSnakeTimer(): void {
  stopSnakeTimer();
  snakeTimer = setInterval(() => {
    if (!state.snake.running) {
      return;
    }
    snakeHead = (snakeHead + 1) % 109;
    if (snakeFood !== null && snakeHead === snakeFood) {
      // 吃到苹果才变长；之后等用户点下一颗键。
      snakeFood = null;
      snakeLength = Math.min(40, snakeLength + 1);
    }
    state.snake.length = snakeLength;
    state.snake.fps = state.snake.target_fps;
    state.snake.frames_total += 1;
    state.snake.packets_total += 15;
    emit("snake-status-changed", { ...state.snake });
    emit(
      "led-frame",
      mockSnakeFrame(snakeHead, snakeLength, snakeFood, snakeHue, snakeSaturation),
    );
  }, Math.max(100, Math.round(1000 / state.snake.target_fps)));
}

function stopSnakeTimer(): void {
  if (snakeTimer !== null) {
    clearInterval(snakeTimer);
    snakeTimer = null;
  }
}

const device: DeviceInfo = {
  path: "mock://nut108",
  product_name: "NUT108 (浏览器预览)",
  vendor_id: 0x342d,
  product_id: 0xe554,
  serial: "MOCK",
  via_protocol: 12,
  // 跟当前固件对齐（69.1.0 起才有 0x2D/0x2E），否则预览里读色与状态徽章会被能力位隐藏
  firmware_version: "69.1.0",
  firmware_kind: "signal-rgb",
};

/** 假能力集合：数值与 69.0.3 真机握手结果一致。 */
const capabilities: DeviceCapabilities = {
  firmware_kind: "signal-rgb",
  via_protocol: 12,
  layers: LAYERS,
  macro_capacity: 1380,
  rgb_channels_read: 4,
  rgb_channels_write: 1,
  vendor_0x21: false,
  firmware_version: [69, 1, 0],
  supports_compact: true,
  supports_frame_commit: true,
  supports_levels: true,
  supports_arrow_light: true,
  supports_led_readback: true,
  supports_device_status: true,
  supports_paint_layer: true,
};

function snapshot(): Snapshot {
  return {
    device: state.connected ? device : null,
    state: state.connected ? "ready" : "disconnected",
    revision: state.revision,
  };
}

function fail(code: string, message: string): never {
  throw { code, message };
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}

function toKeyLayout(): KeyLayout {
  return {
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
}

const KEYCODES: KeycodeEntry[] = [
  { raw: 0x0000, name: "KC_NO", category: "special" },
  { raw: 0x0001, name: "KC_TRNS", category: "special" },
  ...[
    [0x04, "KC_A"],
    [0x05, "KC_B"],
    [0x06, "KC_C"],
    [0x07, "KC_D"],
    [0x08, "KC_E"],
    [0x09, "KC_F"],
    [0x0a, "KC_G"],
    [0x0b, "KC_H"],
    [0x0c, "KC_I"],
    [0x0d, "KC_J"],
    [0x0e, "KC_K"],
    [0x0f, "KC_L"],
    [0x10, "KC_M"],
    [0x11, "KC_N"],
    [0x12, "KC_O"],
    [0x13, "KC_P"],
    [0x14, "KC_Q"],
    [0x15, "KC_R"],
    [0x16, "KC_S"],
    [0x17, "KC_T"],
    [0x18, "KC_U"],
    [0x19, "KC_V"],
    [0x1a, "KC_W"],
    [0x1b, "KC_X"],
    [0x1c, "KC_Y"],
    [0x1d, "KC_Z"],
    [0x1e, "KC_1"],
    [0x1f, "KC_2"],
    [0x20, "KC_3"],
    [0x21, "KC_4"],
    [0x22, "KC_5"],
    [0x23, "KC_6"],
    [0x24, "KC_7"],
    [0x25, "KC_8"],
    [0x26, "KC_9"],
    [0x27, "KC_0"],
    [0x28, "KC_ENTER"],
    [0x29, "KC_ESC"],
    [0x2a, "KC_BSPC"],
    [0x2b, "KC_TAB"],
    [0x2c, "KC_SPACE"],
    [0x39, "KC_CAPS"],
    [0x4f, "KC_RIGHT"],
    [0x50, "KC_LEFT"],
    [0x51, "KC_DOWN"],
    [0x52, "KC_UP"],
    [0xe0, "KC_LCTL"],
    [0xe1, "KC_LSFT"],
    [0xe2, "KC_LALT"],
    [0xe3, "KC_LGUI"],
    [0xe4, "KC_RCTL"],
    [0xe5, "KC_RSFT"],
  ].map(([raw, name]) => ({
    raw: raw as number,
    name: name as string,
    category: "basic" as const,
  })),
  ...[0, 1, 2, 3, 4].flatMap((layer) =>
    [`MO(${layer})`, `TG(${layer})`, `TO(${layer})`, `DF(${layer})`].map((name, index) => ({
      raw: 0x5200 + (layer << 5) + index,
      name,
      category: "layer" as const,
    })),
  ),
  ...Array.from({ length: 16 }, (_, index) => ({
    raw: 0x7700 + index,
    name: `MACRO(${index})`,
    category: "macro" as const,
  })),
  ...VIA_CUSTOM_KEYCODES.map((name, index) => ({
    raw: 0x7e00 + index,
    name,
    category: "custom" as const,
  })),
];

let nextId = 1;

function summary(profile: MockProfile): ProfileSummary {
  return {
    id: profile.id,
    name: profile.name,
    updated_at: profile.updated_at,
    source: profile.source,
    partial: profile.partial,
    device: {
      vendor_id: device.vendor_id,
      product_id: device.product_id,
      rows: 7,
      cols: 21,
      layers: LAYERS,
      firmware_kind: device.firmware_kind,
    },
  };
}

function cloneKeymap(): number[][] {
  return state.keymap.map((layer) => [...layer]);
}

function applyReport(stages: ApplyReport["stages"]): ApplyReport {
  const failed = stages.find((stage) => !stage.ok);
  return {
    stages,
    complete: !failed,
    ...(failed ? { failed_stage: failed.stage } : {}),
    may_have_partially_written: Boolean(failed),
  };
}

function findProfile(id: string): MockProfile {
  const profile = state.profiles.find((item) => item.id === id);
  if (!profile) {
    fail("profile", `方案 ${id} 不存在`);
  }
  return profile;
}

export async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  calls[command] = (calls[command] ?? 0) + 1;
  switch (command) {
    case "get_bootstrap": {
      const payload: Bootstrap = {
        snapshot: snapshot(),
        version: "0.0.0-mock",
        layout: toKeyLayout(),
        profiles: state.profiles.map(summary),
        broken_profiles: [],
        portable: false,
        // 预览按 Windows 呈现：ui-smoke 的断言都建立在 Windows 文案上，
        // Linux 分支只在真机上生效（`platform === "linux"`）。
        platform: "windows",
        last_error: null,
        keycodes: KEYCODES,
        data_dir: "（浏览器预览，无数据目录）",
        settings: state.settings,
      };
      return payload as T;
    }
    case "get_snapshot":
      return snapshot() as T;
    case "connect_device": {
      await delay(350);
      state.connected = true;
      state.revision += 1;
      const next = snapshot();
      emit("device-state-changed", next);
      return next as T;
    }
    case "disconnect_device": {
      state.connected = false;
      stopRhythmTimer();
      stopLedPreviewTimer();
      stopSnakeTimer();
      state.rhythm = idleRhythm();
      state.snake = idleSnake();
      snakeFood = null;
      state.revision += 1;
      const next = snapshot();
      emit("device-state-changed", next);
      return next as T;
    }
    case "rhythm_status":
      return { ...state.rhythm } as T;
    case "rhythm_devices":
      return state.devices.map((item) => ({ ...item })) as T;
    case "get_app_settings":
      return { ...state.settings, rhythm: { ...state.settings.rhythm } } as T;
    case "update_app_settings": {
      const next = args?.["settings"] as AppSettings | undefined;
      if (!next) {
        fail("protocol", "缺少 settings");
      }
      state.settings = {
        autostart: next.autostart,
        startup_mode: next.startup_mode,
        rhythm: { ...next.rhythm },
      };
      return { ...state.settings, rhythm: { ...state.settings.rhythm } } as T;
    }
    case "reset_app_settings": {
      state.settings = {
        rhythm: { ...RHYTHM_DEFAULTS },
        autostart: false,
        startup_mode: "normal",
      };
      return { ...state.settings, rhythm: { ...state.settings.rhythm } } as T;
    }
    case "start_rhythm": {
      stopLedPreviewTimer();
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      if (state.snake.running) {
        fail("device-busy", "贪吃蛇运行中不能启动律动");
      }
      if (state.rhythm.running && state.rhythm.paused) {
        state.rhythm.paused = false;
        state.rhythm.fps = 0;
        state.rhythm.packets_per_second = 0;
        emit("rhythm-status-changed", { ...state.rhythm });
        return { ...state.rhythm } as T;
      }
      if (state.rhythm.running) {
        return { ...state.rhythm } as T;
      }
      const settings = state.settings.rhythm;
      state.rhythm = {
        ...idleRhythm(),
        running: true,
        mode: "compact",
        target_fps: settings.fps,
        device: settings.device ?? state.devices[0]?.name ?? "系统默认输出",
        levels: fakeLevels(0),
      };
      startRhythmTimer();
      emit("rhythm-status-changed", { ...state.rhythm });
      return { ...state.rhythm } as T;
    }
    case "pause_rhythm": {
      state.rhythm.paused = true;
      state.rhythm.fps = 0;
      state.rhythm.packets_per_second = 0;
      state.rhythm.levels = new Array<number>(RHYTHM_BAND_COUNT).fill(0);
      emit("rhythm-status-changed", { ...state.rhythm });
      return { ...state.rhythm } as T;
    }
    case "resume_rhythm": {
      state.rhythm.paused = false;
      state.rhythm.fps = 0;
      state.rhythm.packets_per_second = 0;
      emit("rhythm-status-changed", { ...state.rhythm });
      return { ...state.rhythm } as T;
    }
    case "start_led_preview": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      if (state.rhythm.running) {
        fail("device-busy", "律动运行中不能回读灯色");
      }
      if (state.snake.running) {
        fail("device-busy", "贪吃蛇运行中不能回读灯色");
      }
      startLedPreviewTimer();
      return null as T;
    }
    case "snake_status":
      return { ...state.snake } as T;
    case "start_snake": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      if (state.rhythm.running) {
        fail("device-busy", "律动运行中不能启动贪吃蛇");
      }
      if (state.snake.running) {
        return { ...state.snake } as T;
      }
      stopLedPreviewTimer();
      // 上色层会盖住蛇身；真实固件也会在 start_snake 里清空。
      state.paintMask = new Array<number>(17).fill(0) as number[];
      state.paintColors = Array.from({ length: 130 }, () => ({ h: 0, s: 0 })) as HsColor[];
      const fps = Number(args?.["fps"] ?? SNAKE_DEFAULTS.fps);
      snakeHue = Number(args?.["hue"] ?? SNAKE_DEFAULTS.hue);
      snakeSaturation = Number(args?.["saturation"] ?? SNAKE_DEFAULTS.saturation);
      snakeHead = 0;
      snakeLength = 3;
      snakeFood = null;
      state.snake = {
        ...idleSnake(),
        running: true,
        target_fps: fps,
        fps,
        length: snakeLength,
      };
      startSnakeTimer();
      emit("snake-status-changed", { ...state.snake });
      emit(
        "led-frame",
        mockSnakeFrame(snakeHead, snakeLength, snakeFood, snakeHue, snakeSaturation),
      );
      return { ...state.snake } as T;
    }
    case "stop_snake": {
      stopSnakeTimer();
      snakeFood = null;
      state.snake = idleSnake();
      emit("snake-status-changed", { ...state.snake });
      ledSeq += 1;
      emit("led-frame", {
        source: "stream",
        seq: ledSeq,
        colors: [],
        levels: null,
        mode: "effect",
        at_ms: Date.now(),
        clear: true,
      });
      return { ...state.snake } as T;
    }
    case "set_snake_food": {
      if (!state.snake.running) {
        fail("effect", "贪吃蛇未运行");
      }
      const led = Number(args?.["led"]);
      if (!Number.isInteger(led) || led < 0 || led > 108) {
        fail("effect", "苹果只能放在 0–108 号键上");
      }
      if ((snakeHead - led + 1090) % 109 < snakeLength) {
        fail("effect", "这个键已被蛇身占用");
      }
      snakeFood = led;
      return null as T;
    }
    case "stop_led_preview": {
      stopLedPreviewTimer();
      return null as T;
    }
    case "led_preview_status": {
      return (ledPreviewTimer !== null) as T;
    }
    case "stop_rhythm": {
      stopRhythmTimer();
      stopLedPreviewTimer();
      state.rhythm = idleRhythm();
      state.rhythm.target_fps = state.settings.rhythm.fps;
      emit("rhythm-status-changed", { ...state.rhythm });
      emit("led-frame", { ...mockLedFrame(new Array<number>(RHYTHM_BAND_COUNT).fill(0), 0), mode: "effect" });
      return { ...state.rhythm } as T;
    }
    case "read_keymap": {
      const payload: Keymap = {
        layers: LAYERS,
        rows: 7,
        cols: 21,
        keycodes: state.keymap.flat(),
      };
      return payload as T;
    }
    case "apply_layer": {
      const layer = Number(args?.["layer"] ?? 0);
      const keys = (args?.["keys"] as number[] | undefined) ?? [];
      if (keys.length !== MATRIX_CELLS) {
        fail("protocol", `一层需要 ${MATRIX_CELLS} 个键码，收到 ${keys.length}`);
      }
      state.keymap[layer] = [...keys];
      emit("keymap-updated", { layer, mismatches: 0 });
      return [] as T;
    }
    case "read_lighting":
      return state.lighting as T;
    case "device_capabilities":
      return (state.connected ? capabilities : null) as T;
    case "device_status": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      return {
        battery: 100,
        connection: "usb",
        bluetooth_channel: null,
        transport: "usb",
        module: "disconnected",
        charging: true,
        full: false,
        srgb_active: state.rhythm.running || state.snake.running,
        compact: state.rhythm.running,
        levels_valid: state.rhythm.running,
      } as T;
    }
    case "read_led_colors": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      if (state.rhythm.running) {
        fail("device-busy", "律动推流中不能读当前灯色，请先停止律动");
      }
      // 固定渐变，够冒烟断言用；真机读的是 ws2812 缓冲的实际颜色
      return Array.from({ length: 130 }, (_, index) => [
        (index * 2) % 256,
        (index * 5) % 256,
        (index * 7) % 256,
      ]) as T;
    }
    case "pulse_arrow_light": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      const action = args?.["action"];
      if (action !== "mode" && action !== "brightness") {
        fail("protocol", `未知的方向键装饰灯动作 ${String(action)}`);
      }
      state.arrowLight[action] += 1;
      return null as T;
    }
    case "apply_lighting": {
      const lighting = args?.["lighting"] as LightingState | undefined;
      if (!lighting) {
        fail("protocol", "缺少 lighting");
      }
      state.lighting = lighting;
      emit("lighting-updated", lighting);
      return lighting as T;
    }
    case "read_rgb": {
      const record = Number(args?.["record"] ?? 0);
      if (record !== 0) {
        return new Array<HsColor>(MATRIX_CELLS).fill({ h: 0, s: 0 }) as T;
      }
      return [...state.rgb] as T;
    }
    case "apply_rgb": {
      const cells = (args?.["cells"] as HsColor[] | undefined) ?? [];
      if (cells.length !== MATRIX_CELLS) {
        fail("protocol", "RGB 需要 147 格");
      }
      state.rgb = [...cells];
      emit("rgb-updated", { mismatched: 0 });
      return { mismatched: 0 } as T;
    }
    case "apply_paint_layer": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      const mask = (args?.["mask"] as number[] | undefined) ?? [];
      const colors = (args?.["colors"] as HsColor[] | undefined) ?? [];
      if (mask.length !== 17) {
        fail("protocol", "上色层 mask 需要 17 字节");
      }
      if (colors.length !== 130) {
        fail("protocol", "上色层颜色需要 130 颗");
      }
      state.paintMask = [...mask];
      state.paintColors = [...colors];
      emit("paint-layer-updated", { enabled: Boolean(args?.["enabled"]) });
      return null as T;
    }
    case "clear_paint_layer": {
      if (!state.connected) {
        fail("disconnected", "未连接设备");
      }
      state.paintMask = new Array<number>(17).fill(0) as number[];
      state.paintColors = Array.from({ length: 130 }, () => ({ h: 0, s: 0 })) as HsColor[];
      return null as T;
    }
    case "read_macros": {
      const payload: MacroView = {
        count: 16,
        capacity: 1380,
        used: state.macros.flat().length * 3,
        macros: state.macros,
        warning: null,
      };
      return payload as T;
    }
    case "write_macros": {
      state.macros = (args?.["macros"] as MacroAction[][] | undefined) ?? [];
      return { verified: true, bytes: state.macros.flat().length * 3 } as T;
    }
    case "read_sleep":
      return state.sleep as T;
    case "write_sleep": {
      state.sleep = Number(args?.["minutes"] ?? 0);
      return state.sleep as T;
    }
    case "profile_list": {
      const payload: ProfileListing = { profiles: state.profiles.map(summary), broken: [] };
      return payload as T;
    }
    case "profile_show":
      return findProfile(String(args?.["id"])) as T;
    case "profile_save": {
      const name = String(args?.["name"] ?? "未命名");
      const profile: MockProfile = {
        id: `mock-${nextId++}`,
        name,
        updated_at: new Date().toISOString(),
        source: "capture",
        partial: false,
        keymap: cloneKeymap(),
        lighting: state.lighting,
        rgb: [...state.rgb],
        macros: state.macros.map((macro) => [...macro]),
        sleep: state.sleep,
      };
      state.profiles = [profile, ...state.profiles];
      return profile as T;
    }
    case "profile_rename": {
      const profile = findProfile(String(args?.["id"]));
      profile.name = String(args?.["name"] ?? profile.name);
      profile.updated_at = new Date().toISOString();
      return profile as T;
    }
    case "profile_duplicate": {
      const source = findProfile(String(args?.["id"]));
      const copy: MockProfile = {
        ...source,
        id: `mock-${nextId++}`,
        name: String(args?.["name"] ?? `${source.name} 副本`),
        source: "duplicate",
        updated_at: new Date().toISOString(),
        keymap: source.keymap.map((layer) => [...layer]),
      };
      state.profiles = [copy, ...state.profiles];
      return copy as T;
    }
    case "profile_delete": {
      const id = String(args?.["id"]);
      state.profiles = state.profiles.filter((profile) => profile.id !== id);
      return undefined as T;
    }
    case "profile_export":
      return `（浏览器预览无法导出）${String(args?.["path"] ?? "")}` as T;
    case "profile_import":
      return fail("io", "浏览器预览无法读取本地文件") as never;
    case "profile_apply": {
      const profile = findProfile(String(args?.["id"]));
      state.keymap = profile.keymap.map((layer) => [...layer]);
      state.lighting = profile.lighting;
      state.rgb = [...profile.rgb];
      state.macros = profile.macros.map((macro) => [...macro]);
      state.sleep = profile.sleep;
      const outcome: ApplyOutcome = {
        report: applyReport([
          { stage: "keymap", ok: true, skipped: false, detail: "5 层读回一致" },
          { stage: "macros", ok: true, skipped: false, detail: "读回一致" },
          { stage: "lighting", ok: true, skipped: false, detail: "读回一致" },
          { stage: "rgb", ok: true, skipped: false, detail: "147 格读回一致" },
          { stage: "sleep", ok: true, skipped: false, detail: "7 分钟" },
        ]),
        backup_path: "（浏览器预览不落盘）",
      };
      return outcome as T;
    }
    case "profile_restore":
      return fail("io", "浏览器预览无法读取本地文件") as never;
    case "app_data_dir":
      return "（浏览器预览，无数据目录）" as T;
    case "device_state":
      return (state.connected ? "ready" : "disconnected") as T;
    case "keycode_catalog":
      return KEYCODES as T;
    case "get_layout":
      return toKeyLayout() as T;
    /* ---- DFU：浏览器预览只走通流程，不碰任何真实设备 ---- */
    case "dfu_status":
      return {
        app_present: state.connected,
        devices: [{ bus: "mock", address: 1, serial: "MOCK-DFU" }],
      } as T;
    case "firmware_catalog":
      return {
        override_dir: null,
        problem: null,
        entries: [
          {
            id: "update",
            label: "SignalRGB 自定义固件",
            kind: "signalrgb",
            version: "69.2.1",
            size: 69_692,
            sha256: "9".repeat(64),
            summary: "音乐律动、装饰灯、逐键上色所需的扩展通道（0x21–0x2F）。",
            source: "bundled",
            path: null,
            available: true,
            problem: null,
          },
          {
            id: "stock",
            label: "原厂固件",
            kind: "stock",
            version: "stock",
            size: 70_796,
            sha256: "6".repeat(64),
            summary: "厂商闭源固件，刷回后恢复出厂行为：律动与上色层不可用。",
            source: "bundled",
            path: null,
            available: true,
            problem: null,
          },
        ],
      } as T;
    case "dfu_info":
      return {
        bootloader: "1.4",
        chip_id: 0x0000_0000,
        flash_size: 256 * 1024,
        sram_size: 96 * 1024,
        app_limit: 0x0804_0000,
      } as T;
    case "dfu_backup": {
      const total = 256 * 1024;
      for (let done = 0; done <= total; done += total / 4) {
        emit("dfu://progress", { phase: "backup", done, total });
        await delay(60);
      }
      return {
        bin_path: String(args?.["path"] ?? "（浏览器预览，未写文件）"),
        meta_path: `${String(args?.["path"] ?? "mock")}.json`,
        bytes: total,
        sha256: "0".repeat(64),
      } as T;
    }
    case "dfu_flash":
    case "dfu_restore":
    case "dfu_install": {
      if (args?.["confirmed"] !== true) {
        fail("dfu", "刷写会覆盖整个应用区且不可撤销；请在界面上确认后重试");
      }
      const target = String(args?.["target"] ?? "");
      const phase =
        command === "dfu_flash"
          ? "flash"
          : command === "dfu_install" && target !== "stock"
            ? "flash"
            : "restore";
      const total = 64 * 1024;
      for (let done = 0; done <= total; done += total / 4) {
        emit("dfu://progress", { phase, done, total });
        await delay(60);
      }
      const report = {
        bytes: total,
        pages: total / 256,
        verified: true,
        reset: true,
        sha256: "0".repeat(64),
        app_back: true,
      };
      if (command !== "dfu_install") {
        return report as T;
      }
      const stock = target === "stock";
      return {
        ...report,
        target: stock ? "stock" : "update",
        label: stock ? "原厂固件" : "SignalRGB 自定义固件",
        version: stock ? "stock" : "69.2.1",
        kind: stock ? "stock" : "signalrgb",
      } as T;
    }
    case "dfu_reset":
      return true as T;
    default:
      fail("unknown-command", `浏览器预览未实现命令 ${command}`);
  }
}
