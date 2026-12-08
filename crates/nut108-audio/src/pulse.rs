//! Linux 系统输出回环：`parec`（PulseAudio / PipeWire 的 pulse 兼容层）后端。
//!
//! 为什么不是 `cpal`：Linux 没有 WASAPI loopback 那种「抓渲染端点」的能力，
//! `cpal` 只能开输入设备，抓不到"系统正在放什么"，律动会直接做没。
//! 唯一稳的路子是让音频服务自己把某个 **monitor source** 交出来：
//!
//! ```text
//! parec -d <sink>.monitor --format=float32le --rate=48000 --channels=2 --latency-msec=20 --raw
//! ```
//!
//! 接口面刻意与 `wasapi::WasapiLoopback` **同名同形**（`open` /
//! `list_render_devices` / `default_render_device_id` / `Capture` 四个方法），
//! 这样 `service/rhythm.rs` 里只需要换一个类型别名，采集循环一行都不用改。
//!
//! 与 Windows 的差异，写在这里免得后来人猜：
//!
//! - **`parec` 会持续吐静音**，所以"静音时不产包"在 Linux 上不成立：一直有数据，
//!   只是分析结果是全黑。判"没声音"要看 21 段电平，不要看字节数。
//! - **默认源每 500 ms 在 `rhythm.rs` 里比对一次**，切换输出时靠重开子进程实现；
//!   `Drop` 必须 `kill` + `wait`，否则退出后留下僵尸 `parec`（`pgrep parec` 能查到）。
//! - `pactl` / `parec` 属于 **pulseaudio-utils** 包，在纯 PipeWire 的 Fedora 上
//!   默认不装。这类错误单独给文案，不能和"没有 monitor 源"混在一起。

use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::engine::Capture;
use crate::{AudioError, Result};

/// 采集格式：与 `SAMPLE_RATE` 对齐，交给 `Processor` 时不需要重采样。
const PULSE_RATE: u32 = 48_000;
/// 采集声道数。monitor source 的格式跟随 sink，统一请求 2 声道最稳。
const PULSE_CHANNELS: u16 = 2;
/// 一次 `read_block` 读 20 ms（960 帧 @ 48 kHz）。
const CHUNK_FRAMES: usize = 960;
/// 交给 `parec` 的延迟预算。太小会频繁欠载，太大会让灯效落后于声音。
const LATENCY_MS: u32 = 20;
/// monitor source 的后缀。
const MONITOR_SUFFIX: &str = ".monitor";

/// 律动页设备下拉项；`id` 是 PulseAudio 源名，`name` 是去掉 `.monitor` 的显示名。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    /// 显示名，也是传给 [`PulseLoopback::open`] 的精确匹配值。
    ///
    /// 注意：这里故意与 `id` 分开——Windows 侧 `name` 是端点友好名、`id` 是端点 ID；
    /// Linux 没有"友好名"这个概念（`pactl list sources` 的 Description 常为空且随版本变），
    /// 所以两者都取源名，`name` 去掉 `.monitor` 后缀只为好看。
    pub name: String,
    /// 回环源名（`<sink>.monitor`），用于判断是否跟随系统默认输出。
    pub id: String,
    /// 当前是否为默认输出的回环源。
    pub is_default: bool,
}

/// 用 `parec` 子进程抓系统输出的回环采集。
pub struct PulseLoopback {
    child: Child,
    stdout: ChildStdout,
    /// 回环源名，例如 `alsa_output.pci-0000_05_00.6.HiFi__Speaker__sink.monitor`。
    source: String,
    /// 每次 `read_block` 目标字节数（含不满一帧时的余量处理）。
    chunk_bytes: usize,
    buffer: Vec<u8>,
}

impl std::fmt::Debug for PulseLoopback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PulseLoopback")
            .field("source", &self.source)
            .field("sample_rate", &PULSE_RATE)
            .field("channels", &PULSE_CHANNELS)
            .field("pid", &self.child.id())
            .finish_non_exhaustive()
    }
}

