/**
 * 与 Rust 侧 serde 输出一一对应的类型。
 *
 * 命名刻意保持 snake_case：Rust 的 `KeyLayout` / `Profile` 直接序列化，
 * 前端再做一层 camelCase 转换只会制造两套字段名。
 */

export type DeviceState = "disconnected" | "connecting" | "ready" | "servicing";

export type FirmwareKind = "stock" | "signal-rgb" | "unknown";

export interface DeviceInfo {
  path: string;
  product_name: string;
  vendor_id: number;
  product_id: number;
  serial: string | null;
  via_protocol: number;
  firmware_version: string | null;
  firmware_kind: FirmwareKind;
}

export interface Snapshot {
  device: DeviceInfo | null;
  state: DeviceState;
  revision: number;
}

/** 后端音乐律动线程状态。 */
export interface RhythmStatus {
  running: boolean;
  /** 暂停保持：采集继续排空，但包/s 为 0，键盘保留最后一帧。 */
  paused: boolean;
  mode: "compact" | "full";
  /** 设置里的目标帧率（不是实测帧率）。 */
  target_fps: number;
  fps: number;
  packets_per_second: number;
  device: string | null;
  /** 最近一帧的 21 段电平（0–255，与 0x2B 同口径）。 */
  levels: number[];
  frames_total: number;
  packets_total: number;
  error: string | null;
}

/** 21 段频谱段数；与固件 `0x2B` 电平长度一致。 */
export const RHYTHM_BAND_COUNT = 21;

/** 主机侧贪吃蛇状态（后端 `snake-status-changed` 事件）。 */
export interface SnakeStatus {
  running: boolean;
  /** 固定 `full`：贪吃蛇需要全量 130 灯。 */
  mode: string;
  target_fps: number;
  fps: number;
  /** 当前蛇身长度。 */
  length: number;
  steps_total: number;
  frames_total: number;
  packets_total: number;
  error: string | null;
}

/** GUI 可调范围；全量模式硬上限 10 fps。 */
export const SNAKE_RANGES = {
  fps: { min: 3, max: 10, step: 1 },
  hue: { min: 0, max: 255, step: 1 },
  saturation: { min: 0, max: 255, step: 1 },
} as const;

export const SNAKE_DEFAULTS = {
  fps: 4,
  hue: 100,
  saturation: 255,
} as const;

/** 实时灯效预览帧（后端 `led-frame` 事件）。 */
export interface LedFrame {
  source: "stream" | "readback";
  /** 单调递增；前端丢弃旧帧。 */
  seq: number;
  /** 130 颗逻辑灯的扁平 RGB：0–108 键，109–129 前灯条锚点。 */
  colors: number[];
  /** 21 段电平；仅 `stream` 有。 */
  levels: number[] | null;
  mode: "compact" | "full" | "effect";
  /** 后端发帧时刻（Unix 毫秒）。 */
  at_ms: number;
  /** 清空信号（停止/断连），不是可显示的灯色。 */
  clear?: boolean;
}

/** 逻辑灯总数：109 键 + 21 锚点。 */
export const LOGICAL_LED_COUNT = 130;
/** 按键灯的索引上界；109 起是前灯条锚点。 */
export const KEY_LED_COUNT = 109;

/** M7 律动调参。默认值与 `nut108_audio::AudioConfig::default()` 一致。 */
export interface RhythmSettings {
  device: string | null;
  fps: number;
  gain: number;
  desat: number;
  tilt_db: number;
  floor: number;
  peak: number;
}

export type StartupMode = "normal" | "rhythm";

/** M7 应用设置：律动调参 + 开机自启 + 启动模式。 */
export interface AppSettings {
  rhythm: RhythmSettings;
  autostart: boolean;
  startup_mode: StartupMode;
}

/** WASAPI 输出回环设备下拉项。 */
export interface RhythmDeviceInfo {
  name: string;
  id: string;
  is_default: boolean;
}

