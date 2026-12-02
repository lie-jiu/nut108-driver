//! DFU 层错误。文案直接面向用户：刷机失败时屏幕上的那句话就是排查起点。

use crate::protocol::Status;

/// DFU 相关错误。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 没有找到 `342D:DFA0`。
    #[error("没有找到 DFU 设备（342D:DFA0）：请先让键盘进入 DFU，并确认已用 Zadig 绑定 WinUSB")]
    NotFound,

    /// USB 传输层失败（含未绑定 WinUSB、被占用、端点错误）。
    #[error("USB 传输错误: {0}")]
    Usb(String),

    /// 设备在超时时间内没有回包。
    #[error("DFU 设备超时（{0} ms 无响应）")]
    Timeout(u64),

    /// 帧格式不符合预期。
    #[error("DFU 协议错误: {0}")]
    Protocol(String),

    /// bootloader 回了非成功状态码。
    #[error("{command} 失败：{status}")]
    Command {
        /// 命令名，例如 `GET_INFO`。
        command: &'static str,
        /// bootloader 返回的状态。
        status: Status,
    },

    /// 芯片处于读保护（`0x1A`）。本工具默认不做自动解锁。
    #[error(
        "芯片处于读保护：本项目不会自动写选项字节。请先用官方 \
         `wb32-dfu-updater_cli -t ...` 解锁一次（会整片擦除），再回来重试"
    )]
    ReadProtected,

    /// 芯片 ID 不是已知的 WB32FQ95。
    #[error("未知芯片 ID 0x{0:08X}：只支持 WB32FQ95（低 14 位 0x2980）")]
    UnknownChip(u32),

    /// 地址或长度越过 flash 范围。
    #[error("固件越界：0x{start:08X}..0x{end:08X} 超出 0x{base:08X}..0x{limit:08X}")]
    OutOfRange {
        /// 起始地址。
        start: u32,
        /// 结束地址（不含）。
        end: u32,
        /// flash 基址。
        base: u32,
        /// flash 上界（不含）。
        limit: u32,
    },

    /// 镜像本身不合法（空、过大、哈希不符）。
    #[error("固件镜像错误: {0}")]
    Image(String),

    /// 读写本地文件失败。
    #[error("文件错误: {0}")]
    Io(String),
}

/// 便捷别名。
pub type Result<T, E = Error> = core::result::Result<T, E>;