impl PulseLoopback {
    /// 打开默认输出的回环源，或按源名（`id`）精确匹配一个。
    ///
    /// # Errors
    ///
    /// - 没装 `pactl` / `parec`（纯 PipeWire 的 Fedora 常见）→ 文案指向包名；
    /// - 音频服务没有 monitor 源（或默认输出不存在）→ 文案说"未提供回环源"；
    /// - `parec` 起来后立刻退出（源名不对 / 服务拒连）→ 带上它的 stderr。
    pub fn open(device_name: Option<&str>) -> Result<Self> {
        let source = match device_name {
            Some(name) => name.to_owned(),
            None => default_render_device_id()?,
        };

        let mut child = Command::new("parec")
            .args(parec_args(&source))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => AudioError::Capture(
                    "未安装 pulseaudio-utils（纯 PipeWire 环境需手动装：\
                     sudo apt install pulseaudio-utils）"
                        .into(),
                ),
                _ => AudioError::Capture(format!("启动 parec 失败: {error}")),
            })?;

        // parec 对错误的源名是"先 exit 再报错"，spawn 本身会成功。
        // 这里等 60 ms 拿它的退出码，否则错误要拖到第一次 read 才暴露成"没数据"。
        std::thread::sleep(Duration::from_millis(60));
        if let Ok(Some(status)) = child.try_wait() {
            let mut reason = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = stderr.read_to_string(&mut reason);
            }
            let reason = reason.trim();
            return Err(AudioError::Capture(if reason.is_empty() {
                format!("parec 启动后立即退出（{status}）：回环源 {source} 不可用")
            } else {
                format!("parec 启动后立即退出（{status}）：{reason}")
            }));
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AudioError::Capture("parec 没有标准输出".into()))?;

        Ok(Self {
            child,
            stdout,
            source,
            chunk_bytes: CHUNK_FRAMES * usize::from(PULSE_CHANNELS) * 4,
            buffer: Vec::new(),
        })
    }

    /// 当前采集的回环源名。切了默认输出后它会与 `default_render_device_id()` 不同。
    #[must_use]
    pub fn device_id(&self) -> &str {
        &self.source
    }

    /// 与 Windows 侧 `WasapiLoopback::default_render_device_id()` 同名同形的静态入口。
    ///
    /// 存在的唯一理由是让 `rhythm.rs` 的"跟随默认输出"分支保持一行不改——
    /// 那边写的是 `Backend::default_render_device_id()`，两个后端必须都能应答。
    pub fn default_render_device_id() -> Result<String> {
        crate::pulse::default_render_device_id()
    }

    /// 枚举可选的输出回环设备；默认输出排第一并打标。
    ///
    /// # Errors
    ///
    /// `pactl` 不存在，或音频服务里一个 monitor 源都没有。
    pub fn list_render_devices() -> Result<Vec<AudioDeviceInfo>> {
        let out = run_pactl(&["list", "short", "sources"])?;
        let mut sources = parse_monitor_sources(&out);
        if sources.is_empty() {
            return Err(AudioError::Capture(
                "当前音频服务未提供回环源（PulseAudio / PipeWire 的 monitor source）".into(),
            ));
        }
        let default = default_render_device_id().ok();
        let mut devices: Vec<AudioDeviceInfo> = sources
            .drain(..)
            .map(|id| AudioDeviceInfo {
                name: display_name(&id),
                is_default: default.as_deref() == Some(id.as_str()),
                id,
            })
            .collect();
        devices.sort_by(|left, right| {
            right
                .is_default
                .cmp(&left.is_default)
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(devices)
    }
}

impl Capture for PulseLoopback {
    fn sample_rate(&self) -> u32 {
        PULSE_RATE
    }

    fn channels(&self) -> u16 {
        PULSE_CHANNELS
    }

    fn description(&self) -> String {
        format!(
            "{}（{PULSE_RATE} Hz / {PULSE_CHANNELS} ch）",
            display_name(&self.source)
        )
    }

    fn read_block(&mut self) -> Result<Vec<f32>> {
        self.buffer.clear();
        self.buffer.resize(self.chunk_bytes, 0);

        // 管道读会返回"有多少给多少"，凑够一个 chunk 再交给分析器，
        // 这样每次调用的样本数恒定，fps 统计不会抖。
        let mut filled = 0;
        while filled < self.chunk_bytes {
            match self.stdout.read(&mut self.buffer[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    return Err(AudioError::Capture(format!("读取 parec 输出失败: {error}")));
                }
            }
        }

        if filled == 0 {
            return Err(AudioError::Capture(
                "parec 已退出：音频服务断开或回环源被移除".into(),
            ));
        }

        // 万一半帧结尾（正常不会），丢掉末尾不足 4 字节的残缺样本
        let usable = filled - filled % 4;
        self.buffer.truncate(usable);
        Ok(self
            .buffer
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect())
    }
}

impl Drop for PulseLoopback {
    fn drop(&mut self) {
        // 不 kill 就会留下僵尸 parec：它的 stdout 管道仍被父进程持有，
        // 音频服务会继续往这个流里写，退出后 `pgrep parec` 能看到残留。
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 当前系统默认输出的回环源名。
///
/// # Errors
///
/// `pactl` 不存在、服务不可连，或 `pactl info` 里没有 `Default Sink`（没有输出设备）。
pub fn default_render_device_id() -> Result<String> {
    let out = run_pactl(&["info"])?;
    let sink = parse_default_sink(&out).ok_or_else(|| {
        AudioError::Capture("没有默认输出设备（pactl info 里没有 Default Sink）".into())
    })?;
    Ok(format!("{sink}{MONITOR_SUFFIX}"))
}

/// `parec` 的参数表。抽出来是为了能在测试里断言参数不被悄悄改坏。
fn parec_args(source: &str) -> Vec<String> {
    vec![
        format!("--device={source}"),
        "--format=float32le".to_owned(),
        format!("--rate={PULSE_RATE}"),
        format!("--channels={PULSE_CHANNELS}"),
        format!("--latency-msec={LATENCY_MS}"),
        // 必须 --raw：不加的话 stdout 开头会带一个 WAV 头，前 44 字节会被当样本
        "--raw".to_owned(),
    ]
}

/// 跑一条 `pactl` 并把 stdout 读成字符串。
fn run_pactl(args: &[&str]) -> Result<String> {
    let output = Command::new("pactl")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => AudioError::Capture(
                "未安装 pulseaudio-utils（纯 PipeWire 环境需手动装：\
                 sudo apt install pulseaudio-utils）"
                    .into(),
            ),
            _ => AudioError::Capture(format!("执行 pactl 失败: {error}")),
        })?;

    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(AudioError::Capture(format!(
            "pactl {} 失败：{}",
            args.join(" "),
            reason.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// 从 `pactl list short sources` 的输出里挑出 monitor 源。
///
/// 每行是 `index<TAB>name<TAB>driver<TAB>spec<TAB>state`，只取第 2 列。
fn parse_monitor_sources(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split('\t').nth(1))
        .filter(|name| name.ends_with(MONITOR_SUFFIX))
        .map(str::to_owned)
        .collect()
}

/// 从 `pactl info` 的输出里取 `Default Sink: xxx`（注意冒号后有一个空格）。
fn parse_default_sink(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("Default Sink:"))
        .map(str::trim)
        .filter(|sink| !sink.is_empty())
        .map(str::to_owned)
}

/// 显示名：去掉 `.monitor` 后缀，其余保持原样（源名本身已经能看懂）。
fn display_name(source: &str) -> String {
    source
        .strip_suffix(MONITOR_SUFFIX)
        .unwrap_or(source)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT_SOURCES: &str = "\
56\talsa_output.pci-0000_05_00.6.HiFi__Speaker__sink.monitor\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED
57\talsa_input.pci-0000_05_00.6.HiFi__Mic2__source\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED
58\talsa_output.usb-Focusrite.monitor\tPipeWire\ts32le 2ch 48000Hz\tRUNNING
";

    #[test]
    fn monitor_sources_are_picked_by_suffix() {
        let sources = parse_monitor_sources(SHORT_SOURCES);
        assert_eq!(sources.len(), 2, "麦克风源不该被当成回环源：{sources:?}");
        assert!(sources[0].ends_with(".monitor"));
        assert!(sources.iter().all(|s| s.contains(".monitor")));
    }

    #[test]
    fn default_sink_is_read_from_info_block() {
        let info = "Server Name: PulseAudio (on PipeWire 1.6.11)\n\
                    Default Sink: alsa_output.pci-0000_05_00.6.HiFi__Speaker__sink\n\
                    Default Source: alsa_input.pci-0000_05_00.6.HiFi__Mic2__source\n";
        assert_eq!(
            parse_default_sink(info).as_deref(),
            Some("alsa_output.pci-0000_05_00.6.HiFi__Speaker__sink")
        );
        assert_eq!(parse_default_sink("Server Name: x\n"), None);
    }

    #[test]
    fn display_name_drops_only_the_monitor_suffix() {
        assert_eq!(
            display_name("alsa_output.usb-Focusrite.monitor"),
            "alsa_output.usb-Focusrite"
        );
        assert_eq!(display_name("plain"), "plain");
    }

    #[test]
    fn parec_args_keep_raw_and_float32() {
        let args = parec_args("sink.monitor");
        assert_eq!(args[0], "--device=sink.monitor");
        assert!(args.contains(&"--format=float32le".to_string()));
        assert!(args.contains(&format!("--rate={PULSE_RATE}")));
        // 少了 --raw 会在流首塞 44 字节 WAV 头，分析结果直接歪掉
        assert!(args.contains(&"--raw".to_string()));
    }

    /// 真机冒烟：需要能连上音频服务。`cargo test -p nut108-audio -- --ignored`
    #[test]
    #[ignore = "需要本机 PulseAudio/PipeWire 与默认输出设备"]
    fn live_capture_returns_samples() {
        let mut capture = PulseLoopback::open(None).expect("打开默认回环源");
        assert_eq!(capture.sample_rate(), PULSE_RATE);
        let block = capture.read_block().expect("读到一块样本");
        assert_eq!(
            block.len(),
            CHUNK_FRAMES * usize::from(PULSE_CHANNELS),
            "一个 chunk 的样本数应当恒定"
        );
    }
}
