//! NUT108 的 WB32 DFU 刷机支持（M8）。
//!
//! **重要事实（2026-12-02 核实）**：NUT108 用的 WB32FQ95 bootloader 并不是
//! USB DFU 1.1 / DfuSe 类设备。它的接口是 vendor class（`0xFF/0xFF`），
//! 走 bulk 端点 `0x01`/`0x81`，命令是 Westberry 私有帧（`CMD_GET_INFO` /
//! `CMD_ERASE` / `CMD_WRITE_PAGE` / `CMD_READ` / `CMD_RESET`）。
//! 因此 `dfu-core`、`dfu-util`、`dfu-nusb` 这类标准 DFU 栈**驱动不了它**，
//! 协议层只能按官方 Apache-2.0 工具 `wb32-dfu-updater` 的 `dfufwdevice.c`
//! 逐字节移植；USB 传输复用纯 Rust 的 `nusb`（不引入 libusb 运行时）。
//!
//! 本 crate 的分层：
//! - [`protocol`]：纯字节编解码与状态码，无 I/O，可离线单测；
//! - [`transport`]：`Transport` trait + `nusb` 实现 + 测试用假设备；
//! - [`device`]：命令收发（含 64 字节整包补 ZLP）与读/擦/写/复位；
//! - [`image`] / [`backup`] / [`flash`]：固件哈希、备份文件、页刷写与回读校验；
//! - [`catalog`]：内置固件目录（「一键更新 / 一键还原」的数据源）。

pub mod backup;
pub mod catalog;
pub mod device;
pub mod error;
pub mod flash;
pub mod image;
pub mod protocol;
pub mod transport;

pub use catalog::{Catalog, Firmware};
pub use device::{ChipInfo, Wb32Dfu};
pub use error::{Error, Result};
pub use flash::{FlashOptions, FlashReport};
pub use image::FirmwareImage;
pub use protocol::Status;

/// 应用模式（键盘本体，HID 接口）。
pub const APP_VID: u16 = 0x342D;
/// 应用模式 PID。
pub const APP_PID: u16 = 0xE554;
/// WB32 bootloader（DFU 模式）VID。
pub const DFU_VID: u16 = 0x342D;
/// WB32 bootloader（DFU 模式）PID。
pub const DFU_PID: u16 = 0xDFA0;
