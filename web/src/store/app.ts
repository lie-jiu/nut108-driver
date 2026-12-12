import { create } from "zustand";

import { asApiError, call, subscribe } from "../api/client";
import { fetchLatestFirmware, type LatestFirmware } from "../api/github";
import type {
  AppSettings,
  ApplyOutcome,
  ApplyProgress,
  ArrowLightAction,
  Bootstrap,
  DeviceCache,
  DeviceCapabilities,
  DeviceStatus,
  DfuBackupReport,
  DfuFlashReport,
  DfuInfo,
  DfuInstallReport,
  DfuProgress,
  DfuStatus,
  FirmwareCatalog,
  HsColor,
  ImportOutcome,
  KeyDiff,
  KeyLayout,
  KeycodeEntry,
  Keymap,
  LightingState,
  MacroAction,
  MacroView,
  ProfileSummary,
  RhythmDeviceInfo,
  RhythmStatus,
  SnakeStatus,
  Snapshot,
  WriteFailed,
} from "../api/types";
import { RHYTHM_BAND_COUNT, RHYTHM_DEFAULTS, SNAKE_DEFAULTS, type LedFrame } from "../api/types";
import { clearLiveFrame, setLiveFrame } from "./liveFrame";

/** 前端使用的键位布局（camelCase）。 */
export interface KeyboardKey {
  keyIndex: number;
  matrixCell: number;
  logicalLed: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * 把后台的镜像缓存转成 store 补丁；**没有任何可用值时返回 `null`**。
 *
 * 返回 `null` 和返回 `{}` 是两件事：调用方拿到 `null` 才会去读设备。后台的
 * `cache` 对象永远存在（字段全 `null` 也是一个对象），所以不能靠「cache 有没有值」
 * 判断——那样首次开窗会把 `refreshDeviceData()` 去重挡掉，界面全空。
 */
export function cachePatch(cache: DeviceCache | undefined): Partial<AppStore> | null {
  if (!cache) {
    return null;
  }
  const patch: Partial<AppStore> = {};
  if (cache.keymap) patch.keymap = cache.keymap;
  if (cache.lighting) patch.lighting = cache.lighting;
  if (cache.rgb[0]) patch.rgb = cache.rgb[0];
  if (cache.sleep !== null) patch.sleep = cache.sleep;
  if (cache.capabilities) patch.capabilities = cache.capabilities;
  if (cache.status) patch.deviceStatus = cache.status;
  return Object.keys(patch).length > 0 ? patch : null;
}

export interface KeyboardLayout {
  keys: KeyboardKey[];
  /** 按 keyIndex 查找键。keys 数组因剔除变体键存在下标偏移，禁止用 keys[keyIndex] 取键。 */
  keyByIndex: Map<number, KeyboardKey>;
  width: number;
  height: number;
}

/** 按 keyIndex 安全取键；keyIndex 与 keys 数组下标不是一回事。 */
export function findKeyByIndex(
  layout: KeyboardLayout | null,
  keyIndex: number | null,
): KeyboardKey | null {
  if (!layout || keyIndex === null) {
    return null;
  }
  return layout.keyByIndex.get(keyIndex) ?? null;
}

/** ISO Enter 变体的备用键（VIA `3,12\n\n\n0,1`），真机 ANSI 布局没有它。 */
const phantomMatrixCells = new Set([75]);
export function toKeyboardLayout(layout: KeyLayout): KeyboardLayout {
  // VIA 的 KLE 定义把 ISO Enter 变体也当成真键展开，它落在 x=22.75，
  // 超出机身 22.5U，渲染出来就是最右边那颗孤立的黑键。真机是 ANSI 布局，
  // 因此在显示层剔除；键码表里对应的 cell 仍保留，不改动固件数据口径。
  const keys: KeyboardKey[] = layout.keys
    .filter((key) => !phantomMatrixCells.has(key.matrix_cell))
    .map((key) => ({
      keyIndex: key.key_index,
      matrixCell: key.matrix_cell,
      logicalLed: key.logical_led,
      x: key.x,
      y: key.y,
      w: key.w,
      h: key.h,
    }));

  // 固件灯表漏掉了 Esc（矩阵 0,0，physical LED 10 是孤儿灯），
  // 布局里补一颗只用于显示/改键的键；补完后与 VIA 定义的 109 颗真键一致。
  if (!keys.some((key) => key.matrixCell === 0)) {
    keys.push({
      // 用现有最大键序 +1，不能用 keys.length：剔除变体键后两者会撞号。
      keyIndex: Math.max(...keys.map((key) => key.keyIndex)) + 1,
      matrixCell: 0,
      logicalLed: -1,
      x: 0,
      y: 0,
      w: 1,
      h: 1,
    });
  }

  return {
    keys,
    keyByIndex: new Map(keys.map((key) => [key.keyIndex, key])),
    // 用实际键位重算尺寸，否则被剔除的变体键会把外壳右侧撑出一段空白。
    width: Math.max(...keys.map((key) => key.x + key.w)),
    height: Math.max(...keys.map((key) => key.y + key.h)),
  };
}

export type ToastKind = "info" | "success" | "error";

export interface Toast {
  kind: ToastKind;
  text: string;
}

interface AppStore {
  ready: boolean;
  snapshot: Snapshot;
  layout: KeyboardLayout | null;
  keycodes: KeycodeEntry[];
  keymap: Keymap | null;
  lighting: LightingState | null;
  /** 设备能力集合；未连接为 null。UI 的开关按它渲染，不靠猜。 */
  capabilities: DeviceCapabilities | null;
  /** 设备状态（电量/连接方式）；未连接或老固件为 null。 */
  deviceStatus: DeviceStatus | null;
  /** 设备当前实际灯色（`0x2D` 只读预览，130 颗）；未读取为 null。 */
  deviceColors: [number, number, number][] | null;
  /** 固件效果实时回读预览开关；律动运行时自动关闭。 */
  ledPreview: boolean;
  /** 记录 0：唯一可写、可编辑的 RGB 数据。 */
  rgb: HsColor[] | null;
  /** 记录 1-3：只读快照，绝不进入 rgbDraft / 写入路径。 */
  rgbReadOnly: HsColor[] | null;
  macros: MacroView | null;
  sleep: number | null;
  rhythm: RhythmStatus;
  /** 主机侧贪吃蛇（全量 130 灯推流）。 */
  snake: SnakeStatus;
  /**
   * 贪吃蛇运行期间暂停上色层：`0x2F` 会盖在推流帧上，锁定的键会挡住蛇。
   * 停止后置回 false，`usePaintLayerSync` 会自动把本地草稿重新推回固件。
   */
  paintSuppressed: boolean;
  /** M7 设置：律动调参、开机自启、启动模式。 */
  settings: AppSettings;
  /** 可选的输出回环设备（Windows WASAPI）。 */
  rhythmDevices: RhythmDeviceInfo[];
  profiles: ProfileSummary[];
  brokenProfiles: string[];
  version: string;
  dataDir: string;
  portable: boolean;
  /** 守护进程所在平台；空串表示旧后端没这个字段。 */
  platform: string;
  busy: string | null;
  lastError: string | null;
  toast: Toast | null;
  progress: ApplyProgress | null;
  /** DFU：应用/DFU 模式在线情况（纯枚举，不打开设备）。 */
  dfuStatus: DfuStatus | null;
  /** DFU：bootloader 芯片信息。 */
  dfuInfo: DfuInfo | null;
  /** DFU：最近一次进度事件。 */
  dfuProgress: DfuProgress | null;
  /** 固件目录：一键更新 / 一键还原用的两份固件与可用性。 */
  firmwareCatalog: FirmwareCatalog | null;
  /** 固件仓库上的最新版本（读不到时为 null，不阻断任何操作）。 */
  firmwareLatest: LatestFirmware | null;
  /** 版本检测失败原因；只显示在面板里，不弹 toast。 */
  firmwareLatestError: string | null;
  /** 上次检测时间（毫秒）。 */
  firmwareLatestCheckedAt: number | null;

