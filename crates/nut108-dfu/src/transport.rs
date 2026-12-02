//! USB 传输层：`nusb` 实现 + 离线测试用的假设备。
//!
//! WB32 bootloader 只有两个 bulk 端点（`0x01` OUT / `0x81` IN），没有控制传输、
//! 没有 DFU 描述符。命令收发靠「写一帧 → 读一包」，官方工具还会在帧长正好是
//! 端点包长整数倍时补一个零长度包（ZLP），否则设备会一直等剩余数据。

use std::time::Duration;

use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, In, Out};

use crate::error::{Error, Result};
use crate::protocol::RESPONSE_SIZE;
use crate::{APP_PID, APP_VID, DFU_PID, DFU_VID};

/// 抽象传输：真实设备与测试假设备共用同一套命令层。
pub trait Transport {
    /// 端点包长（通常 64）。
    fn max_packet_size(&self) -> usize;
    /// 写一包（调用方负责 ZLP 判定）。
    fn write_bulk(&mut self, data: &[u8], timeout: Duration) -> Result<()>;
    /// 读一包，返回实际字节数。
    fn read_bulk(&mut self, buffer: &mut [u8], timeout: Duration) -> Result<usize>;
}

/// 一台 DFU 设备的只读描述（给 `dfu status` 用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DfuDeviceInfo {
    /// USB 总线号。
    pub bus: String,
    /// 设备地址。
    pub address: u8,
    /// 序列号（若有）。
    pub serial: Option<String>,
}

/// 枚举当前所有 `342D:DFA0`。
///
/// # Errors
///
/// 枚举本身失败（Windows 上极少见）时返回 `Usb`。
pub fn list_dfu_devices() -> Result<Vec<DfuDeviceInfo>> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|error| Error::Usb(format!("枚举 USB 设备失败: {error}")))?;
    Ok(devices
        .filter(|device| device.vendor_id() == DFU_VID && device.product_id() == DFU_PID)
        .map(|device| DfuDeviceInfo {
            bus: device.bus_id().to_string(),
            address: device.device_address(),
            serial: device.serial_number().map(str::to_string),
        })
        .collect())
}

/// 键盘是否以应用模式在线（`342D:E554`）。
#[must_use]
pub fn app_present() -> bool {
    nusb::list_devices().wait().is_ok_and(|mut devices| {
        devices.any(|device| device.vendor_id() == APP_VID && device.product_id() == APP_PID)
    })
}

/// `nusb` 传输实现。
pub struct NusbTransport {
    /// 保持 device 存活；接口与端点内部各自持有引用。
    _device: nusb::Device,
    out: nusb::Endpoint<Bulk, Out>,
    input: nusb::Endpoint<Bulk, In>,
    max_packet: usize,
}

impl std::fmt::Debug for NusbTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NusbTransport")
            .field("max_packet", &self.max_packet)
            .finish_non_exhaustive()
    }
}

impl NusbTransport {
    /// 打开第一台 `342D:DFA0`。
    ///
    /// # Errors
    ///
    /// - 没有设备：`NotFound`
    /// - WinUSB 未绑定 / 被占用：`Usb`，文案里带 Zadig 提示
    pub fn open() -> Result<Self> {
        let info = nusb::list_devices()
            .wait()
            .map_err(|error| Error::Usb(format!("枚举 USB 设备失败: {error}")))?
            .find(|device| device.vendor_id() == DFU_VID && device.product_id() == DFU_PID)
            .ok_or(Error::NotFound)?;
        let device = info.open().wait().map_err(|error| {
            Error::Usb(format!(
                "打开 342D:DFA0 失败（{error}）：请确认已用 Zadig 把该设备绑到 WinUSB，且没有别的刷机工具占用"
            ))
        })?;
        let interface = device.claim_interface(0).wait().map_err(|error| {
            Error::Usb(format!(
                "占用 DFU 接口 0 失败（{error}）：驱动不是 WinUSB 或被其他进程占用（官方 wb32-dfu-updater 也会独占）"
            ))
        })?;
        let out = interface
            .endpoint::<Bulk, Out>(0x01)
            .map_err(|error| Error::Usb(format!("打开 bulk OUT 0x01 失败: {error}")))?;
        let input = interface
            .endpoint::<Bulk, In>(0x81)
            .map_err(|error| Error::Usb(format!("打开 bulk IN 0x81 失败: {error}")))?;
        let max_packet = out.max_packet_size();
        Ok(Self {
            _device: device,
            out,
            input,
            max_packet,
        })
    }
}

