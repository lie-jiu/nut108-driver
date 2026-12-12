//! `nut108` 命令行：设备诊断与键位备份/恢复。
//!
//! 这里只做「读设备 → 打印/落盘」和「读文件 → 写设备 → 读回比对」；
//! 协议、状态机、租约都在 `nut108-runtime`，不在这里重复实现。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

mod dfu;

use nut108_audio::AudioConfig;
#[cfg(any(windows, target_os = "linux"))]
use nut108_audio::{Capture, Processor, full_colors};

// 采集后端：两个平台的接口同名同形，`rhythm()` 只认这个别名。
#[cfg(target_os = "linux")]
use nut108_audio::pulse::PulseLoopback as Backend;
#[cfg(windows)]
use nut108_audio::wasapi::WasapiLoopback as Backend;
use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keymap::{self, KeyDiff};
use nut108_core::macros::{MacroAction, MacroSet};
use nut108_core::protocol::{LOGICAL_LED_COUNT, MATRIX_COLS, MATRIX_ROWS, MAX_LEDS_PER_PACKET};
use nut108_core::snake::{SnakeConfig, SnakeEffect};
use nut108_core::types::{ArrowLightAction, HsColor, LightingState, MacroBuffer};
use nut108_runtime::apply::{ApplyPlan, StageStatus, capture_profile};
use nut108_runtime::connect::{connect, connect_reconnecting, data_dir};
use nut108_runtime::profile_store::{DeviceScope, Profile, ProfileStore};
use nut108_runtime::{DeviceState, ReconnectPolicy, Snapshot};

const SCHEMA: &str = "nut108.keymap/1";
const MACRO_SCHEMA: &str = "nut108.macros/1";