  bootstrap: () => Promise<void>;
  connect: () => Promise<void>;
  disconnect: () => Promise<void>;
  refreshDeviceData: () => Promise<void>;
  /** 读一次设备状态（`0x2E`）；失败静默，不打断轮询。 */
  refreshDeviceStatus: () => Promise<void>;
  /** 读设备当前灯色（`0x2D`，只读预览）；律动运行时会被拒绝。 */
  readDeviceColors: () => Promise<void>;
  readKeymap: () => Promise<void>;
  applyLayer: (layer: number, keys: number[]) => Promise<KeyDiff[] | null>;
  applyLighting: (lighting: LightingState, save: boolean) => Promise<void>;
  pulseArrowLight: (action: ArrowLightAction) => Promise<boolean>;
  readRgb: (record: number) => Promise<void>;
  applyRgb: (cells: HsColor[], save: boolean) => Promise<void>;
  /** 推送上色层（固件 69.2.0+）；mask 17 字节，colors 130 颗逻辑灯。 */
  applyPaintLayer: (mask: number[], colors: HsColor[], enabled: boolean) => Promise<boolean>;
  /** 清空固件里的上色层，并把图层开关恢复到 `enabled`。 */
  clearPaintLayer: (enabled: boolean) => Promise<boolean>;
  readMacros: () => Promise<void>;
  writeMacros: (macros: MacroAction[][]) => Promise<void>;
  writeSleep: (minutes: number) => Promise<void>;
  setRhythm: (running: boolean) => Promise<void>;
  /** 开/停贪吃蛇；启动参数只在开始时读取。 */
  setSnake: (running: boolean, params?: SnakeParams) => Promise<void>;
  /** 贪吃蛇运行中把某颗键变成苹果；宽键/蛇身键会被后端拒绝。 */
  setSnakeFood: (led: number) => Promise<void>;
  /** 开/关固件效果回读预览（`0x2D` 只读）。 */
  setLedPreview: (enabled: boolean) => Promise<void>;
  pauseRhythm: () => Promise<void>;
  resumeRhythm: () => Promise<void>;
  updateSettings: (settings: AppSettings) => Promise<boolean>;
  saveAndRestartRhythm: (settings: AppSettings) => Promise<boolean>;
  resetSettings: () => Promise<boolean>;
  loadRhythmDevices: () => Promise<void>;
  saveProfile: (name: string) => Promise<string | null>;
  renameProfile: (id: string, name: string) => Promise<void>;
  duplicateProfile: (id: string, name: string) => Promise<void>;
  deleteProfile: (id: string) => Promise<void>;
  exportProfile: (id: string, path: string) => Promise<void>;
  importProfile: (path: string) => Promise<ImportOutcome | null>;
  applyProfile: (id: string) => Promise<ApplyOutcome | null>;
  restoreProfile: (path: string) => Promise<ApplyOutcome | null>;
  notify: (kind: ToastKind, text: string) => void;
  clearToast: () => void;
  setBusy: (label: string | null) => void;