impl Transport for NusbTransport {
    fn max_packet_size(&self) -> usize {
        self.max_packet
    }

    fn write_bulk(&mut self, data: &[u8], timeout: Duration) -> Result<()> {
        let completion = self
            .out
            .transfer_blocking(Buffer::from(data.to_vec()), timeout);
        completion.into_result().map_err(|error| {
            Error::Usb(format!("bulk OUT 0x01 写 {} 字节失败: {error}", data.len()))
        })?;
        Ok(())
    }

    fn read_bulk(&mut self, buffer: &mut [u8], timeout: Duration) -> Result<usize> {
        // IN 传输要求请求长度是包长整数倍；缓冲区按 1024 申请后拷贝实际长度。
        let requested = buffer.len().max(RESPONSE_SIZE);
        let requested = requested.next_multiple_of(self.max_packet.max(1));
        let completion = self
            .input
            .transfer_blocking(Buffer::new(requested), timeout);
        let data = completion
            .into_result()
            .map_err(|error| Error::Usb(format!("bulk IN 0x81 读失败: {error}")))?;
        let length = data.len().min(buffer.len());
        buffer[..length].copy_from_slice(&data[..length]);
        if length == 0 && !data.is_empty() {
            return Err(Error::Protocol("DFU 响应超过预期缓冲区".to_string()));
        }
        Ok(length)
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! 按固件行为写的假 bootloader，用来在无硬件时跑完整刷写流程。
    //!
    //! 只实现命令层语义（含状态码），不模拟 USB 细节；ZLP 由命令层自己发，
    //! 这里收到空包直接忽略。

    use std::collections::VecDeque;
    use std::time::Duration;

    use super::Transport;
    use crate::error::{Error, Result};
    use crate::protocol::{
        APP_BASE, CMD_ERASE, CMD_GET_INFO, CMD_READ, CMD_RESET, CMD_WRITE_PAGE, FLASH_PAGE_SIZE,
        RawChipInfo, Status,
    };

    /// 假设备：持有整片 flash、芯片信息与故障注入开关。
    #[derive(Debug)]
    pub(crate) struct FakeDevice {
        /// flash 内容，索引 0 对应 `APP_BASE`。
        pub(crate) flash: Vec<u8>,
        /// 芯片信息。
        pub(crate) info: RawChipInfo,
        /// 是否处于读保护。
        pub(crate) read_protected: bool,
        /// 成功写入多少页之后开始回 `WriteFail`（`None` 表示一直成功）。
        pub(crate) fail_after_pages: Option<usize>,
        /// 已成功写入的页数。
        pub(crate) pages_written: usize,
        /// 收到的命令名，便于断言顺序与次数。
        pub(crate) commands: Vec<&'static str>,
        /// 收到的零长度包数量。
        pub(crate) zlps: usize,
        /// 待主机读取的响应。
        pending: VecDeque<Vec<u8>>,
    }

    impl FakeDevice {
        /// 默认 128 KiB flash、WB32FQ95、无读保护。
        pub(crate) fn new() -> Self {
            Self::with_flash(0x0002_0000)
        }

        /// 指定 flash 大小。
        pub(crate) fn with_flash(size: u32) -> Self {
            Self {
                flash: vec![0xFF; size as usize],
                info: RawChipInfo {
                    // 真机 2026-12-02 实测：bootloader 0.4 / 0x3A50E980 / 256 KiB / SRAM 36 KiB。
                    bootloader_major: 0,
                    bootloader_minor: 4,
                    chip_id: 0x3A50_E980,
                    flash_size: size,
                    sram_size: 0x0000_9000,
                },
                read_protected: false,
                fail_after_pages: None,
                pages_written: 0,
                commands: Vec::new(),
                zlps: 0,
                pending: VecDeque::new(),
            }
        }

        fn status_reply(command: u8, status: Status, extra: &[u8]) -> Vec<u8> {
            let byte = match status {
                Status::Success => 0x00,
                Status::ArgErr => 0x01,
                Status::EraseFail => 0x11,
                Status::WriteFail => 0x12,
                Status::ReadProtect => 0x1A,
                Status::Invalid => 0xFF,
                Status::Unknown(code) => code,
            };
            let mut reply = vec![command, byte];
            reply.extend_from_slice(extra);
            reply
        }

        fn offset(&self, address: u32, length: usize) -> Result<usize> {
            let offset = address
                .checked_sub(APP_BASE)
                .ok_or_else(|| Error::Protocol("地址低于应用区".to_string()))?
                as usize;
            if offset + length > self.flash.len() {
                return Err(Error::Protocol(format!(
                    "假设备越界：0x{address:08X}+{length}"
                )));
            }
            Ok(offset)
        }

        fn handle(&mut self, frame: &[u8]) -> Result<Vec<u8>> {
            let reply = match frame[0] {
                CMD_GET_INFO => {
                    self.commands.push("GET_INFO");
                    if self.read_protected {
                        Self::status_reply(CMD_GET_INFO, Status::ReadProtect, &[])
                    } else {
                        let mut payload = vec![0u8; 13];
                        payload[0] = (self.info.bootloader_major << 4) | self.info.bootloader_minor;
                        payload[1..5].copy_from_slice(&self.info.chip_id.to_le_bytes());
                        payload[5..9].copy_from_slice(&self.info.flash_size.to_le_bytes());
                        payload[9..13].copy_from_slice(&self.info.sram_size.to_le_bytes());
                        // GET_INFO 比其它命令多一个长度字节：[回显, 状态, len, data...]。
                        let mut reply = vec![CMD_GET_INFO, 0x00, 13];
                        reply.extend_from_slice(&payload);
                        reply
                    }
                }
                CMD_READ => {
                    self.commands.push("READ");
                    if self.read_protected {
                        Self::status_reply(CMD_READ, Status::ReadProtect, &[])
                    } else {
                        let address = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
                        let count = usize::from(u16::from_le_bytes([frame[8], frame[9]]));
                        let offset = self.offset(address, count)?;
                        let data = self.flash[offset..offset + count].to_vec();
                        Self::status_reply(CMD_READ, Status::Success, &data)
                    }
                }
                CMD_ERASE => {
                    self.commands.push("ERASE");
                    if self.read_protected {
                        Self::status_reply(CMD_ERASE, Status::ReadProtect, &[])
                    } else {
                        let address = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
                        let pages = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]);
                        let offset = self.offset(address, pages as usize * FLASH_PAGE_SIZE)?;
                        self.flash[offset..offset + pages as usize * FLASH_PAGE_SIZE].fill(0xFF);
                        Self::status_reply(CMD_ERASE, Status::Success, &[])
                    }
                }
                CMD_WRITE_PAGE => {
                    self.commands.push("WRITE_PAGE");
                    if self
                        .fail_after_pages
                        .is_some_and(|limit| self.pages_written >= limit)
                    {
                        Self::status_reply(CMD_WRITE_PAGE, Status::WriteFail, &[])
                    } else if self.read_protected {
                        Self::status_reply(CMD_WRITE_PAGE, Status::ReadProtect, &[])
                    } else {
                        let address = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
                        let count =
                            u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]) as usize;
                        let offset = self.offset(address, count)?;
                        self.flash[offset..offset + count].copy_from_slice(&frame[12..12 + count]);
                        self.pages_written += 1;
                        Self::status_reply(CMD_WRITE_PAGE, Status::Success, &[])
                    }
                }
                CMD_RESET => {
                    self.commands.push("RESET");
                    Self::status_reply(CMD_RESET, Status::Success, &[])
                }
                other => {
                    return Err(Error::Protocol(format!("假设备收到未知命令 0x{other:02X}")));
                }
            };
            Ok(reply)
        }
    }

    impl Transport for FakeDevice {
        fn max_packet_size(&self) -> usize {
            64
        }

        fn write_bulk(&mut self, data: &[u8], _timeout: Duration) -> Result<()> {
            if data.is_empty() {
                // ZLP：真实设备收到后不会额外回包。
                self.zlps += 1;
                return Ok(());
            }
            let reply = self.handle(data)?;
            self.pending.push_back(reply);
            Ok(())
        }

        fn read_bulk(&mut self, buffer: &mut [u8], _timeout: Duration) -> Result<usize> {
            let reply = self.pending.pop_front().ok_or(Error::Timeout(5_000))?;
            let length = reply.len().min(buffer.len());
            buffer[..length].copy_from_slice(&reply[..length]);
            Ok(length)
        }
    }
}
