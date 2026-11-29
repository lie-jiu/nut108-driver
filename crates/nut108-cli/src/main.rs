//! `nut108` 命令行。
//!
//! M0 只提供骨架：`--version` 与各子命令的占位。真实 HID 访问在 M1a/M1b 接入
//! `nut108-runtime`，本文件负责参数与输出格式，不直接调用 hidapi。

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "nut108",
    version,
    about = "NUT108 键盘驱动：设备诊断、改键、灯效、宏、配置",
    long_about = None
)]
struct Cli {
    /// 配置文件放在程序目录而不是 %APPDATA%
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
    Probe,
    /// 键位读取与写入
    Keymap {
        #[command(subcommand)]
        action: KeymapAction,
    },
    /// 宏读取与写入
    Macro {
        #[command(subcommand)]
        action: MacroAction,
    },
    /// 灯效与逐键 RGB
    Light,
    /// 休眠时间
    Sleep,
    /// 配置方案
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
}

#[derive(Debug, Subcommand)]
enum KeymapAction {
    /// 导出全部层
    Dump,
    /// 应用备份文件
    Apply {
        /// 备份 JSON 路径
        path: String,
    },
    /// 与备份比对
    Diff {
        /// 备份 JSON 路径
        path: String,
    },
}

#[derive(Debug, Subcommand)]
enum MacroAction {
    /// 导出宏缓冲
    Dump,
    /// 写入宏缓冲
    Apply {
        /// 宏 JSON 路径
        path: String,
    },
}

#[derive(Debug, Subcommand)]
enum ProfileAction {
    /// 列出配置方案
    List,
    /// 应用某个方案
    Apply {
        /// 方案名或序号
        name: String,
    },
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    if cli.portable {
        eprintln!("提示：--portable 尚未接入 ProfileStore（M4）");
    }

    let stage = match &cli.command {
        Command::Probe => "probe",
        Command::Keymap { .. } => "keymap",
        Command::Macro { .. } => "macro",
        Command::Light => "light",
        Command::Sleep => "sleep",
        Command::Profile { .. } => "profile",
    };

    eprintln!("nut108 {stage}: M0 骨架，尚未接入设备运行时（M1a 起可用）");
    std::process::ExitCode::from(2)
}