/** 控件范围与后端 `AudioConfig::validate()` / CLI 参数一致。 */
export const RHYTHM_RANGES = {
  fps: { min: 1, max: 30, step: 1 },
  gain: { min: 0, max: 3, step: 0.05 },
  desat: { min: 0, max: 1, step: 0.05 },
  tilt_db: { min: -30, max: 30, step: 1 },
  floor: { min: 0, max: 1, step: 0.05 },
  peak: { min: 0, max: 2, step: 0.05 },
} as const;

export const RHYTHM_DEFAULTS: RhythmSettings = {
  device: null,
  fps: 30,
  gain: 0.6,
  desat: 0.25,
  tilt_db: 16,
  floor: 0,
  peak: 1,
};

export interface KeyLayoutItem {
  key_index: number;
  matrix_cell: number;
  logical_led: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface KeyLayout {
  keys: KeyLayoutItem[];
  width: number;
  height: number;
}

export interface DeviceScope {
  vendor_id: number;
  product_id: number;
  rows: number;
  cols: number;
  layers: number;
  firmware_kind: FirmwareKind;
}

export type ProfileSource = "capture" | "import" | "official-import" | "duplicate";

export interface ProfileSummary {
  id: string;
  name: string;
  updated_at: string;
  source: ProfileSource;
  partial: boolean;
  device: DeviceScope;
}

export interface HsColor {
  h: number;
  s: number;
}

export interface LightingState {
  effect: number;
  brightness: number;
  speed: number;
  color: HsColor;
}

/**
 * 方向键装饰灯动作。
 *
 * 那两组灯（「⊐」形导光条 + 右上角方灯）挂在一颗外部灯控芯片上，固件只有一根
 * D2，靠脉冲宽度区分命令：`mode` = 50 ms 切下一档，`brightness` = 100 ms 加亮度。
 * 芯片没有读回通道，所以没有「选第 N 档」，也没有「亮度 −」。
 */
export type ArrowLightAction = "mode" | "brightness";

/** 设备能力集合（Rust `DeviceCapabilities` 原样序列化，snake_case）。 */
export interface DeviceCapabilities {
  firmware_kind: FirmwareKind;
  via_protocol: number;
  layers: number;
  macro_capacity: number;
  rgb_channels_read: number;
  rgb_channels_write: number;
  vendor_0x21: boolean;
  /** 固件自有版本，序列化成 `[major, minor, patch]`。 */
  firmware_version: number[] | null;
  supports_compact: boolean;
  supports_frame_commit: boolean;
  supports_levels: boolean;
  /** 69.0.3 起：`0x2C` 方向键装饰灯脉冲。 */
  supports_arrow_light: boolean;
  /** 69.1.0 起：`0x2D` 读当前灯色。 */
  supports_led_readback: boolean;
  /** 69.1.0 起：`0x2E` 设备状态（电量/连接方式）。 */
  supports_device_status: boolean;
  /** 69.2.0 起：`0x2F` 上色层，动态灯效/律动不改变锁定键。 */
  supports_paint_layer: boolean;
}

export type ConnectionKind = "usb" | "bluetooth" | "wireless24" | "unknown";

export type TransportKind = "none" | "usb" | "wireless";

export type ModuleState = "none" | "pairing" | "connected" | "disconnected" | "reject";

/**
 * 设备状态（Rust `DeviceStatus` 原样序列化）。
 *
 * 电量只在 `transport === "wireless" && module === "connected"` 时可信：
 * USB 直连时无线模块不在线，固件里的 `md_info.bat` 恒为初值 100。
 */
export interface DeviceStatus {
  battery: number;
  connection: ConnectionKind;
  bluetooth_channel: number | null;
  transport: TransportKind;
  module: ModuleState;
  charging: boolean;
  full: boolean;
  srgb_active: boolean;
  compact: boolean;
  levels_valid: boolean;
}

export interface Keymap {
  layers: number;
  rows: number;
  cols: number;
  keycodes: number[];
}

export interface KeyDiff {
  cell: number;
  expected: number;
  actual: number;
}

export type KeycodeCategory =
  | "special"
  | "basic"
  | "extended"
  | "layer"
  | "macro"
  | "custom";

export interface KeycodeEntry {
  raw: number;
  name: string;
  category: KeycodeCategory;
}

/** 后台服务的会话快照：重开窗口时恢复状态的唯一入口。 */
export interface SessionSnapshot {
  /** 后台服务启动标识；变了说明服务重启过，缓存全部作废。 */
  boot_id: string;
  protocol: number;
  version: string;
  pid: number;
  portable: boolean;
  data_dir: string;
  /** `disconnected` / `connecting` / `ready` / `servicing`。 */
  device_state: string;
  device: { name: string; firmware: string | null; transport: string | null } | null;
  /** 设备 actor 的 revision，单调递增。 */
  revision: number;
  /** 镜像缓存版本；判断是否需要重拉键位/灯效。 */
  mirror_rev: number;
  rhythm_running: boolean;
  led_preview: boolean;
  /** 灯色帧水位；界面丢弃 `seq <= led_seq` 的旧帧。 */
  led_seq: number;
  /** 是否有界面进程连着。 */
  ui_attached: boolean;
  /** 同一 `boot_id` 内界面曾经断开过。 */
  recovering: boolean;
  last_error: string | null;
}

/**
 * 后台服务持有的设备镜像缓存。
 *
 * 重开窗口时这些值已经是读好的：键位那 5 层回读（USB 约 2 s、2.4G 2–4 s）
 * 可以整段跳过。`null` 表示后台也没读到，需要按老路径去读设备。
 */
export interface DeviceCache {
  keymap: Keymap | null;
  lighting: LightingState | null;
  /** 4 个 RGB 记录；只有记录 0 可写。 */
  rgb: (HsColor[] | null)[];
  sleep: number | null;
  /** 可能已过期（后台只缓存 2 s），界面按需重取。 */
  status: DeviceStatus | null;
  capabilities: DeviceCapabilities | null;
  mirror_rev: number;
}

export interface Bootstrap {
  snapshot: Snapshot;
  version: string;
  layout: KeyLayout;
  profiles: ProfileSummary[];
  broken_profiles: string[];
  portable: boolean;
  /**
   * 运行平台：`std::env::consts::OS`（`windows` / `linux` / `macos`）。
   *
   * 旧版守护进程没有这个字段，所以按可选处理：读不到时文案走 Windows 分支，
   * 与 v0.3.x 的行为一致。
   */
  platform?: string;
  last_error: string | null;
  keycodes: KeycodeEntry[];
  data_dir: string;
  settings: AppSettings;
  /** 双进程架构新增；单进程的旧后端没有这两块。 */
  session?: SessionSnapshot;
  cache?: DeviceCache;
}

export interface ProfileListing {
  profiles: ProfileSummary[];
  broken: string[];
}

export type MacroAction =
  | { kind: "tap"; keycode: number }
  | { kind: "down"; keycode: number }
  | { kind: "up"; keycode: number }
  | { kind: "delay"; ms: number };

export interface MacroView {
  count: number;
  capacity: number;
  used: number;
  macros: MacroAction[][];
  warning: string | null;
}

export interface MacroWriteResult {
  verified: boolean;
  bytes: number;
}

export type WriteStage = "keymap" | "macros" | "lighting" | "rgb" | "sleep";

export type StageStatus = "started" | "finished" | "failed";

export interface ApplyProgress {
  stage: WriteStage;
  status: StageStatus;
  detail?: string;
}

export interface StageReport {
  stage: WriteStage;
  ok: boolean;
  skipped: boolean;
  detail?: string;
}

export interface ApplyReport {
  stages: StageReport[];
  complete: boolean;
  failed_stage?: WriteStage;
  may_have_partially_written: boolean;
}

export interface ApplyOutcome {
  report: ApplyReport;
  backup_path?: string;
}

export interface WriteFailed {
  stage: WriteStage;
  message: string;
  may_have_partially_written: boolean;
  device_updated: boolean;
}

export interface ImportOutcome {
  profile: {
    id: string;
    name: string;
    source: ProfileSource;
  };
  degraded: boolean;
  warnings: string[];
}

export interface ApiError {
  code: string;
  message: string;
}

/* ------------------------------ DFU（WB32 私有协议） ------------------------------ */

/** 一台 DFU 模式设备。 */
export interface DfuDevice {
  bus: string;
  address: number;
  serial: string | null;
}

/** 应用模式 / DFU 模式在线情况。 */
export interface DfuStatus {
  app_present: boolean;
  devices: DfuDevice[];
}

/** bootloader 芯片信息。 */
export interface DfuInfo {
  bootloader: string;
  chip_id: number;
  flash_size: number;
  sram_size: number;
  app_limit: number;
}

/** 整片备份结果。 */
export interface DfuBackupReport {
  bin_path: string;
  meta_path: string;
  bytes: number;
  sha256: string;
}

/** 刷写 / 恢复结果。 */
export interface DfuFlashReport {
  bytes: number;
  pages: number;
  verified: boolean;
  reset: boolean;
  sha256: string;
  /** 复位后是否等到应用模式重新上线。 */
  app_back: boolean;
}

/** `dfu://progress` 事件载荷。 */
export interface DfuProgress {
  phase: "backup" | "flash" | "restore";
  done: number;
  total: number;
}

/* --------------------- 固件目录（一键更新 / 一键还原） --------------------- */

/** 内置或外部固件的一份条目。 */
export interface FirmwareEntry {
  /** 稳定 id：`update` / `stock`。 */
  id: string;
  label: string;
  kind: "signalrgb" | "stock";
  version: string;
  size: number;
  sha256: string;
  summary: string;
  /** 编译期内置，或来自 `NUT108_FIRMWARE_DIR`。 */
  source: "bundled" | "external";
  /** 外部目录里的路径；内置固件为 null。 */
  path: string | null;
  available: boolean;
  /** 不可用原因（给人看的一句话）。 */
  problem: string | null;
}

/** 固件目录整体。 */
export interface FirmwareCatalog {
  entries: FirmwareEntry[];
  /** 生效的外部固件目录。 */
  override_dir: string | null;
  /** 外部目录不可用时的原因；此时 `entries` 为空。 */
  problem: string | null;
}

/** 一键刷写结果：在 `DfuFlashReport` 上补「刷的是哪份固件」。 */
export interface DfuInstallReport extends DfuFlashReport {
  target: string;
  label: string;
  version: string;
  kind: "signalrgb" | "stock";
}

/** 官方页面占用提示：所有写操作弹窗都必须带这段说明。 */
export const WEBHID_WARNING =
  "官方网页驱动（WebHID）不参与本驱动的文件租约，两边同时写入会互相覆盖，可能导致键位、宏或灯效错乱。写入前请关闭官方驱动页面；本应用无法自动检测它是否打开。";

export const STAGE_LABEL: Record<WriteStage, string> = {
  keymap: "键位",
  macros: "宏",
  lighting: "灯效",
  rgb: "RGB",
  sleep: "休眠",
};

/** 官方 16 项灯效（effect 是 QMK rgb_matrix 效果 ID）。 */
export const LIGHTING_EFFECTS: Array<{ effect: number; label: string }> = [
  { effect: 2, label: "单色常亮" },
  { effect: 5, label: "单色呼吸" },
  { effect: 6, label: "红尘滚滚" },
  { effect: 9, label: "吉祥风火轮" },
  { effect: 13, label: "风吹麦浪" },
  { effect: 15, label: "勇往直前" },
  { effect: 16, label: "顶峰相聚" },
  { effect: 24, label: "璀璨星河" },
  { effect: 25, label: "万家灯火" },
  { effect: 26, label: "左右逢源" },
  { effect: 29, label: "星河灿烂" },
  { effect: 30, label: "星火燎原" },
  { effect: 33, label: "点石成金" },
  { effect: 34, label: "锦上添花" },
  { effect: 35, label: "昙花一现" },
  { effect: 43, label: "一呼百应" },
];

/** 官方滑条范围（布局 JSON `lighting.speed` / `lighting.lightness`）。 */
export const LIGHTING_RANGES = {
  brightness: { min: 0, max: 180, step: 36 },
  speed: { min: 51, max: 255, step: 51 },
} as const;
