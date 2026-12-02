//! 命令收发层：把 [`protocol`](crate::protocol) 的帧送进 [`Transport`]，
//! 校验状态码，并实现读 / 擦 / 写 / 复位四个动作。

use std::time::Duration;

use crate::error::{Error, Result};
use crate::protocol::{
    APP_BASE, DEFAULT_TIMEOUT_MS, FLASH_PAGE_SIZE, READ_CHUNK, RESET_DELAY_MS, RESPONSE_SIZE,
    RawChipInfo, Status, encode_erase_pages, encode_get_info, encode_read, encode_reset,
    encode_write_page, parse_get_info, parse_status,
};
use crate::transport::{NusbTransport, Transport};

/// 面向用户的芯片信息（bootloader 版本已拆成字符串）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChipInfo {
    /// 例如 `1.4`。
    pub bootloader: String,
    /// 芯片 ID（含批次位）。
    pub chip_id: u32,
    /// flash 字节数。
    pub flash_size: u32,
    /// SRAM 字节数。
    pub sram_size: u32,
}

impl From<RawChipInfo> for ChipInfo {
    fn from(raw: RawChipInfo) -> Self {
        Self {
            bootloader: format!("{}.{}", raw.bootloader_major, raw.bootloader_minor),
            chip_id: raw.chip_id,
            flash_size: raw.flash_size,
            sram_size: raw.sram_size,
        }
    }
}

/// bootloader 命令通道。
#[derive(Debug)]
pub struct Wb32Dfu<T: Transport> {
    io: T,
    timeout: Duration,
    info: Option<RawChipInfo>,
}

impl Wb32Dfu<NusbTransport> {
    /// 打开第一台 `342D:DFA0` 并建立命令通道。
    ///
    /// # Errors
    ///
    /// 未找到设备或 WinUSB 未就绪时返回错误，文案见 [`Error::NotFound`] / [`Error::Usb`]。
    pub fn open() -> Result<Self> {
        Ok(Self::new(NusbTransport::open()?))
    }
}

impl<T: Transport> Wb32Dfu<T> {
    /// 用给定传输创建通道。
    pub fn new(io: T) -> Self {
        Self {
            io,
            timeout: Duration::from_millis(DEFAULT_TIMEOUT_MS),
            info: None,
        }
    }

    /// 覆写单条命令的超时。
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// 读并缓存芯片信息；同时校验是不是 WB32FQ95。
    ///
    /// # Errors
    ///
    /// 读保护、芯片 ID 不认识、通信失败都会在这里暴露。
    pub fn info(&mut self) -> Result<RawChipInfo> {
        if let Some(info) = self.info {
            return Ok(info);
        }
        let response = self.command("GET_INFO", &encode_get_info(0))?;
        let data = parse_get_info(&response)?;
        let info = RawChipInfo::parse(&data)?;
        if !info.is_wb32fq95() {
            return Err(Error::UnknownChip(info.chip_id));
        }
        if info.flash_size == 0 || info.flash_size > 0x0080_0000 {
            return Err(Error::Protocol(format!(
                "flash 大小不合理：{} 字节",
                info.flash_size
            )));
        }
        self.info = Some(info);
        Ok(info)
    }

    /// 读一段 flash。`progress` 每读完一块调用一次（块大小见 [`READ_CHUNK`]）。
    ///
    /// # Errors
    ///
    /// 越界、读保护或传输失败。
    pub fn read_flash(
        &mut self,
        address: u32,
        length: usize,
        mut progress: impl FnMut(usize),
    ) -> Result<Vec<u8>> {
        let info = self.info()?;
        check_range(address, length, &info)?;
        let mut out = Vec::with_capacity(length);
        while out.len() < length {
            let chunk = (length - out.len()).min(READ_CHUNK);
            let current = address + out.len() as u32;
            let response = self.command("READ", &encode_read(current, chunk))?;
            if response.len() < 2 + chunk {
                return Err(Error::Protocol(format!(
                    "READ 响应只有 {} 字节，期望 {}",
                    response.len(),
                    2 + chunk
                )));
            }
            out.extend_from_slice(&response[2..2 + chunk]);
            // 进度回调给累计值，调用方不需要自己累加。
            progress(out.len());
        }
        Ok(out)
    }

    /// 擦除从 `address` 起的 `pages` 页（256 字节/页）。
    ///
    /// # Errors
    ///
    /// 地址未按页对齐、越界或设备报错。
    pub fn erase_pages(&mut self, address: u32, pages: u32) -> Result<()> {
        if !address.is_multiple_of(FLASH_PAGE_SIZE as u32) {
            return Err(Error::Protocol(format!(
                "擦除地址 0x{address:08X} 未按 {FLASH_PAGE_SIZE} 字节对齐"
            )));
        }
        let info = self.info()?;
        check_range(address, pages as usize * FLASH_PAGE_SIZE, &info)?;
        self.command("ERASE", &encode_erase_pages(address, pages))?;
        Ok(())
    }

    /// 写一页（不擦除；调用方必须先擦）。
    ///
    /// # Errors
    ///
    /// 数据为空、超过一页、未对齐或设备报错。
    pub fn write_page(&mut self, address: u32, data: &[u8]) -> Result<()> {
        if data.is_empty() || data.len() > FLASH_PAGE_SIZE {
            return Err(Error::Protocol(format!(
                "单页写入长度必须是 1..={FLASH_PAGE_SIZE}，实际 {}",
                data.len()
            )));
        }
        if !address.is_multiple_of(FLASH_PAGE_SIZE as u32) {
            return Err(Error::Protocol(format!(
                "写页地址 0x{address:08X} 未按 {FLASH_PAGE_SIZE} 字节对齐"
            )));
        }
        let info = self.info()?;
        check_range(address, data.len(), &info)?;
        self.command("WRITE_PAGE", &encode_write_page(address, data))?;
        Ok(())
    }