  /* ---- DFU（WB32 私有协议）：刷写/恢复只在前端显式确认后才带 confirmed=true ---- */
  refreshDfuStatus: () => Promise<void>;
  readDfuInfo: () => Promise<void>;
  /** 读内置固件目录；失败只清空，不打断面板。 */
  refreshFirmwareCatalog: () => Promise<void>;
  /** 一键更新（`update`）/ 一键还原官方固件（`stock`）。 */
  dfuInstall: (target: "update" | "stock") => Promise<DfuInstallReport | null>;
  /**
   * 取一次固件仓库最新版本，并（仅首次）在固件偏旧时提示更新。
   * 原厂固件不参与比较——只在第三方固件（69.x）上提示。
   */
  checkFirmwareUpdate: (force?: boolean) => Promise<void>;
  dfuBackup: (path: string, size?: number) => Promise<DfuBackupReport | null>;
  dfuFlash: (
    path: string,
    sha256: string | null,
    verify: boolean,
    reset: boolean,
  ) => Promise<DfuFlashReport | null>;
  dfuRestore: (path: string) => Promise<DfuFlashReport | null>;
  dfuReset: () => Promise<boolean>;
}

const initialSnapshot: Snapshot = { device: null, state: "disconnected", revision: 0 };

/** 贪吃蛇启动参数；与后端 `start_snake` 的字段名一致。 */
export interface SnakeParams {
  fps: number;
  hue: number;
  saturation: number;
}

function idleSnake(targetFps = SNAKE_DEFAULTS.fps): SnakeStatus {
  return {
    running: false,
    mode: "full",
    target_fps: targetFps,
    fps: 0,
    length: 0,
    steps_total: 0,
    frames_total: 0,
    packets_total: 0,
    error: null,
  };
}

function idleRhythm(targetFps = RHYTHM_DEFAULTS.fps): RhythmStatus {
  return {
    running: false,
    paused: false,
    mode: "compact",
    target_fps: targetFps,
    fps: 0,
    packets_per_second: 0,
    device: null,
    levels: new Array<number>(RHYTHM_BAND_COUNT).fill(0),
    frames_total: 0,
    packets_total: 0,
    error: null,
  };
}

/** 两个设备状态是否完全一致：一致就不 set，避免 2 s 轮询带来的无意义重渲染。 */
function sameDeviceStatus(a: DeviceStatus, b: DeviceStatus): boolean {
  return (
    a.battery === b.battery &&
    a.connection === b.connection &&
    a.bluetooth_channel === b.bluetooth_channel &&
    a.transport === b.transport &&
    a.module === b.module &&
    a.charging === b.charging &&
    a.full === b.full &&
    a.srgb_active === b.srgb_active &&
    a.compact === b.compact &&
    a.levels_valid === b.levels_valid
  );
}

let subscribed = false;
let subscribing = false;
/** 连接事件和 connect() 自身都会触发刷新；合并成一次，避免 startup 读两遍设备。 */
let refreshing = false;
/** 同一 revision 的快照只刷一次；mock 太快时并发锁拦不住「事件先到、connect 后到」。 */
let lastRefreshedRevision = -1;
/** StrictMode 会在 dev 下双调用 effect；bootstrap 必须幂等。 */
let bootstrapped = false;
/** 启动模式为律动时，等设备就绪后只尝试一次；失败不反复弹窗。 */
let autostartPending = false;
let autostartAttempted = false;
/** 版本检测一次会话只发一轮网络请求；用户点「重新检测」才 force 重取。 */
let firmwareChecked = false;

async function guard<T>(
  set: (partial: Partial<AppStore>) => void,
  label: string,
  action: () => Promise<T>,
): Promise<T> {
  set({ busy: label, lastError: null });
  try {
    return await action();
  } finally {
    set({ busy: null });
  }
}

export const useApp = create<AppStore>((set, get) => {
  function notify(kind: ToastKind, text: string): void {
    set({ toast: { kind, text } });
  }

  function failure(error: unknown): void {
    const shaped = asApiError(error);
    set({ lastError: shaped.message });
    notify("error", shaped.message);
  }

  async function refreshProfiles(): Promise<void> {
    const listing = await call<{ profiles: ProfileSummary[]; broken: string[] }>("profile_list");
    set({ profiles: listing.profiles, brokenProfiles: listing.broken });
  }

  /**
   * 开机自启 + 启动模式=律动：设备就绪后自动进律动。
   * 只试一次；失败保留一条错误，不空转重试，也不在设备未就绪时反复提示。
   */
  async function tryAutostart(): Promise<void> {
    if (!autostartPending || autostartAttempted) {
      return;
    }
    autostartAttempted = true;
    autostartPending = false;
    try {
      const status = await call<RhythmStatus>("start_rhythm");
      set({ rhythm: status });
    } catch (error) {
      const shaped = asApiError(error);
      set({ rhythm: { ...idleRhythm(get().settings.rhythm.fps), error: shaped.message } });
      notify("error", `自动进入律动失败：${shaped.message}`);
    }
  }

  /** 把服务端返回的设置落到 store；运行时按需要重启推流让新参数生效。 */
  async function applySettings(saved: AppSettings, restart: boolean): Promise<void> {
    set({
      settings: saved,
      rhythm: { ...get().rhythm, target_fps: saved.rhythm.fps },
    });
    if (restart && get().rhythm.running) {
      await call("stop_rhythm");
      set({ rhythm: idleRhythm(saved.rhythm.fps) });
      const status = await call<RhythmStatus>("start_rhythm");
      set({ rhythm: status });
    }
  }

  return {
    ready: false,
    snapshot: initialSnapshot,
    layout: null,
    keycodes: [],
    keymap: null,
    lighting: null,
    capabilities: null,
    deviceStatus: null,
    deviceColors: null,
    ledPreview: false,
    rgb: null,
    rgbReadOnly: null,
    macros: null,
    sleep: null,
    rhythm: idleRhythm(),
    snake: idleSnake(),
    paintSuppressed: false,
    settings: {
      rhythm: { ...RHYTHM_DEFAULTS },
      autostart: false,
      startup_mode: "normal",
    },
    rhythmDevices: [],
    profiles: [],
    brokenProfiles: [],
    version: "",
    dataDir: "",
    portable: false,
    platform: "",
    busy: null,
    lastError: null,
    toast: null,
    progress: null,
    dfuStatus: null,
    dfuInfo: null,
    dfuProgress: null,
    firmwareCatalog: null,
    firmwareLatest: null,
    firmwareLatestError: null,
    firmwareLatestCheckedAt: null,

    notify,
    clearToast: () => {
      set({ toast: null });
    },
    setBusy: (label) => {
      set({ busy: label });
    },

    refreshDfuStatus: async () => {
      try {
        const status = await call<DfuStatus>("dfu_status");
        set({ dfuStatus: status });
      } catch (error) {
        // 纯枚举命令：失败只清空，不弹错（设备可能正被官方工具占用）
        set({ dfuStatus: null });
        set({ lastError: asApiError(error).message });
      }
    },
    readDfuInfo: async () => {
      try {
        const info = await guard(set, "正在读取芯片信息…", () => call<DfuInfo>("dfu_info"));
        set({ dfuInfo: info });
      } catch (error) {
        failure(error);
      }
    },
    refreshFirmwareCatalog: async () => {
      try {
        const catalog = await call<FirmwareCatalog>("firmware_catalog");
        set({ firmwareCatalog: catalog });
      } catch (error) {
        // 纯本地读取，失败只可能是守护进程不可用：清空即可，面板会给出禁用原因。
        set({ firmwareCatalog: null });
        set({ lastError: asApiError(error).message });
      }
    },
    dfuInstall: async (target) => {
      try {
        const report = await guard(
          set,
          target === "stock" ? "正在还原官方固件…" : "正在更新固件…",
          () => call<DfuInstallReport>("dfu_install", { target, confirmed: true }),
        );
        set({ dfuProgress: null });
        if (report.app_back) {
          notify("success", `${report.label} ${report.version} 写入完成，键盘已回到应用模式`);
        } else {
          notify(
            "info",
            `${report.label} 写入完成（${report.pages} 页），但没等到应用模式上线；可点「复位到应用模式」或拔插 USB`,
          );
        }
        return report;
      } catch (error) {
        failure(error);
        return null;
      }
    },
    checkFirmwareUpdate: async (force = false) => {
      if (!force && firmwareChecked) {
        return;
      }
      firmwareChecked = true;
      // 比较要用内置版本；面板还没加载目录时顺手取一次（幂等）。
      if (!get().firmwareCatalog) {
        try {
          const catalog = await call<FirmwareCatalog>("firmware_catalog");
          set({ firmwareCatalog: catalog });
        } catch {
          // 目录读不到就只按远端版本判断，不阻断检测。
        }
      }
      try {
        const latest = await fetchLatestFirmware(force);
        set({ firmwareLatest: latest, firmwareLatestError: null, firmwareLatestCheckedAt: Date.now() });
      } catch (error) {
        // 版本检测是提示，不是门禁：网络失败只记原因，不弹错。
        set({
          firmwareLatestError: asApiError(error).message,
          firmwareLatestCheckedAt: Date.now(),
        });
        return;
      }

      // 版本提示改由顶栏胶囊承担（点一下直达刷机页），这里不再弹 Toast：
      // 同一件事弹一次再留个常显胶囊，只会让舞台下方多一个占位几秒的横幅。
      // 检测结果已经落在 firmwareLatest / firmwareCatalog，胶囊自己算「是否有新版」。
    },
    dfuBackup: async (path, size) => {
      try {
        const report = await guard(set, "正在备份整片 flash…", () =>
          call<DfuBackupReport>("dfu_backup", {
            path,
            ...(size === undefined ? {} : { size }),
          }),
        );
        set({ dfuProgress: null });
        notify("success", `备份完成：${report.bytes} 字节，SHA-256 ${report.sha256.slice(0, 12)}…`);
        return report;
      } catch (error) {
        failure(error);
        return null;
      }
    },
    dfuFlash: async (path, sha256, verify, reset) => {
      try {
        const report = await guard(set, "正在刷写固件…", () =>
          call<DfuFlashReport>("dfu_flash", {
            path,
            sha256,
            verify,
            reset,
            confirmed: true,
          }),
        );
        set({ dfuProgress: null });
        notify(
          "success",
          report.app_back
            ? `刷写完成（${report.pages} 页），键盘已回到应用模式`
            : `刷写完成（${report.pages} 页），但没等到应用模式上线；可点「复位」或拔插 USB`,
        );
        return report;
      } catch (error) {
        failure(error);
        return null;
      }
    },
    dfuRestore: async (path) => {
      try {
        const report = await guard(set, "正在从备份恢复…", () =>
          call<DfuFlashReport>("dfu_restore", { path, confirmed: true }),
        );
        set({ dfuProgress: null });
        notify("success", `恢复完成（${report.pages} 页）`);
        return report;
      } catch (error) {
        failure(error);
        return null;
      }
    },
    dfuReset: async () => {
      try {
        const back = await guard(set, "正在复位到应用模式…", () => call<boolean>("dfu_reset"));
        notify(back ? "success" : "error", back ? "已回到应用模式" : "没等到应用模式，试试拔插 USB");
        return back;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    bootstrap: async () => {
      if (bootstrapped) {
        return;
      }
      bootstrapped = true;
      try {
        const payload = await call<Bootstrap>("get_bootstrap");
        set({
          ready: true,
          snapshot: payload.snapshot,
          layout: toKeyboardLayout(payload.layout),
          keycodes: payload.keycodes,
          profiles: payload.profiles,
          brokenProfiles: payload.broken_profiles,
          version: payload.version,
          dataDir: payload.data_dir,
          portable: payload.portable,
          platform: payload.platform ?? "",
          lastError: payload.last_error,
          settings: payload.settings,
        });
        if (payload.settings.autostart && payload.settings.startup_mode === "rhythm") {
          autostartPending = true;
          autostartAttempted = false;
          set({ rhythm: { ...idleRhythm(payload.settings.rhythm.fps), paused: true } });
        }
        // 重开窗口时设备可能已经连着：不经过 connect()，这里补一次版本检测。
        if (payload.snapshot.state === "ready") {
          void get().checkFirmwareUpdate();
        }
        // 后台服务替我们缓存了设备镜像：重开窗口时键位/灯效/RGB/休眠直接灌进 store，
        // 跳过 5 层键位回读。`null` 表示后台也没读到，下面会走老路径去读设备。
        const cached = cachePatch(payload.cache);
        if (cached) {
          set(cached);
          // 只有**真的**灌进了东西才对齐 revision：缓存对象本身永远存在（全 null 也是
          // 一个对象），无条件对齐会让 `refreshDeviceData()` 被去重逻辑挡掉，
          // 结果首次开窗一台设备都不读、界面全空。
          lastRefreshedRevision = payload.snapshot.revision;
        }
        try {
          const rhythm = await call<RhythmStatus>("rhythm_status");
          // 等设备的暂停态不要被后到的旧状态覆盖成「已停止」。
          if (!autostartPending) {
            set({ rhythm });
          }
        } catch {
          // 旧版本或 mock 没有该命令时保持默认关闭
        }
        try {
          const ledPreview = await call<boolean>("led_preview_status");
          set({ ledPreview });
        } catch {
          // 老后端没有预览命令：保持关闭
        }
        try {
          const snake = await call<SnakeStatus>("snake_status");
          // 重开窗口时贪吃蛇可能还在跑：先压住上色层，别把锁定键推回去。
          set({ snake, paintSuppressed: snake.running });
        } catch {
          // 旧后端没有贪吃蛇命令：保持停止
        }
        // 回环设备枚举推迟到律动页挂载时再做；WASAPI COM 初始化不该挡启动连接。
        if (!subscribed && !subscribing) {
          subscribing = true;
          const unsubs: Array<() => void> = [];
          try {
            unsubs.push(
              await subscribe<Snapshot>("device-state-changed", (snapshot) => {
                if (snapshot.revision <= get().snapshot.revision) {
                  return;
                }
                set({ snapshot });
                if (snapshot.state === "disconnected") {
                  clearLiveFrame();
                  // 拔线后顶栏不能继续显示上一次的「USB 有线 · 已充满」。
                  set({ deviceStatus: null, deviceColors: null });
                }
                if (snapshot.state === "ready") {
                  if (!get().keymap) {
                    void get().refreshDeviceData();
                  }
                  void tryAutostart();
                }
              }),
            );
            unsubs.push(
              await subscribe<ApplyProgress>("write-progress", (progress) => {
                set({ progress });
              }),
            );
            unsubs.push(
              await subscribe<WriteFailed>("write-failed", (failed) => {
                set({ lastError: failed.message });
                get().notify("error", failed.message);
              }),
            );
            unsubs.push(
              await subscribe<unknown>("keymap-updated", () => {
                void get().readKeymap();
              }),
            );
            unsubs.push(
              await subscribe<RhythmStatus>("rhythm-status-changed", (rhythm) => {
                // 暂停保留最后一帧；停止/异常退出时清掉预览，避免画布留旧色。
                if (!rhythm.running) {
                  clearLiveFrame();
                }
                set({ rhythm });
              }),
              await subscribe<SnakeStatus>("snake-status-changed", (snake) => {
                if (!snake.running) {
                  clearLiveFrame();
                }
                // 运行中压住上色层；停止/断连/线程出错后解除，让上色层重新下发。
                set({ snake, paintSuppressed: snake.running });
              }),
              await subscribe<LedFrame>("led-frame", (frame) => {
                setLiveFrame(frame);
              }),
            );
            unsubs.push(
              await subscribe<DfuProgress>("dfu://progress", (progress) => {
                set({ dfuProgress: progress });
              }),
            );
            // 全部监听成功后才置位：任一失败都保留 subscribed=false 供下次重试
            subscribed = true;
          } catch (error) {
            // 退订已注册监听，避免半套订阅泄漏后重试造成重复回调
            for (const unsubscribe of unsubs) {
              unsubscribe();
            }
            throw error;
          } finally {
            subscribing = false;
          }
        }
        if (payload.snapshot.state !== "ready") {
          // 启动时设备可能还没插好；主动试一次，失败留在空状态，不弹错
          await get().connect();
        } else if (cached) {
          // 后台已经缓存了键位：只补缓存里唯一没有的宏，键位/灯效/RGB 一律不再读设备。
          try {
            set({ macros: await call<MacroView>("read_macros") });
          } catch {
            // 宏读失败不挡启动；宏页有「重读设备」，进去再读也行。
          }
          void tryAutostart();
        } else {
          await get().refreshDeviceData();
          void tryAutostart();
        }
      } catch (error) {
        bootstrapped = false;
        set({ ready: true });
        failure(error);
      }
    },

    connect: async () => {
      try {
        const snapshot = await guard(set, "正在连接设备…", () =>
          call<Snapshot>("connect_device"),
        );
        set({ snapshot, lastError: null });
        await get().refreshDeviceData();
      } catch (error) {
        const shaped = asApiError(error);
        set({ lastError: shaped.message });
        // 设备不在是常态，不弹 toast；只有被占用等异常才提示
        if (shaped.code !== "transport") {
          notify("error", shaped.message);
        }
      }
    },

    disconnect: async () => {
      try {
        lastRefreshedRevision = -1;
        const snapshot = await guard(set, "正在断开…", () =>
          call<Snapshot>("disconnect_device"),
        );
        set({
          snapshot,
          keymap: null,
          lighting: null,
          capabilities: null,
          deviceStatus: null,
          deviceColors: null,
          rgb: null,
          rgbReadOnly: null,
          macros: null,
          sleep: null,
          rhythm: idleRhythm(get().settings.rhythm.fps),
          snake: idleSnake(),
          paintSuppressed: false,
        });
      } catch (error) {
        failure(error);
      }
    },

    refreshDeviceData: async () => {
      const revision = get().snapshot.revision;
      if (get().snapshot.state !== "ready" || refreshing || revision <= lastRefreshedRevision) {
        return;
      }
      refreshing = true;
      lastRefreshedRevision = revision;
      try {
        // 键位不再先独占一轮：四项只读都是独立快照，actor 会串行化 HID，
        // 但前端不用等 30 次键位事务结束才发宏/RGB 的读取。
        await Promise.all([
          get().readKeymap(),
          (async () => {
            const [lighting, rgb, macros, sleep, capabilities, deviceStatus] = await Promise.all([
              call<LightingState>("read_lighting"),
              call<HsColor[]>("read_rgb", { record: 0 }),
              call<MacroView>("read_macros"),
              call<number>("read_sleep"),
              call<DeviceCapabilities | null>("device_capabilities"),
              // 老固件没有 0x2E：拿不到就当作「无状态」，不影响其余只读
              call<DeviceStatus>("device_status").catch(() => null),
            ]);
            set({ lighting, rgb, macros, sleep, capabilities, deviceStatus });
          })(),
        ]);
        // 设备就绪后查一次固件仓库的最新版本；原厂固件不参与比较。
        void get().checkFirmwareUpdate();
      } catch (error) {
        lastRefreshedRevision = -1;
        failure(error);
      } finally {
        refreshing = false;
      }
    },

    refreshDeviceStatus: async () => {
      if (get().snapshot.state !== "ready") {
        return;
      }
      try {
        const next = await call<DeviceStatus>("device_status");
        const current = get().deviceStatus;
        if (current && sameDeviceStatus(current, next)) {
          return;
        }
        set({ deviceStatus: next });
      } catch {
        // 状态轮询失败不弹 toast：拔插、写事务、老固件都会读不到，属于常态。
      }
    },

    readDeviceColors: async () => {
      try {
        const deviceColors = await guard(set, "正在读取设备灯色…", () =>
          call<[number, number, number][]>("read_led_colors"),
        );
        set({ deviceColors });
        notify("success", `已读取 ${deviceColors.length} 颗当前灯色`);
      } catch (error) {
        failure(error);
      }
    },

    readKeymap: async () => {
      try {
        const keymap = await call<Keymap>("read_keymap");
        set({ keymap });
      } catch (error) {
        failure(error);
      }
    },

    applyLayer: async (layer, keys) => {
      try {
        const diffs = await guard(set, "正在写入键位…", () =>
          call<KeyDiff[]>("apply_layer", { layer, keys }),
        );
        if (diffs.length === 0) {
          notify("success", `第 ${layer + 1} 层写入并读回一致`);
        } else {
          notify("error", `第 ${layer + 1} 层读回有 ${diffs.length} 处差异`);
        }
        return diffs;
      } catch (error) {
        failure(error);
        return null;
      }
    },

    applyLighting: async (lighting, save) => {
      try {
        const readback = await guard(set, "正在写入灯效…", () =>
          call<LightingState>("apply_lighting", { lighting, save }),
        );
        set({ lighting: readback });
        notify("success", "灯效已写入并读回");
      } catch (error) {
        failure(error);
      }
    },

    /**
     * 方向键装饰灯：给固件发一次 D2 脉冲。
     *
     * 不走确认框：它不写 EEPROM、不改灯效模式，等价于用户按一下 `Fn+[` /
     * `Fn+]`。成功只代表脉冲发出去了——外部灯控芯片没有读回通道，档位未知。
     */
    pulseArrowLight: async (action) => {
      try {
        await guard(set, action === "mode" ? "正在切换装饰灯预设…" : "正在调高装饰灯亮度…", () =>
          call<null>("pulse_arrow_light", { action }),
        );
        notify("success", action === "mode" ? "已切到下一档预设" : "装饰灯亮度 +1");
        return true;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    readRgb: async (record) => {
      try {
        const rgb = await call<HsColor[]>("read_rgb", { record });
        // 只有记录 0 可写，才允许进入 rgb / rgbDraft。记录 1-3 只读展示，
        // 否则读一次只读记录就会覆盖草稿，后续写入会把只读内容写回记录 0。
        if (record === 0) {
          set({ rgb });
        } else {
          set({ rgbReadOnly: rgb });
        }
      } catch (error) {
        failure(error);
      }
    },

    applyRgb: async (cells, save) => {
      try {
        const result = await guard(set, "正在写入逐键颜色（147 格）…", () =>
          call<{ mismatched: number }>("apply_rgb", { cells, save }),
        );
        set({ rgb: cells });
        if (result.mismatched === 0) {
          notify("success", `147 格已写入并读回一致${save ? "（已保存）" : ""}`);
        } else {
          notify("error", `${result.mismatched} 格读回不一致`);
        }
      } catch (error) {
        failure(error);
      }
    },

    applyPaintLayer: async (mask, colors, enabled) => {
      try {
        await call<null>("apply_paint_layer", { mask, colors, enabled });
        return true;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    clearPaintLayer: async (enabled) => {
      try {
        await call<null>("clear_paint_layer", { enabled });
        return true;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    readMacros: async () => {
      try {
        const macros = await call<MacroView>("read_macros");
        set({ macros });
      } catch (error) {
        failure(error);
      }
    },

    writeMacros: async (macros) => {
      try {
        const result = await guard(set, "正在写入宏…", () =>
          call<{ verified: boolean; bytes: number }>("write_macros", { macros }),
        );
        if (result.verified) {
          notify("success", `宏已写入并读回一致（${result.bytes} 字节）`);
        } else {
          notify("error", "宏读回不一致");
        }
        await get().readMacros();
      } catch (error) {
        failure(error);
      }
    },

    writeSleep: async (minutes) => {
      try {
        const readback = await guard(set, "正在写入休眠…", () =>
          call<number>("write_sleep", { minutes }),
        );
        set({ sleep: readback });
        notify("success", `休眠时间已设为 ${readback} 分钟`);
      } catch (error) {
        failure(error);
      }
    },

    setRhythm: async (running) => {
      try {
        const status = await guard(
          set,
          running ? "正在启动音乐律动…" : "正在停止音乐律动…",
          () => call<RhythmStatus>(running ? "start_rhythm" : "stop_rhythm"),
        );
        set(running ? { rhythm: status, ledPreview: false } : { rhythm: status });
        if (status.error) {
          notify("error", status.error);
        } else {
          notify("success", running ? "音乐律动已启动" : "已停止，灯效交还固件");
        }
      } catch (error) {
        failure(error);
      }
    },

    setSnake: async (running, params) => {
      if (!running) {
        try {
          const status = await guard(set, "正在停止贪吃蛇…", () =>
            call<SnakeStatus>("stop_snake"),
          );
          // 停止后恢复上色层：usePaintLayerSync 会把本地草稿重新推回固件。
          set({ snake: status, paintSuppressed: false });
          notify("success", "已停止，灯效交还固件");
        } catch (error) {
          set({ paintSuppressed: false });
          failure(error);
        }
        return;
      }

      // 先压住上色层并清空固件里的锁定键，再开始推流；否则 0x2F 会盖住蛇身。
      set({ paintSuppressed: true });
      try {
        // 与 `0x2D` 回读互斥：先关预览，再让守护进程接管推流。
        if (get().ledPreview) {
          await call("stop_led_preview");
          set({ ledPreview: false });
        }
        if (get().capabilities?.supports_paint_layer) {
          await call("clear_paint_layer", { enabled: false });
        }
        const args: Record<string, unknown> = params ? { ...params } : {};
        const status = await guard(set, "正在启动贪吃蛇…", () =>
          call<SnakeStatus>("start_snake", args),
        );
        set({ snake: status });
        if (status.error) {
          set({ paintSuppressed: false });
          notify("error", status.error);
        } else {
          notify("success", "贪吃蛇已启动（上色层已暂停）");
        }
      } catch (error) {
        set({ paintSuppressed: false });
        failure(error);
      }
    },

    setSnakeFood: async (led) => {
      try {
        await call("set_snake_food", { led });
      } catch (error) {
        failure(error);
      }
    },

    setLedPreview: async (enabled) => {
      try {
        await call(enabled ? "start_led_preview" : "stop_led_preview");
        set({ ledPreview: enabled });
        if (!enabled) {
          clearLiveFrame();
        }
      } catch (error) {
        failure(error);
      }
    },

    pauseRhythm: async () => {
      try {
        const status = await call<RhythmStatus>("pause_rhythm");
        set({ rhythm: status });
      } catch (error) {
        failure(error);
      }
    },

    resumeRhythm: async () => {
      try {
        const status = await call<RhythmStatus>("resume_rhythm");
        set({ rhythm: status });
      } catch (error) {
        failure(error);
      }
    },

    updateSettings: async (settings) => {
      try {
        const saved = await guard(set, "正在保存律动设置…", () =>
          call<AppSettings>("update_app_settings", { settings }),
        );
        set({
          settings: saved,
          rhythm: { ...get().rhythm, target_fps: saved.rhythm.fps },
        });
        notify("success", saved.autostart ? "设置已保存，开机自启已开启" : "设置已保存");
        return true;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    /**
     * 保存设置并重启律动：参数在 start_rhythm 时才从设置里读，
     * 正在推流时单保存不会改变当前这轮，必须 stop → start 才生效。
     */
    saveAndRestartRhythm: async (settings) => {
      try {
        await guard(set, "正在保存并重启律动…", async () => {
          const saved = await call<AppSettings>("update_app_settings", { settings });
          await applySettings(saved, true);
        });
        notify("success", "设置已保存并重启律动");
        return true;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    resetSettings: async () => {
      try {
        await guard(set, "正在恢复默认设置…", async () => {
          const defaults = await call<AppSettings>("reset_app_settings");
          await applySettings(defaults, true);
        });
        notify("success", "已恢复默认设置，开机自启已关闭");
        return true;
      } catch (error) {
        failure(error);
        return false;
      }
    },

    loadRhythmDevices: async () => {
      try {
        const devices = await call<RhythmDeviceInfo[]>("rhythm_devices");
        set({ rhythmDevices: devices });
      } catch (error) {
        failure(error);
      }
    },

    saveProfile: async (name) => {
      try {
        const profile = await guard(set, "正在读取设备并保存方案…", () =>
          call<{ id: string; name: string }>("profile_save", { name }),
        );
        await refreshProfiles();
        notify("success", `已保存方案「${profile.name}」`);
        return profile.id;
      } catch (error) {
        failure(error);
        return null;
      }
    },

    renameProfile: async (id, name) => {
      try {
        await guard(set, "正在重命名…", () => call("profile_rename", { id, name }));
        await refreshProfiles();
      } catch (error) {
        failure(error);
      }
    },

    duplicateProfile: async (id, name) => {
      try {
        await guard(set, "正在复制…", () => call("profile_duplicate", { id, name }));
        await refreshProfiles();
        notify("success", `已复制为「${name}」`);
      } catch (error) {
        failure(error);
      }
    },

    deleteProfile: async (id) => {
      try {
        await guard(set, "正在删除…", () => call("profile_delete", { id }));
        await refreshProfiles();
        notify("success", "方案已删除");
      } catch (error) {
        failure(error);
      }
    },

    exportProfile: async (id, path) => {
      try {
        const saved = await guard(set, "正在导出…", () =>
          call<string>("profile_export", { id, path }),
        );
        notify("success", `已导出到 ${saved}`);
      } catch (error) {
        failure(error);
      }
    },

    importProfile: async (path) => {
      try {
        const outcome = await guard(set, "正在导入…", () =>
          call<ImportOutcome>("profile_import", { path }),
        );
        await refreshProfiles();
        notify(
          "success",
          `已导入「${outcome.profile.name}」${outcome.degraded ? "（仅键位）" : ""}`,
        );
        return outcome;
      } catch (error) {
        failure(error);
        return null;
      }
    },

    applyProfile: async (id) => {
      try {
        const outcome = await guard(set, "正在应用方案（键位 → 宏 → 灯效 → RGB → 休眠）…", () =>
          call<ApplyOutcome>("profile_apply", { id }),
        );
        await get().refreshDeviceData();
        if (outcome.report.complete) {
          notify("success", "方案已全部应用并读回一致");
        } else {
          notify(
            "error",
            `应用在「${outcome.report.failed_stage ?? "未知"}」阶段失败；备份：${outcome.backup_path ?? "—"}`,
          );
        }
        return outcome;
      } catch (error) {
        failure(error);
        return null;
      }
    },

    restoreProfile: async (path) => {
      try {
        const outcome = await guard(set, "正在恢复备份…", () =>
          call<ApplyOutcome>("profile_restore", { path }),
        );
        await get().refreshDeviceData();
        notify(
          outcome.report.complete ? "success" : "error",
          outcome.report.complete ? "备份已恢复" : "恢复未完成，见阶段明细",
        );
        return outcome;
      } catch (error) {
        failure(error);
        return null;
      }
    },
  };
});

/** 全局确认框：所有写设备动作都必须先经过它。 */
export interface ConfirmOptions {
  title: string;
  body: string;
  confirmLabel?: string;
  danger?: boolean;
}

interface ConfirmStore {
  pending: (ConfirmOptions & { resolve: (value: boolean) => void }) | null;
  confirm: (options: ConfirmOptions) => Promise<boolean>;
  settle: (value: boolean) => void;
}

export const useConfirm = create<ConfirmStore>((set, get) => ({
  pending: null,
  confirm: (options) =>
    new Promise<boolean>((resolve) => {
      set({ pending: { ...options, resolve } });
    }),
  settle: (value) => {
    const pending = get().pending;
    set({ pending: null });
    pending?.resolve(value);
  },
}));