#[derive(Debug, Parser)]
#[command(
    name = "nut108",
    version,
    about = "NUT108 键盘驱动：设备诊断、改键、灯效、宏、配置",
    long_about = None
)]
struct Cli {
    /// 配置放在程序目录而不是 %LOCALAPPDATA%
    #[arg(long, global = true)]
    portable: bool,
    /// 详细日志
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    verbose: u8,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// 枚举设备并打印协议、固件类型、层数、宏容量、RGB 通道
    Probe {
        /// 输出 JSON 而不是表格
        #[arg(long)]
        json: bool,
    },
    /// 键位读取、写入与比对
    Keymap {
        #[command(subcommand)]
        action: KeymapAction,
    },
    /// 宏缓冲读取、写入与清空
    Macro {
        #[command(subcommand)]
        action: MacroCommand,
    },
    /// 灯效（通道 3）
    Light {
        #[command(subcommand)]
        action: LightAction,
    },
    /// 逐键 RGB 记录（通道 0；只写固件渲染用的记录 0）
    Rgb {
        #[command(subcommand)]
        action: RgbAction,
    },
    /// 休眠时间（通道 0 / value 1）
    Sleep {
        #[command(subcommand)]
        action: SleepAction,
    },
    /// 配置方案（M4）
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// 发一帧原始命令并打印响应（排查用；不做任何校验）
    Raw {
        /// 十六进制载荷，例如 `08 00 01`
        payload: String,
    },
    /// 长驻监视设备状态：拔插、自动重连都会打印（Ctrl-C 退出）
    Watch {
        /// 断连后的重连轮询间隔（毫秒）
        #[arg(long, default_value_t = 500)]
        interval_ms: u64,
        /// 连接正常时的只读心跳间隔（毫秒）；0 表示关闭
        #[arg(long, default_value_t = 2000)]
        heartbeat_ms: u64,
    },
    /// 系统音频律动（M6）：回环 → 21 段频谱 → 键盘灯
    Rhythm {
        /// 回环设备友好名；省略跟随默认输出
        #[arg(long)]
        device: Option<String>,
        /// 运行秒数；省略则一直运行到 Ctrl-C
        #[arg(long)]
        seconds: Option<f32>,
        /// 目标帧率；compact 上限 30，full 上限 10
        #[arg(long, default_value_t = 30)]
        fps: u8,
        /// 灵敏度：动态跨度 = 20 × gain dB
        #[arg(long, default_value_t = 0.6)]
        gain: f32,
        /// 去白程度
        #[arg(long, default_value_t = 0.25)]
        desat: f32,
        /// 低频 shelf 补偿 dB
        #[arg(long, default_value_t = 16.0)]
        tilt: f32,
        /// 无能量段亮度下限
        #[arg(long, default_value_t = 0.0)]
        floor: f32,
        /// 全局亮度缩放（只压发光，不改柱高）
        #[arg(long, default_value_t = 1.0)]
        peak: f32,
        /// 强制全量 130 灯推流（上限 10 fps）
        #[arg(long)]
        full: bool,
    },
    /// 主机侧 2D 贪吃蛇：AI 自动玩，全量 130 灯推流
    Snake {
        /// 目标帧率；全量模式上限 10
        #[arg(long, default_value_t = 4)]
        fps: u8,
        /// 身体色相 0–255
        #[arg(long, default_value_t = 100)]
        hue: u8,
        /// 饱和度 0–255
        #[arg(long, default_value_t = 255)]
        sat: u8,
        /// 运行秒数；省略则一直运行到 Ctrl-C
        #[arg(long)]
        seconds: Option<f32>,
        /// 随机种子；省略用当前时间
        #[arg(long)]
        seed: Option<u64>,
    },
    /// WB32 DFU 刷机、备份与回滚（M8）
    Dfu {
        #[command(subcommand)]
        action: dfu::DfuAction,
    },
    /// 设备状态：电量、连接方式、充电与接管标志（固件 69.1.0 起）
    Status {
        /// 输出 JSON 而不是表格
        #[arg(long)]
        json: bool,
    },
    /// 读取设备当前实际灯色（只读预览，固件 69.1.0 起）
    Colors {
        /// 起始逻辑灯下标 0–129
        #[arg(long, default_value_t = 0)]
        start: u8,
        /// 读取颗数；省略或 0 表示读到末尾
        #[arg(long, default_value_t = 0)]
        count: u8,
        /// 输出 JSON 而不是表格
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum KeymapAction {
    /// 读全部层并打印/保存
    Dump {
        /// 输出文件；省略则打印到 stdout
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// 把备份写回键盘（默认写全部层）
    Apply {
        /// 备份 JSON
        path: PathBuf,
        /// 只写这一层
        #[arg(long)]
        layer: Option<u8>,
        /// 只显示差异，不写设备
        #[arg(long)]
        dry_run: bool,
        /// 即使内容一致也写一遍（用于验证写路径本身）
        #[arg(long)]
        force: bool,
    },
    /// 把备份与设备比对
    Diff {
        /// 备份 JSON
        path: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum MacroCommand {
    /// 读宏缓冲并打印/保存
    Dump {
        /// 输出文件；省略则打印
        #[arg(long)]
        out: Option<PathBuf>,
        /// 同时打印原始十六进制
        #[arg(long)]
        raw: bool,
    },
    /// 把备份写回键盘
    Apply {
        /// 宏 JSON
        path: PathBuf,
        /// 只显示差异
        #[arg(long)]
        dry_run: bool,
        /// 内容一致也写一遍（验证写路径）
        #[arg(long)]
        force: bool,
    },
    /// 清空全部宏（不可撤销）
    Reset {
        /// 确认执行
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
enum LightAction {
    /// 读当前效果、亮度、速度、颜色
    Status,
    /// 修改并读回（默认不写 EEPROM）
    Set {
        /// 效果编号
        #[arg(long)]
        effect: Option<u8>,
        /// 亮度 0–255
        #[arg(long)]
        brightness: Option<u8>,
        /// 速度 0–255
        #[arg(long)]
        speed: Option<u8>,
        /// 色相 0–255
        #[arg(long)]
        hue: Option<u8>,
        /// 饱和度 0–255
        #[arg(long)]
        sat: Option<u8>,
        /// 写入 EEPROM（否则只改 RAM）
        #[arg(long)]
        save: bool,
    },
    /// 方向键装饰灯：给外部灯控芯片发 D2 脉冲（固件 69.0.3 起）
    Arrow {
        #[command(subcommand)]
        action: ArrowAction,
    },
}

#[derive(Debug, Subcommand)]
enum ArrowAction {
    /// 切下一档预设（50 ms 脉冲）
    Mode,
    /// 亮度 +1（100 ms 脉冲）
    Brightness,
}

#[derive(Debug, Subcommand)]
enum SleepAction {
    /// 读当前休眠时间（分钟）
    Get,
    /// 设置休眠时间
    Set {
        /// 分钟；0 表示不休眠
        minutes: u8,
        /// 写入 EEPROM
        #[arg(long, default_value_t = false)]
        save: bool,
    },
}

#[derive(Debug, Subcommand)]
enum RgbAction {
    /// 读一个记录的全部 147 格
    Dump {
        /// 记录号 0–3
        #[arg(long, default_value_t = 0)]
        record: u8,
        /// 输出 JSON
        #[arg(long)]
        out: Option<PathBuf>,
        /// 只打印非黑格
        #[arg(long)]
        non_black: bool,
    },
    /// 用同一颜色填满整个记录并读回（只允许固件渲染用的记录 0）
    Fill {
        /// 色相 0–255
        #[arg(long)]
        hue: u8,
        /// 饱和度 0–255
        #[arg(long)]
        sat: u8,
        /// 写入 EEPROM
        #[arg(long)]
        save: bool,
    },
    /// 写单格颜色（只允许固件渲染用的记录 0）
    Set {
        /// 记录号；只接受 0（1/2/3 只读）
        #[arg(long, default_value_t = 0)]
        record: u8,
        /// 行 0–6
        #[arg(long)]
        row: u8,
        /// 列 0–20
        #[arg(long)]
        col: u8,
        /// 色相 0–255
        #[arg(long)]
        hue: u8,
        /// 饱和度 0–255
        #[arg(long)]
        sat: u8,
        /// 写入 EEPROM
        #[arg(long)]
        save: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ProfileAction {
    /// 列出本地方案
    List {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 显示一个方案
    Show {
        /// 方案 id
        id: String,
        /// 输出完整 JSON
        #[arg(long)]
        json: bool,
    },
    /// 把设备当前状态保存为新方案
    Save {
        /// 方案名
        name: String,
    },
    /// 应用方案（键位 → 宏 → 灯效 → RGB → 休眠）
    Apply {
        /// 方案 id
        id: String,
        /// 只显示将写入的内容，不碰设备
        #[arg(long)]
        dry_run: bool,
    },
    /// 重命名
    Rename {
        /// 方案 id
        id: String,
        /// 新名字
        name: String,
    },
    /// 复制为新方案
    Copy {
        /// 源方案 id
        id: String,
        /// 新名字
        name: String,
    },
    /// 删除方案
    Delete {
        /// 方案 id
        id: String,
        /// 确认删除
        #[arg(long)]
        yes: bool,
    },
    /// 导出方案 JSON
    Export {
        /// 方案 id
        id: String,
        /// 目标文件
        path: PathBuf,
    },
    /// 导入方案（自有格式或官方 keycode-profile.json）
    Import {
        /// 源文件
        path: PathBuf,
    },
    /// 恢复一份完整方案文件（含应用前自动备份）
    Restore {
        /// 方案文件
        path: PathBuf,
        /// 只显示将写入的内容
        #[arg(long)]
        dry_run: bool,
    },
    /// 列出应用前自动备份
    Backups,
}

/// 键位备份文件。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeymapFile {
    schema: String,
    device: KeymapDevice,
    /// 每层 147 个键码名；未知键码写成 `0x7C01`
    layers: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeymapDevice {
    vendor_id: u16,
    product_id: u16,
    via_protocol: u16,
    firmware_kind: String,
    layers: u8,
    rows: u8,
    cols: u8,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let _ = cli.verbose;

    match run(cli.command, cli.portable) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("错误：{error}");
            ExitCode::from(1)
        }
    }
}

/// 可能写设备的命令返回提示文案（`--dry-run` 与纯读命令返回 `None`）。
///
/// WebHID 句柄不参与本项目的文件租约：官方页面开着时 CLI 仍能打开设备，
/// 两边写入会互相覆盖，且代码层无法检测占用，只能提示人工确认。
fn webhid_warning(command: &Command) -> Option<&'static str> {
    const WRITE: &str = "提示：官方网页驱动若同时打开，两边写入会互相覆盖，可能导致键位/宏/灯效错乱；写入前请关闭官方页面（CLI 无法检测 WebHID 占用）。";
    const RAW: &str = "提示：raw 可发送任意帧并可能写入设备；若官方网页驱动同时打开，两边写入会互相覆盖，请先关闭官方页面（CLI 无法检测 WebHID 占用）。";

    match command {
        Command::Keymap {
            action: KeymapAction::Apply { dry_run, .. },
        } => (!*dry_run).then_some(WRITE),
        Command::Macro {
            action: MacroCommand::Apply { dry_run, .. },
        } => (!*dry_run).then_some(WRITE),
        Command::Macro {
            action: MacroCommand::Reset { yes },
        } => (*yes).then_some(WRITE),
        Command::Light {
            action: LightAction::Set { .. },
        }
        | Command::Sleep {
            action: SleepAction::Set { .. },
        }
        | Command::Rgb {
            action: RgbAction::Fill { .. } | RgbAction::Set { .. },
        } => Some(WRITE),
        Command::Profile {
            action: ProfileAction::Apply { dry_run, .. } | ProfileAction::Restore { dry_run, .. },
        } => (!*dry_run).then_some(WRITE),
        // 无法从载荷判断读写，一律按可能写入处理。
        Command::Raw { .. } | Command::Rhythm { .. } | Command::Snake { .. } => Some(RAW),
        // DFU 里的 keyboot / restore-esc 走的是同一条 VIA 写路径，也会和官方页面互相覆盖。
        // 刷写/备份/复位在 DFU 模式下没有 HID 接口，提示 WebHID 风险只会误导。
        Command::Dfu { action } => match action {
            dfu::DfuAction::Keyboot | dfu::DfuAction::RestoreEsc => Some(WRITE),
            dfu::DfuAction::Status { .. }
            | dfu::DfuAction::Info
            | dfu::DfuAction::Backup { .. }
            | dfu::DfuAction::Flash { .. }
            | dfu::DfuAction::Restore { .. }
            | dfu::DfuAction::Catalog
            | dfu::DfuAction::Install { .. }
            | dfu::DfuAction::Reset => None,
        },
        _ => None,
    }
}

fn run(command: Command, portable: bool) -> Result<()> {
    if let Some(warning) = webhid_warning(&command) {
        eprintln!("{warning}");
    }
    match command {
        Command::Probe { json } => probe(json),
        Command::Keymap { action } => keymap(action),
        Command::Macro { action } => macros(action),
        Command::Raw { payload } => raw(&payload),
        Command::Light { action } => light(action),
        Command::Rgb { action } => rgb(action),
        Command::Sleep { action } => sleep(action),
        Command::Watch {
            interval_ms,
            heartbeat_ms,
        } => watch(interval_ms, heartbeat_ms),
        Command::Rhythm {
            device,
            seconds,
            fps,
            gain,
            desat,
            tilt,
            floor,
            peak,
            full,
        } => rhythm(
            device.as_deref(),
            seconds,
            fps,
            AudioConfig {
                fps,
                gain,
                desat,
                tilt_db: tilt,
                floor,
                peak,
            },
            full,
        ),
        Command::Snake {
            fps,
            hue,
            sat,
            seconds,
            seed,
        } => snake(fps, hue, sat, seconds, seed),
        Command::Profile { action } => profile(action, portable),
        Command::Dfu { action } => dfu::run(action),
        Command::Status { json } => status(json),
        Command::Colors { start, count, json } => colors(start, count, json),
    }
}

/// M6：系统回环 → 21 段 → HID 推流。退出时一定发 `0x26` 交还固件灯效。
#[cfg(any(windows, target_os = "linux"))]
fn rhythm(
    device: Option<&str>,
    seconds: Option<f32>,
    fps: u8,
    config: AudioConfig,
    force_full: bool,
) -> Result<()> {
    use nut108_runtime::stream::StreamMode;

    // GUI 与 CLI 共用同一套范围；这里仍按 fps 参数先校验，错误文案与 GUI 一致。
    config
        .validate()
        .map_err(|error| Error::Audio(error.to_string()))?;
    let connection = connect()?;
    let handshake = connection.client.probe()?;
    if handshake.capabilities.firmware_kind != nut108_core::types::FirmwareKind::SignalRgb {
        connection.close();
        return Err(Error::Protocol(
            "需要 SignalRGB 固件（69.0.2 起支持电平）".into(),
        ));
    }
    let plan = connection.client.start_stream(!force_full)?;
    if fps > plan.mode.max_fps() {
        let _ = connection.client.stop_stream();
        connection.close();
        return Err(Error::Audio(format!(
            "{:?} 模式上限 {} fps，请求 {fps}",
            plan.mode,
            plan.mode.max_fps()
        )));
    }

    enum AudioEvent {
        Info(String),
        Frame(nut108_audio::Frame),
        Error(String),
    }

    let result = (|| -> Result<()> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let _ = ctrlc::set_handler(move || flag.store(true, Ordering::Release));

        // 采集/FFT 必须在独立线程里持续排空 WASAPI 缓冲（约 10 ms 一包），
        // 主线程只负责 HID 发送，不能被发送耗时反向拖慢采集。
        let audio_stop = stop.clone();
        let device_name = device.map(str::to_string);
        let produced = Arc::new(AtomicU64::new(0));
        let dropped = Arc::new(AtomicU64::new(0));
        let captured = Arc::new(AtomicU64::new(0));
        let thread_produced = produced.clone();
        let thread_dropped = dropped.clone();
        let thread_captured = captured.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel::<AudioEvent>(32);
        let audio_thread = thread::Builder::new()
            .name("nut108-audio".into())
            .spawn(move || {
                let mut capture = match Backend::open(device_name.as_deref()) {
                    Ok(capture) => capture,
                    Err(error) => {
                        let _ = tx.send(AudioEvent::Error(error.to_string()));
                        return;
                    }
                };
                let _ = tx.send(AudioEvent::Info(capture.description()));
                let mut processor =
                    match Processor::new(capture.sample_rate(), capture.channels(), config) {
                        Ok(processor) => processor,
                        Err(error) => {
                            let _ = tx.send(AudioEvent::Error(error.to_string()));
                            return;
                        }
                    };
                while !audio_stop.load(Ordering::Acquire) {
                    let block = match capture.read_block() {
                        Ok(block) => block,
                        Err(error) => {
                            let _ = tx.send(AudioEvent::Error(error.to_string()));
                            return;
                        }
                    };
                    thread_captured.fetch_add(block.len() as u64, Ordering::Relaxed);
                    let frames = match processor.push_interleaved(&block) {
                        Ok(frames) => frames,
                        Err(error) => {
                            let _ = tx.send(AudioEvent::Error(error.to_string()));
                            return;
                        }
                    };
                    thread_produced.fetch_add(frames.len() as u64, Ordering::Relaxed);
                    for frame in frames {
                        // 发送落后时丢旧帧，绝不反向阻塞采集；WASAPI 缓冲只有 10 ms。
                        match tx.try_send(AudioEvent::Frame(frame)) {
                            Ok(()) => {}
                            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                                thread_dropped.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return,
                        }
                    }
                }
            })
            .map_err(|error| Error::Audio(format!("启动音频线程失败: {error}")))?;

        let started = Instant::now();
        let mut frames_sent = 0u64;
        let mut writes_sent = 0u64;
        let mut send_time = Duration::ZERO;
        let mut audio_error = None;
        while !stop.load(Ordering::Acquire) {
            if seconds.is_some_and(|limit| started.elapsed().as_secs_f32() >= limit) {
                break;
            }
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(AudioEvent::Info(description)) => {
                    println!(
                        "回环：{description}；模式 {:?}{}{}，目标 {fps} fps",
                        plan.mode,
                        if plan.commit { " + 0x2A" } else { "" },
                        if plan.levels { " + 0x2B" } else { "" }
                    );
                    if plan.mode == StreamMode::Full && !force_full {
                        eprintln!("提示：固件未确认 compact，已回退全量；按 10 fps 运行。");
                    }
                }
                Ok(AudioEvent::Frame(frame)) => {
                    let colors = if plan.mode == StreamMode::Compact {
                        frame.colors.to_vec()
                    } else {
                        full_colors(&frame)
                    };
                    let levels = (plan.mode == StreamMode::Compact).then_some(frame.levels);
                    let send_started = Instant::now();
                    writes_sent += connection.client.stream_frame(colors, levels)? as u64;
                    send_time += send_started.elapsed();
                    frames_sent += 1;
                }
                Ok(AudioEvent::Error(error)) => {
                    audio_error = Some(error);
                    break;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    audio_error = Some("音频线程提前退出".into());
                    break;
                }
            }
        }
        stop.store(true, Ordering::Release);
        let _ = audio_thread.join();
        if let Some(error) = audio_error {
            return Err(Error::Audio(error));
        }
        let elapsed = started.elapsed().as_secs_f32().max(0.001);
        let per_frame_ms = send_time.as_secs_f32() * 1000.0 / frames_sent.max(1) as f32;
        let captured = captured.load(Ordering::Relaxed);
        let produced = produced.load(Ordering::Relaxed);
        let dropped = dropped.load(Ordering::Relaxed);
        println!(
            "结束：{frames_sent} 帧 / {writes_sent} 个 HID 帧，{:.1} fps，{:.0} 包/s，发送 {per_frame_ms:.1} ms/帧；采集 {:.1} k 样本/s，分析 {produced} 帧，队列丢 {dropped}",
            frames_sent as f32 / elapsed,
            writes_sent as f32 / elapsed,
            captured as f32 / elapsed / 1000.0
        );
        Ok(())
    })();

    let stopped = connection.client.stop_stream();
    connection.close();
    result?;
    stopped
}

#[cfg(not(any(windows, target_os = "linux")))]
fn rhythm(
    _device: Option<&str>,
    _seconds: Option<f32>,
    _fps: u8,
    _config: AudioConfig,
    _force_full: bool,
) -> Result<()> {
    Err(Error::Audio("律动仅支持 Windows 与 Linux".into()))
}

/// 主机侧 2D 贪吃蛇：AI 自动玩，全量 130 灯推流。
///
/// 全量模式上限 10 fps；退出时一定发 `0x26` 交还固件灯效。
fn snake(fps: u8, hue: u8, sat: u8, seconds: Option<f32>, seed: Option<u64>) -> Result<()> {
    use nut108_runtime::stream::StreamMode;

    let max_fps = StreamMode::Full.max_fps();
    if !(1..=max_fps).contains(&fps) {
        return Err(Error::Protocol(format!(
            "fps 必须在 1..={max_fps}，收到 {fps}"
        )));
    }
    let parsed = nut108_core::layout::Nut108Layout::from_json(include_str!(
        "../../../fixtures/layout/nut108-layout.json"
    ))?;
    let layout = parsed.key_layout()?;

    let connection = connect()?;
    let handshake = connection.client.probe()?;
    if handshake.capabilities.firmware_kind != nut108_core::types::FirmwareKind::SignalRgb {
        connection.close();
        return Err(Error::Protocol(
            "当前固件不是 SignalRGB 分支，不能推流".into(),
        ));
    }
    // 上色层会盖住蛇身。CLI 没有本地草稿可恢复，只能清掉并提示。
    if handshake.capabilities.supports_paint_layer {
        connection.client.clear_paint_layer(false)?;
        eprintln!(
            "已清空固件上色层（0x2F）；CLI 不保存上色内容，退出后不会恢复。GUI 启动会自动恢复。"
        );
    }
    let plan = connection.client.start_stream(false)?;
    if plan.mode != StreamMode::Full {
        let _ = connection.client.stop_stream();
        connection.close();
        return Err(Error::Protocol("贪吃蛇需要全量 130 灯模式".into()));
    }

    let config = SnakeConfig {
        hue,
        saturation: sat,
        initial_len: 3,
        seed: seed.unwrap_or_else(time_seed),
    };
    let mut engine = SnakeEffect::new(&layout, config);

    let result = (|| -> Result<()> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let _ = ctrlc::set_handler(move || flag.store(true, Ordering::Release));

        let period = Duration::from_millis(1000 / u64::from(fps));
        let started = Instant::now();
        let mut next = Instant::now();
        let mut frames = 0u64;
        let mut packets = 0u64;
        while !stop.load(Ordering::Acquire) {
            if seconds.is_some_and(|limit| started.elapsed().as_secs_f32() >= limit) {
                break;
            }
            engine.step();
            // CLI 没有可点击的键盘：苹果吃掉后自动补一颗，保持演示效果。
            if engine.food().is_none() {
                engine.place_random_food();
            }
            packets += connection
                .client
                .stream_frame(engine.render().to_vec(), None)? as u64;
            frames += 1;

            next += period;
            let now = Instant::now();
            if next > now {
                thread::sleep(next - now);
            } else {
                next = now;
            }
        }

        let elapsed = started.elapsed().as_secs_f32().max(0.001);
        println!(
            "结束：{frames} 帧 / {packets} 个 HID 帧，{:.1} fps，蛇长 {}",
            frames as f32 / elapsed,
            engine.length()
        );
        Ok(())
    })();

    let stopped = connection.client.stop_stream();
    connection.close();
    result?;
    stopped
}

/// 非零随机种子；和时间相关的调用只留在 I/O 层。
fn time_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

/// 长驻监视：验证「拔线 → Disconnected → 插回 → 自动 Ready」。
///
/// 永不返回；Ctrl-C 结束时进程退出，租约随句柄关闭释放。
fn watch(interval_ms: u64, heartbeat_ms: u64) -> Result<()> {
    let policy = ReconnectPolicy {
        poll_interval: Duration::from_millis(interval_ms.max(1)),
        heartbeat: (heartbeat_ms > 0).then(|| Duration::from_millis(heartbeat_ms)),
    };
    let connection = connect_reconnecting(policy)?;
    let snapshot = connection.client.snapshot()?;
    print_snapshot(&snapshot);
    eprintln!("监视中（Ctrl-C 退出）…");

    loop {
        match connection.client.wait_event(Duration::from_secs(5)) {
            Some(event) => print_snapshot(&event),
            // 5 秒没有任何状态变化也报一次，避免看起来像卡死
            None => {
                let snapshot = connection.client.snapshot()?;
                println!(
                    "… 无变化：{:?} rev={}",
                    snapshot.state,
                    snapshot.revision.get()
                );
            }
        }
    }
}

fn print_snapshot(snapshot: &Snapshot) {
    // 断连时保留 device 是为了让 UI 显示「刚才连的是哪台」，打印时要标出来，
    // 否则容易被读成「还连着」。
    let disconnected = snapshot.state == DeviceState::Disconnected;
    let device = snapshot.device.as_ref().map_or_else(
        || "—".to_string(),
        |info| {
            let prefix = if disconnected { "上次:" } else { "" };
            format!(
                "{prefix}{} p{} {:?}",
                info.product_name, info.via_protocol, info.firmware_kind
            )
        },
    );
    println!(
        "{:?} rev={} device={device}",
        snapshot.state,
        snapshot.revision.get()
    );
}

fn probe(json: bool) -> Result<()> {
    let connection = connect()?;
    let handshake = connection.client.probe()?;
    let snapshot = connection.client.snapshot()?;
    let info = handshake.info.clone();
    let caps = handshake.capabilities.clone();

    if json {
        let payload = serde_json::json!({
            "device": info,
            "capabilities": caps,
            "macro_count": handshake.macro_count,
            "state": format!("{:?}", snapshot.state),
            "revision": snapshot.revision.get(),
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        println!("路径        {}", info.path);
        println!("产品        {}", info.product_name);
        println!("VID:PID     {:04X}:{:04X}", info.vendor_id, info.product_id);
        println!("VIA 协议    {}", info.via_protocol);
        println!("固件分支    {:?}", info.firmware_kind);
        println!(
            "固件版本    {}",
            info.firmware_version.as_deref().unwrap_or("—")
        );
        println!(
            "律动能力    compact {} / 0x2A {} / 0x2B {}",
            caps.supports_compact, caps.supports_frame_commit, caps.supports_levels
        );
        println!("装饰灯      0x2C {}", caps.supports_arrow_light);
        println!("读色        0x2D {}", caps.supports_led_readback);
        println!("状态        0x2E {}", caps.supports_device_status);
        println!("上色层      0x2F {}", caps.supports_paint_layer);
        println!("层数        {}", caps.layers);
        println!(
            "宏          {} 条 / {} 字节",
            handshake.macro_count, caps.macro_capacity
        );
        println!(
            "RGB 通道    读 {} / 写 {}",
            caps.rgb_channels_read, caps.rgb_channels_write
        );
    }

    connection.close();
    Ok(())
}

fn status(json: bool) -> Result<()> {
    let connection = connect()?;
    let handshake = connection.client.probe()?;
    let result = connection.client.device_status();
    connection.close();
    let status = result?;

    if json {
        let payload = serde_json::json!({
            "firmware_version": handshake.info.firmware_version,
            "label": status.label(),
            "status": status,
            "battery_display": status.battery_display(),
            "charging_label": status.charging_label(),
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!(
        "固件        {}",
        handshake.info.firmware_version.as_deref().unwrap_or("—")
    );
    println!("连接        {}", status.label());
    match status.battery_display() {
        Some(percent) => println!("电量        {percent}%"),
        None => println!("电量        —（USB 有线时无线模块不在线，固件值不可信）"),
    }
    println!("充电        {}", status.charging_label());
    println!(
        "接管        {} / compact {} / 电平 {}",
        if status.srgb_active { "是" } else { "否" },
        if status.compact { "是" } else { "否" },
        if status.levels_valid {
            "有效"
        } else {
            "未收到"
        }
    );
    Ok(())
}

fn colors(start: u8, count: u8, json: bool) -> Result<()> {
    let remaining = LOGICAL_LED_COUNT.saturating_sub(u16::from(start));
    let total = if count == 0 {
        remaining
    } else {
        u16::from(count)
    };
    if total > remaining {
        return Err(Error::Protocol(format!(
            "读取区间 {start}..{} 超出上限 {LOGICAL_LED_COUNT}",
            u16::from(start) + total
        )));
    }

    let connection = connect()?;
    let result = (|| -> Result<Vec<[u8; 3]>> {
        let mut colors = Vec::with_capacity(total as usize);
        let end = u16::from(start) + total;
        let mut cursor = u16::from(start);
        while cursor < end {
            let chunk = (end - cursor).min(MAX_LEDS_PER_PACKET as u16) as u8;
            colors.extend(connection.client.read_led_colors(cursor as u8, chunk)?);
            cursor += u16::from(chunk);
        }
        Ok(colors)
    })();
    connection.close();
    let colors = result?;

    if json {
        let payload = serde_json::json!({
            "start": start,
            "count": colors.len(),
            "colors": colors,
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!("下标   R   G   B   十六进制");
    for (offset, [r, g, b]) in colors.iter().enumerate() {
        println!(
            "{:4}  {r:3} {g:3} {b:3}   #{r:02X}{g:02X}{b:02X}",
            u16::from(start) + offset as u16
        );
    }
    Ok(())
}

fn keymap(action: KeymapAction) -> Result<()> {
    match action {
        KeymapAction::Dump { out } => dump(out),
        KeymapAction::Apply {
            path,
            layer,
            dry_run,
            force,
        } => apply(&path, layer, dry_run, force),
        KeymapAction::Diff { path } => diff(&path),
    }
}

fn dump(out: Option<PathBuf>) -> Result<()> {
    let connection = connect()?;
    let device = connection.client.probe()?.info.clone();
    let map = connection.client.read_keymap()?;
    connection.close();

    let layers = (0..map.layers)
        .map(|layer| {
            let start = layer as usize * map.rows as usize * map.cols as usize;
            let end = start + map.rows as usize * map.cols as usize;
            map.keycodes[start..end]
                .iter()
                .map(|raw| Keycode::new(*raw).name())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    let file = KeymapFile {
        schema: SCHEMA.to_string(),
        device: KeymapDevice {
            vendor_id: device.vendor_id,
            product_id: device.product_id,
            via_protocol: device.via_protocol,
            firmware_kind: format!("{:?}", device.firmware_kind).to_lowercase(),
            layers: map.layers,
            rows: map.rows,
            cols: map.cols,
        },
        layers,
    };
    let text = serde_json::to_string_pretty(&file)?;

    match out {
        Some(path) => {
            fs::write(&path, format!("{text}\n"))
                .map_err(|error| Error::Io(format!("写入 {} 失败: {error}", path.display())))?;
            println!(
                "已写入 {}（{} 层 × {} 键）",
                path.display(),
                file.device.layers,
                file.device.rows as usize * file.device.cols as usize
            );
        }
        None => println!("{text}"),
    }
    Ok(())
}

fn read_backup(path: &Path) -> Result<KeymapFile> {
    let text = fs::read_to_string(path)
        .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
    let file: KeymapFile = serde_json::from_str(&text)
        .map_err(|error| Error::Profile(format!("备份格式无效: {error}")))?;
    if file.schema != SCHEMA {
        return Err(Error::Profile(format!(
            "备份 schema 是 {}，期望 {SCHEMA}",
            file.schema
        )));
    }
    let expected = file.device.rows as usize * file.device.cols as usize;
    if file.device.rows != MATRIX_ROWS || file.device.cols != MATRIX_COLS {
        return Err(Error::Profile(format!(
            "备份矩阵是 {}×{}，本机为 {MATRIX_ROWS}×{MATRIX_COLS}",
            file.device.rows, file.device.cols
        )));
    }
    for (index, layer) in file.layers.iter().enumerate() {
        if layer.len() != expected {
            return Err(Error::Profile(format!(
                "第 {index} 层有 {} 个键，期望 {expected}",
                layer.len()
            )));
        }
    }
    Ok(file)
}

fn parse_layer(layer: &[String]) -> Result<Vec<Keycode>> {
    layer
        .iter()
        .map(|text| Keycode::parse(text))
        .collect::<Result<Vec<_>>>()
}

fn print_diffs(label: &str, diffs: &[KeyDiff]) {
    println!("{label}：{} 处差异", diffs.len());
    for diff in diffs.iter().take(20) {
        println!(
            "  单元 {:>3}  {:>18} → {}",
            diff.cell,
            diff.expected.name(),
            diff.actual.name()
        );
    }
    if diffs.len() > 20 {
        println!("  …还有 {} 处", diffs.len() - 20);
    }
}

fn apply(path: &Path, only_layer: Option<u8>, dry_run: bool, force: bool) -> Result<()> {
    let backup = read_backup(path)?;
    let connection = connect()?;
    let map = connection.client.read_keymap()?;

    let mut total_written = 0usize;
    for (layer_index, layer) in backup.layers.iter().enumerate() {
        if only_layer.is_some_and(|only| only as usize != layer_index) {
            continue;
        }
        let wanted = parse_layer(layer)?;
        let start = layer_index * map.rows as usize * map.cols as usize;
        let end = start + map.rows as usize * map.cols as usize;
        let current: Vec<Keycode> = map.keycodes[start..end]
            .iter()
            .map(|raw| Keycode::new(*raw))
            .collect();
        let diffs = keymap::diff(&wanted, &current)?;
        if diffs.is_empty() && !force {
            println!("层 {layer_index}：无需改动");
            continue;
        }
        if diffs.is_empty() {
            println!("层 {layer_index}：内容一致，--force 强制重写以验证写路径");
        } else {
            print_diffs(&format!("层 {layer_index}"), &diffs);
        }
        if dry_run {
            continue;
        }

        let readback = connection.client.write_layer(layer_index as u8, wanted)?;
        if readback.is_empty() {
            println!("层 {layer_index}：已写入并读回一致");
            total_written += 1;
        } else {
            print_diffs(&format!("层 {layer_index} 读回不一致"), &readback);
            connection.close();
            return Err(Error::Protocol(format!(
                "层 {layer_index} 写入后读回有 {} 处差异",
                readback.len()
            )));
        }
    }

    connection.close();
    if dry_run {
        println!("dry-run：未写入设备");
    } else {
        println!("完成：写入 {total_written} 层");
    }
    Ok(())
}

fn diff(path: &Path) -> Result<()> {
    let backup = read_backup(path)?;
    let connection = connect()?;
    let map = connection.client.read_keymap()?;
    connection.close();

    let mut mismatched = 0usize;
    for (layer_index, layer) in backup.layers.iter().enumerate() {
        let wanted = parse_layer(layer)?;
        let start = layer_index * map.rows as usize * map.cols as usize;
        let end = start + map.rows as usize * map.cols as usize;
        let current: Vec<Keycode> = map.keycodes[start..end]
            .iter()
            .map(|raw| Keycode::new(*raw))
            .collect();
        let diffs = keymap::diff(&wanted, &current)?;
        if diffs.is_empty() {
            println!("层 {layer_index}：一致");
        } else {
            print_diffs(&format!("层 {layer_index}"), &diffs);
            mismatched += 1;
        }
    }

    if mismatched == 0 {
        println!("全部 {} 层与备份一致", backup.layers.len());
        Ok(())
    } else {
        Err(Error::Profile(format!("{mismatched} 层与备份不一致")))
    }
}

/// 宏备份文件。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MacroFile {
    schema: String,
    device: MacroDevice,
    macros: Vec<MacroEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MacroDevice {
    vendor_id: u16,
    product_id: u16,
    macro_count: u8,
    macro_capacity: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MacroEntry {
    name: String,
    actions: Vec<MacroEntryAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum MacroEntryAction {
    Tap { keycode: String },
    Down { keycode: String },
    Up { keycode: String },
    Delay { ms: u16 },
}

impl MacroEntryAction {
    fn to_action(&self) -> Result<MacroAction> {
        Ok(match self {
            Self::Tap { keycode } => MacroAction::Tap(Keycode::parse(keycode)?),
            Self::Down { keycode } => MacroAction::Down(Keycode::parse(keycode)?),
            Self::Up { keycode } => MacroAction::Up(Keycode::parse(keycode)?),
            Self::Delay { ms } => MacroAction::Delay(*ms),
        })
    }

    fn from_action(action: MacroAction) -> Self {
        match action {
            MacroAction::Tap(key) => Self::Tap {
                keycode: key.name(),
            },
            MacroAction::Down(key) => Self::Down {
                keycode: key.name(),
            },
            MacroAction::Up(key) => Self::Up {
                keycode: key.name(),
            },
            MacroAction::Delay(ms) => Self::Delay { ms },
        }
    }
}

fn macros(command: MacroCommand) -> Result<()> {
    match command {
        MacroCommand::Dump { out, raw } => dump_macros(out, raw),
        MacroCommand::Apply {
            path,
            dry_run,
            force,
        } => apply_macros(&path, dry_run, force),
        MacroCommand::Reset { yes } => reset_macros(yes),
    }
}

fn dump_macros(out: Option<PathBuf>, raw: bool) -> Result<()> {
    let connection = connect()?;
    let handshake = connection.client.probe()?;
    let capacity = handshake.capabilities.macro_capacity;
    let bytes = connection.client.read_macros()?;
    connection.close();

    let set = MacroSet::decode(&bytes)?;
    let used = set.trimmed().encode().len();
    let entries = set
        .macros
        .iter()
        .enumerate()
        .take_while(|(_, actions)| !actions.is_empty() || false)
        .map(|(index, actions)| MacroEntry {
            name: format!("M{index}"),
            actions: actions
                .iter()
                .copied()
                .map(MacroEntryAction::from_action)
                .collect(),
        })
        .collect::<Vec<_>>();

    if raw {
        println!("原始缓冲（{capacity} 字节，前 {used} 字节有效）：");
        for (index, chunk) in bytes.chunks(28).enumerate() {
            let hex = chunk
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ");
            println!("  {:>4}  {hex}", index * 28);
        }
    }

    let file = MacroFile {
        schema: MACRO_SCHEMA.to_string(),
        device: MacroDevice {
            vendor_id: handshake.info.vendor_id,
            product_id: handshake.info.product_id,
            macro_count: handshake.macro_count,
            macro_capacity: capacity,
        },
        macros: entries,
    };
    let text = serde_json::to_string_pretty(&file)?;

    match out {
        Some(path) => {
            fs::write(&path, format!("{text}\n"))
                .map_err(|error| Error::Io(format!("写入 {} 失败: {error}", path.display())))?;
            println!(
                "已写入 {}（{} 条宏，容量 {capacity} 字节，占用 {used}）",
                path.display(),
                file.macros.len()
            );
        }
        None => {
            println!("{text}");
        }
    }
    Ok(())
}

fn read_macro_backup(path: &Path) -> Result<MacroFile> {
    let text = fs::read_to_string(path)
        .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
    let file: MacroFile = serde_json::from_str(&text)
        .map_err(|error| Error::Profile(format!("宏备份格式无效: {error}")))?;
    if file.schema != MACRO_SCHEMA {
        return Err(Error::Profile(format!(
            "宏备份 schema 是 {}，期望 {MACRO_SCHEMA}",
            file.schema
        )));
    }
    Ok(file)
}

fn apply_macros(path: &Path, dry_run: bool, force: bool) -> Result<()> {
    let backup = read_macro_backup(path)?;
    let wanted = backup
        .macros
        .iter()
        .map(|entry| {
            entry
                .actions
                .iter()
                .map(MacroEntryAction::to_action)
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let set = MacroSet::new(wanted);
    let encoded = set.encode();

    let connection = connect()?;
    let handshake = connection.client.probe()?;
    let capacity = handshake.capabilities.macro_capacity;
    if encoded.len() > capacity as usize {
        connection.close();
        return Err(Error::Profile(format!(
            "宏内容 {} 字节超过容量 {capacity}",
            encoded.len()
        )));
    }

    let current = connection.client.read_macros()?;
    // 设备上可能残留其他工具写的格式；解不开时不要阻塞写入，直接覆盖
    let current_set = match MacroSet::decode(&current) {
        Ok(parsed) => parsed,
        Err(error) => {
            println!("警告：设备上的宏无法解析（{error}），本次将直接覆盖");
            MacroSet::default()
        }
    };
    let same = current_set.trimmed() == set.trimmed();

    println!(
        "备份 {} 条宏 / {} 字节；设备 {} 条 / 容量 {capacity} 字节",
        set.macros.len(),
        encoded.len(),
        current_set.trimmed().macros.len()
    );

    if same && !force {
        println!("内容一致，无需写入（--force 可强制重写）");
        connection.close();
        return Ok(());
    }
    if dry_run {
        println!("dry-run：未写入设备");
        connection.close();
        return Ok(());
    }

    let verified = connection.client.write_macros(encoded)?;
    connection.close();
    if verified {
        println!("已写入并读回一致");
        Ok(())
    } else {
        Err(Error::Protocol("宏写入后读回不一致".into()))
    }
}

fn reset_macros(yes: bool) -> Result<()> {
    if !yes {
        return Err(Error::Profile("清空宏不可撤销，确认请加 --yes".into()));
    }
    let connection = connect()?;
    connection.client.probe()?;
    let bytes = connection.client.write_macros(Vec::new())?;
    connection.close();
    if bytes {
        println!("宏缓冲已清空");
        Ok(())
    } else {
        Err(Error::Protocol("清空后读回不为空".into()))
    }
}

fn raw(payload: &str) -> Result<()> {
    let bytes = payload
        .split_whitespace()
        .map(|part| u8::from_str_radix(part.trim_start_matches("0x"), 16))
        .collect::<std::result::Result<Vec<u8>, _>>()
        .map_err(|_| Error::Protocol("载荷不是合法十六进制".into()))?;
    if bytes.is_empty() || bytes.len() > 32 {
        return Err(Error::Protocol("载荷长度需在 1..=32 字节".into()));
    }

    let connection = connect()?;
    connection.client.probe()?;
    let response = connection.client.raw(payload.to_owned(), bytes)?;
    connection.close();

    let hex = response
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    println!("{hex}");
    Ok(())
}

fn light(action: LightAction) -> Result<()> {
    match action {
        LightAction::Status => {
            let connection = connect()?;
            connection.client.probe()?;
            let state = connection.client.read_lighting()?;
            connection.close();
            println!("效果编号  {}", state.effect);
            println!("亮度      {}", state.brightness);
            println!("速度      {}", state.speed);
            println!("颜色      H={} S={}", state.color.h, state.color.s);
            Ok(())
        }
        LightAction::Set {
            effect,
            brightness,
            speed,
            hue,
            sat,
            save,
        } => {
            let connection = connect()?;
            connection.client.probe()?;
            let current = connection.client.read_lighting()?;
            let wanted = LightingState {
                effect: effect.unwrap_or(current.effect),
                brightness: brightness.unwrap_or(current.brightness),
                speed: speed.unwrap_or(current.speed),
                color: HsColor::new(
                    hue.unwrap_or(current.color.h),
                    sat.unwrap_or(current.color.s),
                ),
            };
            let readback = connection.client.write_lighting(wanted, save)?;
            connection.close();
            println!(
                "已写入{}：效果 {} / 亮度 {} / 速度 {} / H{} S{}",
                if save { "并保存" } else { "（未保存）" },
                readback.effect,
                readback.brightness,
                readback.speed,
                readback.color.h,
                readback.color.s
            );
            Ok(())
        }
        LightAction::Arrow { action } => {
            let pulse = match action {
                ArrowAction::Mode => ArrowLightAction::Mode,
                ArrowAction::Brightness => ArrowLightAction::Brightness,
            };
            let connection = connect()?;
            let handshake = connection.client.probe()?;
            if !handshake.capabilities.supports_arrow_light {
                return Err(Error::Protocol(format!(
                    "当前固件 {} 不支持 0x2C（需要 69.0.3 起）；先在改键页把 RL1_MOD / RL1_VAI 分到顺手键",
                    handshake.info.firmware_version.as_deref().unwrap_or("未知")
                )));
            }
            connection.client.pulse_arrow_light(pulse)?;
            connection.close();
            println!(
                "已发送方向键装饰灯脉冲：{}（{} ms）",
                pulse.label(),
                match pulse {
                    ArrowLightAction::Mode => 50,
                    ArrowLightAction::Brightness => 100,
                }
            );
            Ok(())
        }
    }
}

fn sleep(action: SleepAction) -> Result<()> {
    match action {
        SleepAction::Get => {
            let connection = connect()?;
            connection.client.probe()?;
            let minutes = connection.client.read_sleep()?;
            connection.close();
            println!("休眠时间  {minutes} 分钟");
            Ok(())
        }
        SleepAction::Set { minutes, save } => {
            let connection = connect()?;
            connection.client.probe()?;
            connection.client.write_sleep(minutes)?;
            let readback = connection.client.read_sleep()?;
            connection.close();
            if readback == minutes {
                println!(
                    "已写入{}：休眠 {minutes} 分钟",
                    if save {
                        "（保存未实现，见 M3 备注）"
                    } else {
                        ""
                    }
                );
                Ok(())
            } else {
                Err(Error::Protocol(format!(
                    "休眠读回 {readback}，写入 {minutes}"
                )))
            }
        }
    }
}

fn rgb(action: RgbAction) -> Result<()> {
    match action {
        RgbAction::Dump {
            record,
            out,
            non_black,
        } => {
            let connection = connect()?;
            connection.client.probe()?;
            let cells = connection.client.read_rgb_record(record)?;
            connection.close();

            let payload = serde_json::json!({
                "schema": "nut108.rgb/1",
                "record": record,
                "cells": cells
                    .iter()
                    .enumerate()
                    .filter(|(_, color)| !non_black || **color != HsColor::BLACK)
                    .map(|(index, color)| serde_json::json!({
                        "cell": index,
                        "h": color.h,
                        "s": color.s,
                    }))
                    .collect::<Vec<_>>(),
            });
            let text = serde_json::to_string_pretty(&payload)?;
            match out {
                Some(path) => {
                    fs::write(&path, format!("{text}\n")).map_err(|error| {
                        Error::Io(format!("写入 {} 失败: {error}", path.display()))
                    })?;
                    println!("已写入 {}", path.display());
                }
                None => println!("{text}"),
            }
            Ok(())
        }
        RgbAction::Fill { hue, sat, save } => {
            let connection = connect()?;
            connection.client.probe()?;
            let record = nut108_core::rgb::WRITABLE_RECORD;
            let mismatched =
                connection
                    .client
                    .fill_rgb_record(record, HsColor::new(hue, sat), save)?;
            connection.close();
            println!(
                "记录 {record} 已写入 147 格{}；读回不一致 {mismatched} 格",
                if save { "并保存" } else { "（未保存）" }
            );
            if mismatched == 0 {
                Ok(())
            } else {
                Err(Error::Protocol(format!("{mismatched} 格读回不一致")))
            }
        }
        RgbAction::Set {
            record,
            row,
            col,
            hue,
            sat,
            save,
        } => {
            let connection = connect()?;
            connection.client.probe()?;
            let readback =
                connection
                    .client
                    .write_rgb_cell(record, row, col, HsColor::new(hue, sat), save)?;
            connection.close();
            println!(
                "已写入{}：记录 {record} ({row},{col}) H={} S={}（读回一致）",
                if save { "并保存" } else { "（未保存）" },
                readback.h,
                readback.s
            );
            Ok(())
        }
    }
}

fn profile(command: ProfileAction, portable: bool) -> Result<()> {
    let store = profile_store(portable)?;
    match command {
        ProfileAction::List { json } => {
            let listing = store.list()?;
            for broken in &listing.broken {
                eprintln!(
                    "警告：{} 无法解析（{}），已隔离到 {}",
                    broken.path.display(),
                    broken.reason,
                    broken.quarantined.as_ref().map_or_else(
                        || "（改名失败）".to_string(),
                        |path| path.display().to_string()
                    )
                );
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&listing.profiles)?);
                return Ok(());
            }
            if listing.profiles.is_empty() {
                println!(
                    "还没有方案。用 `nut108 profile save <名字>` 把设备当前状态保存为第一个方案。"
                );
                return Ok(());
            }
            println!(
                "{:<20}  {:<18}  {:<10}  {:<22}  内容",
                "ID", "名称", "来源", "更新时间"
            );
            for profile in &listing.profiles {
                println!(
                    "{:<20}  {:<18}  {:<10}  {:<22}  {}",
                    profile.id,
                    profile.name,
                    source_label(profile.source),
                    profile.updated_at,
                    if profile.partial {
                        "仅键位"
                    } else {
                        "完整"
                    }
                );
            }
            println!(
                "\n共 {} 个（上限 {}）；目录 {}",
                listing.profiles.len(),
                nut108_runtime::profile_store::MAX_PROFILES,
                store.root().display()
            );
            Ok(())
        }
        ProfileAction::Show { id, json } => {
            let profile = resolve_profile(&store, &id)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&profile)?);
            } else {
                print_profile(&profile);
            }
            Ok(())
        }
        ProfileAction::Save { name } => {
            let connection = connect()?;
            let mut profile = capture_profile(&connection.client, &name)?;
            connection.close();
            store.save(&mut profile)?;
            println!(
                "已保存方案「{}」（{}）：{} 层键位 / 宏 {} / 灯效 / RGB 147 格 / 休眠 {} 分钟",
                profile.name,
                profile.id,
                profile.keymap.as_ref().map_or(0, Vec::len),
                profile
                    .macros
                    .as_ref()
                    .map_or_else(|| "—".to_string(), macro_summary),
                profile.sleep_minutes.unwrap_or(0)
            );
            Ok(())
        }
        ProfileAction::Apply { id, dry_run } => {
            let profile = resolve_profile(&store, &id)?;
            apply_profile_file(&profile, dry_run, portable)
        }
        ProfileAction::Rename { id, name } => {
            let profile = resolve_profile(&store, &id)?;
            let renamed = store.rename(&profile.id, &name)?;
            println!("已重命名：{} → {}", profile.name, renamed.name);
            Ok(())
        }
        ProfileAction::Copy { id, name } => {
            let profile = resolve_profile(&store, &id)?;
            let copy = store.duplicate(&profile.id, &name)?;
            println!("已复制为「{}」（{}）", copy.name, copy.id);
            Ok(())
        }
        ProfileAction::Delete { id, yes } => {
            if !yes {
                return Err(Error::Profile("删除方案不可撤销，确认请加 --yes".into()));
            }
            let profile = resolve_profile(&store, &id)?;
            store.delete(&profile.id)?;
            println!("已删除方案「{}」（{}）", profile.name, profile.id);
            Ok(())
        }
        ProfileAction::Export { id, path } => {
            let profile = resolve_profile(&store, &id)?;
            store.export_to(&profile.id, &path)?;
            println!("已导出「{}」到 {}", profile.name, path.display());
            Ok(())
        }
        ProfileAction::Import { path } => {
            let outcome = store.import_file(&path)?;
            for warning in &outcome.warnings {
                eprintln!("警告：{warning}");
            }
            println!(
                "已导入「{}」（{}，{}）",
                outcome.profile.name,
                outcome.profile.id,
                if outcome.degraded {
                    "仅键位"
                } else {
                    "完整"
                }
            );
            Ok(())
        }
        ProfileAction::Restore { path, dry_run } => {
            let text = fs::read_to_string(&path)
                .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
            let profile: Profile = serde_json::from_str(&text)
                .map_err(|error| Error::Profile(format!("方案文件无效: {error}")))?;
            if profile.format != nut108_runtime::profile_store::PROFILE_FORMAT {
                return Err(Error::Profile(format!(
                    "不是 nut108.profile（format={}）",
                    profile.format
                )));
            }
            if !profile.has_payload() {
                return Err(Error::Profile("方案不含任何可应用的内容".into()));
            }
            println!("恢复自 {}（原名「{}」）", path.display(), profile.name);
            apply_profile_file(&profile, dry_run, portable)
        }
        ProfileAction::Backups => {
            let dir = backup_dir(portable)?;
            let mut entries = fs::read_dir(&dir)
                .map_err(|error| Error::Io(format!("读取备份目录失败: {error}")))?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
                .collect::<Vec<_>>();
            entries.sort();
            if entries.is_empty() {
                println!("备份目录为空：{}", dir.display());
                return Ok(());
            }
            println!("应用前自动备份（{}）：", dir.display());
            for path in entries {
                println!("  {}", path.display());
            }
            println!("\n恢复：nut108 profile restore <文件>");
            Ok(())
        }
    }
}

fn source_label(source: nut108_runtime::profile_store::ProfileSource) -> &'static str {
    use nut108_runtime::profile_store::ProfileSource;
    match source {
        ProfileSource::Capture => "设备保存",
        ProfileSource::Import => "自有导入",
        ProfileSource::OfficialImport => "官方导入",
        ProfileSource::Duplicate => "副本",
    }
}

fn profile_store(portable: bool) -> Result<ProfileStore> {
    if portable {
        let program_dir = program_dir()?;
        ProfileStore::open_portable(&program_dir)
    } else {
        Ok(ProfileStore::open_default())
    }
}

fn program_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()
        .map_err(|error| Error::Io(format!("取可执行文件路径失败: {error}")))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::Io("可执行文件没有父目录".into()))
}

fn backup_dir(portable: bool) -> Result<PathBuf> {
    let base = if portable { program_dir()? } else { data_dir() };
    let dir = base.join("backups");
    fs::create_dir_all(&dir).map_err(|error| Error::Io(format!("创建备份目录失败: {error}")))?;
    Ok(dir)
}

fn resolve_profile(store: &ProfileStore, key: &str) -> Result<Profile> {
    if let Ok(profile) = store.load(key) {
        return Ok(profile);
    }
    let listing = store.list()?;
    let matches = listing
        .profiles
        .iter()
        .filter(|profile| profile.name == key)
        .collect::<Vec<_>>();
    match matches.len() {
        1 => store.load(&matches[0].id),
        0 => Err(Error::Profile(format!(
            "找不到方案 {key}（既不是 id，也不是任何方案名）"
        ))),
        count => Err(Error::Profile(format!(
            "名称 {key} 对应 {count} 个方案，请改用 id"
        ))),
    }
}

fn print_profile(profile: &Profile) {
    println!("名称        {}", profile.name);
    println!("ID          {}", profile.id);
    println!("来源        {}", source_label(profile.source));
    println!(
        "设备        {:04X}:{:04X}  {}×{} / {} 层 / {:?}",
        profile.device.vendor_id,
        profile.device.product_id,
        profile.device.rows,
        profile.device.cols,
        profile.device.layers,
        profile.device.firmware_kind
    );
    println!("创建        {}", profile.created_at);
    println!("修改        {}", profile.updated_at);
    match &profile.keymap {
        Some(layers) => println!(
            "键位        {} 层 × {}",
            layers.len(),
            layers.first().map_or(0, Vec::len)
        ),
        None => println!("键位        —"),
    }
    if let Some(macros) = &profile.macros {
        println!("宏          {}", macro_summary(macros));
    } else {
        println!("宏          —");
    }
    match profile.lighting {
        Some(state) => println!(
            "灯效        效果 {} / 亮度 {} / 速度 {} / H{} S{}",
            state.effect, state.brightness, state.speed, state.color.h, state.color.s
        ),
        None => println!("灯效        —"),
    }
    match &profile.rgb {
        Some(cells) => println!("RGB         {} 格（记录 0）", cells.len()),
        None => println!("RGB         —"),
    }
    match profile.sleep_minutes {
        Some(minutes) => println!("休眠        {minutes} 分钟"),
        None => println!("休眠        —"),
    }
}

fn print_plan(plan: &ApplyPlan) {
    if let Some(layers) = &plan.keymap {
        println!(
            "键位        {} 层 × {}（只写方案包含的层）",
            layers.len(),
            layers.first().map_or(0, Vec::len)
        );
    }
    if let Some(macros) = &plan.macros {
        println!("宏          {}", macro_summary(macros));
    }
    if let Some(state) = plan.lighting {
        println!(
            "灯效        效果 {} / 亮度 {} / 速度 {} / H{} S{}",
            state.effect, state.brightness, state.speed, state.color.h, state.color.s
        );
    }
    if let Some(cells) = &plan.rgb {
        println!("RGB         {} 格（记录 0）", cells.len());
    }
    if let Some(minutes) = plan.sleep_minutes {
        println!("休眠        {minutes} 分钟");
    }
    let stages = plan
        .stages()
        .iter()
        .map(|stage| stage.label())
        .collect::<Vec<_>>()
        .join(" → ");
    println!("阶段        {stages}");
}

/// 宏缓冲的一句话摘要：有效字节数（去掉容量补零）/ 容量 / 非空宏条数。
fn macro_summary(macros: &MacroBuffer) -> String {
    match MacroSet::decode(&macros.bytes) {
        Ok(set) => {
            let used = set.trimmed().encode().len();
            let non_empty = set
                .macros
                .iter()
                .filter(|actions| !actions.is_empty())
                .count();
            format!(
                "有效 {used} 字节 / 容量 {} / {non_empty} 条非空",
                macros.capacity
            )
        }
        Err(_) => format!(
            "原始 {} 字节 / 容量 {}（无法解析，将按原样写回）",
            macros.bytes.len(),
            macros.capacity
        ),
    }
}

/// 应用一份方案：校验作用域 → 自动备份 → 单事务逐阶段写入。
fn apply_profile_file(profile: &Profile, dry_run: bool, portable: bool) -> Result<()> {
    let connection = connect()?;
    let handshake = connection.client.probe()?;
    let target = DeviceScope::from_device(&handshake.info, &handshake.capabilities);
    if let Err(error) = profile.ensure_compatible(&target) {
        connection.close();
        return Err(error);
    }
    let plan = ApplyPlan::from_profile(profile);
    if plan.stages().is_empty() {
        connection.close();
        return Err(Error::Profile("方案不含任何可应用的内容".into()));
    }

    if dry_run {
        print_plan(&plan);
        connection.close();
        println!("dry-run：未写入设备");
        return Ok(());
    }

    let backup = capture_profile(&connection.client, "pre-apply")?;
    let backup_path = write_backup(&backup, portable)?;
    println!("当前状态已备份：{}", backup_path.display());

    let (progress_tx, progress_rx) = channel::<nut108_runtime::apply::ApplyProgress>();
    let printer = thread::spawn(move || {
        while let Ok(progress) = progress_rx.recv() {
            let detail = progress
                .detail
                .as_deref()
                .map_or_else(String::new, |detail| format!("（{detail}）"));
            let mark = match progress.status {
                StageStatus::Started => "…",
                StageStatus::Finished => "✓",
                StageStatus::Failed => "✗",
            };
            eprintln!("{mark} {}{detail}", progress.stage.label());
        }
    });
    let result = connection.client.apply_profile(plan, progress_tx);
    let _ = printer.join();
    let report = result?;
    connection.close();

    for stage in &report.stages {
        println!(
            "{}  {}{}",
            if stage.ok { "✓" } else { "✗" },
            stage.stage.label(),
            stage
                .detail
                .as_deref()
                .map_or_else(String::new, |detail| format!("：{detail}"))
        );
    }
    if report.complete {
        println!("完成：全部阶段读回一致");
        return Ok(());
    }

    let failed = report
        .failed_stage
        .map_or("未知", nut108_runtime::apply::WriteStage::label);
    Err(Error::Profile(format!(
        "应用在「{failed}」阶段失败；已写阶段保留，不自动回滚。\n恢复到应用前状态：nut108 profile restore {}",
        backup_path.display()
    )))
}

fn write_backup(profile: &Profile, portable: bool) -> Result<PathBuf> {
    let dir = backup_dir(portable)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let path = dir.join(format!("pre-apply-{stamp}.json"));
    let text = serde_json::to_string_pretty(profile)?;
    fs::write(&path, text).map_err(|error| Error::Io(format!("写入备份失败: {error}")))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keymap_apply(dry_run: bool) -> Command {
        Command::Keymap {
            action: KeymapAction::Apply {
                path: PathBuf::from("keymap.json"),
                layer: None,
                dry_run,
                force: false,
            },
        }
    }

    fn macro_apply(dry_run: bool) -> Command {
        Command::Macro {
            action: MacroCommand::Apply {
                path: PathBuf::from("macros.json"),
                dry_run,
                force: false,
            },
        }
    }

    #[test]
    fn webhid_warning_only_for_potential_writes() {
        let light_set = Command::Light {
            action: LightAction::Set {
                effect: None,
                brightness: None,
                speed: None,
                hue: None,
                sat: None,
                save: false,
            },
        };
        let sleep_set = Command::Sleep {
            action: SleepAction::Set {
                minutes: 7,
                save: false,
            },
        };
        let rgb_set = Command::Rgb {
            action: RgbAction::Set {
                record: nut108_core::rgb::WRITABLE_RECORD,
                row: 0,
                col: 0,
                hue: 0,
                sat: 0,
                save: false,
            },
        };

        let cases = [
            (Command::Probe { json: false }, false),
            (
                Command::Raw {
                    payload: "08 00 01".into(),
                },
                true,
            ),
            (
                Command::Watch {
                    interval_ms: 500,
                    heartbeat_ms: 2000,
                },
                false,
            ),
            (
                Command::Profile {
                    action: ProfileAction::List { json: false },
                },
                false,
            ),
            (
                Command::Profile {
                    action: ProfileAction::Apply {
                        id: "p-1".into(),
                        dry_run: false,
                    },
                },
                true,
            ),
            (
                Command::Profile {
                    action: ProfileAction::Apply {
                        id: "p-1".into(),
                        dry_run: true,
                    },
                },
                false,
            ),
            (
                Command::Profile {
                    action: ProfileAction::Save {
                        name: "日常".into(),
                    },
                },
                false,
            ),
            (
                Command::Keymap {
                    action: KeymapAction::Dump { out: None },
                },
                false,
            ),
            (
                Command::Keymap {
                    action: KeymapAction::Diff {
                        path: PathBuf::from("keymap.json"),
                    },
                },
                false,
            ),
            (keymap_apply(true), false),
            (keymap_apply(false), true),
            (
                Command::Macro {
                    action: MacroCommand::Dump {
                        out: None,
                        raw: false,
                    },
                },
                false,
            ),
            (macro_apply(true), false),
            (macro_apply(false), true),
            (
                Command::Macro {
                    action: MacroCommand::Reset { yes: false },
                },
                false,
            ),
            (
                Command::Macro {
                    action: MacroCommand::Reset { yes: true },
                },
                true,
            ),
            (
                Command::Light {
                    action: LightAction::Status,
                },
                false,
            ),
            (light_set, true),
            (
                Command::Sleep {
                    action: SleepAction::Get,
                },
                false,
            ),
            (sleep_set, true),
            (
                Command::Rgb {
                    action: RgbAction::Dump {
                        record: 0,
                        out: None,
                        non_black: false,
                    },
                },
                false,
            ),
            (rgb_set, true),
            (
                Command::Rgb {
                    action: RgbAction::Fill {
                        hue: 0,
                        sat: 0,
                        save: true,
                    },
                },
                true,
            ),
            (
                Command::Dfu {
                    action: dfu::DfuAction::Backup {
                        out: None,
                        size: None,
                    },
                },
                false,
            ),
            (
                Command::Dfu {
                    action: dfu::DfuAction::Flash {
                        file: PathBuf::from("fw.bin"),
                        sha256: None,
                        no_verify: false,
                        no_reset: false,
                        yes: true,
                    },
                },
                false,
            ),
            (
                Command::Dfu {
                    action: dfu::DfuAction::Keyboot,
                },
                true,
            ),
        ];

        for (command, expected) in cases {
            assert_eq!(webhid_warning(&command).is_some(), expected, "{command:?}");
        }
    }

    #[test]
    fn warning_text_spells_out_the_overwrite_risk() {
        let raw = Command::Raw {
            payload: "08 00 01".into(),
        };
        let raw_warning = webhid_warning(&raw).expect("raw 必须提示");
        assert!(raw_warning.contains("raw"), "{raw_warning}");
        assert!(raw_warning.contains("互相覆盖"), "{raw_warning}");

        let write_warning = webhid_warning(&keymap_apply(false)).expect("写命令必须提示");
        assert!(write_warning.contains("互相覆盖"), "{write_warning}");
        assert!(write_warning.contains("WebHID"), "{write_warning}");
    }
}
