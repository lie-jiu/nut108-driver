//! `nut108` 命令行：设备诊断与键位备份/恢复。
//!
//! 这里只做「读设备 → 打印/落盘」和「读文件 → 写设备 → 读回比对」；
//! 协议、状态机、租约都在 `nut108-runtime`，不在这里重复实现。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keymap::{self, KeyDiff};
use nut108_core::protocol::{MATRIX_COLS, MATRIX_ROWS};
use nut108_runtime::connect::connect;

const SCHEMA: &str = "nut108.keymap/1";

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
    /// 宏（M2 后续）
    Macro {
        #[command(subcommand)]
        action: MacroAction,
    },
    /// 灯效与逐键 RGB（M3）
    Light,
    /// 休眠时间（M3）
    Sleep,
    /// 配置方案（M4）
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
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
enum MacroAction {
    /// 导出宏缓冲（M2）
    Dump,
    /// 写入宏缓冲（M2）
    Apply {
        /// 宏 JSON
        path: String,
    },
}

#[derive(Debug, Subcommand)]
enum ProfileAction {
    /// 列出配置方案（M4）
    List,
    /// 应用某个方案（M4）
    Apply {
        /// 方案名或序号
        name: String,
    },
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
    if cli.portable {
        eprintln!("提示：--portable 尚未接入 ProfileStore（M4）");
    }
    let _ = cli.verbose;

    match run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("错误：{error}");
            ExitCode::from(1)
        }
    }
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Probe { json } => probe(json),
        Command::Keymap { action } => keymap(action),
        Command::Macro { .. } | Command::Light | Command::Sleep | Command::Profile { .. } => Err(
            Error::Protocol("该子命令尚未实现（M2/M3/M4 里程碑）".into()),
        ),
    }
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