    /// 复位设备（bootloader 收到后会跳回应用区）。
    ///
    /// # Errors
    ///
    /// 设备没回状态或状态非成功。
    pub fn reset(&mut self) -> Result<()> {
        self.command("RESET", &encode_reset(RESET_DELAY_MS))?;
        Ok(())
    }

    /// 底层传输（测试用来断言命令序列）。
    #[cfg(test)]
    pub(crate) fn io(&self) -> &T {
        &self.io
    }

    /// 发一条命令并读回响应；状态非成功时统一映射成 [`Error`]。
    fn command(&mut self, name: &'static str, frame: &[u8]) -> Result<Vec<u8>> {
        self.io.write_bulk(frame, self.timeout)?;
        // 官方工具：帧长正好是包长整数倍时要补一个零长度包，否则设备等后续数据。
        let packet = self.io.max_packet_size().max(1);
        if frame.len().is_multiple_of(packet) {
            self.io.write_bulk(&[], self.timeout)?;
        }
        let mut buffer = vec![0u8; RESPONSE_SIZE];
        let length = self.io.read_bulk(&mut buffer, self.timeout)?;
        if length == 0 {
            return Err(Error::Timeout(self.timeout.as_millis() as u64));
        }
        buffer.truncate(length);
        let status = parse_status(&buffer)?;
        match status {
            Status::Success => Ok(buffer),
            Status::ReadProtect => Err(Error::ReadProtected),
            other => Err(Error::Command {
                command: name,
                status: other,
            }),
        }
    }
}

/// 校验一段区域是否落在应用区（供刷写前预检）。
///
/// # Errors
///
/// 低于 `APP_BASE` 或越过 `APP_BASE + flash_size`。
pub fn ensure_in_range(address: u32, length: usize, info: &RawChipInfo) -> Result<()> {
    check_range(address, length, info)
}

fn check_range(address: u32, length: usize, info: &RawChipInfo) -> Result<()> {
    let end = u64::from(address) + length as u64;
    let base = u64::from(APP_BASE);
    let limit = u64::from(info.app_limit());
    if u64::from(address) < base || end > limit {
        return Err(Error::OutOfRange {
            start: address,
            end: u32::try_from(end).unwrap_or(u32::MAX),
            base: APP_BASE,
            limit: info.app_limit(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::fake::FakeDevice;

    fn channel() -> Wb32Dfu<FakeDevice> {
        Wb32Dfu::new(FakeDevice::new())
    }

    #[test]
    fn info_reads_chip_and_bootloader_version() {
        let mut dfu = channel();
        let info = dfu.info().expect("读取芯片信息");
        assert_eq!(info.bootloader_major, 0);
        assert_eq!(info.bootloader_minor, 4);
        assert!(info.is_wb32fq95());
        let public = ChipInfo::from(info);
        assert_eq!(public.bootloader, "0.4");
    }

    #[test]
    fn read_returns_empty_flash() {
        let mut dfu = channel();
        let bytes = dfu.read_flash(APP_BASE, 512, |_| {}).expect("读 flash");
        assert_eq!(bytes, vec![0xFF; 512]);
    }

    #[test]
    fn write_and_erase_round_trip() {
        let mut dfu = channel();
        let page = vec![0x5A; FLASH_PAGE_SIZE];
        dfu.erase_pages(APP_BASE, 1).expect("擦除");
        dfu.write_page(APP_BASE, &page).expect("写页");
        let read = dfu
            .read_flash(APP_BASE, FLASH_PAGE_SIZE, |_| {})
            .expect("读回");
        assert_eq!(read, page);
    }

    #[test]
    fn zlp_is_sent_when_frame_is_packet_aligned() {
        let mut dfu = channel();
        dfu.info().expect("info");
        // 12 字节头 + 52 字节数据 = 64，正好一个包。
        dfu.erase_pages(APP_BASE, 1).expect("擦除");
        dfu.write_page(APP_BASE, &[0u8; 52]).expect("写页");
        assert!(dfu.io().zlps >= 1, "对齐帧必须补 ZLP");
    }

    #[test]
    fn read_protection_maps_to_specific_error() {
        let mut device = FakeDevice::new();
        device.read_protected = true;
        let mut dfu = Wb32Dfu::new(device);
        assert!(matches!(dfu.info(), Err(Error::ReadProtected)));
    }

    #[test]
    fn unknown_chip_is_rejected() {
        let mut device = FakeDevice::new();
        device.info.chip_id = 0x1234_5678;
        let mut dfu = Wb32Dfu::new(device);
        assert!(matches!(dfu.info(), Err(Error::UnknownChip(0x1234_5678))));
    }

    #[test]
    fn out_of_range_read_is_rejected_before_touching_bus() {
        let mut dfu = channel();
        let error = dfu
            .read_flash(APP_BASE + 0x0002_0000, 1, |_| {})
            .expect_err("越界必须拒绝");
        assert!(matches!(error, Error::OutOfRange { .. }));
    }

    #[test]
    fn misaligned_page_write_is_rejected() {
        let mut dfu = channel();
        let error = dfu.write_page(APP_BASE + 1, &[0u8; 4]).expect_err("未对齐");
        assert!(matches!(error, Error::Protocol(_)));
    }
}
