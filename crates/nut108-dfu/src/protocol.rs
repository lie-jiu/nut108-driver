//! WB32 bootloader 私有命令帧（无 I/O）。
//!
//! 命令格式来自官方 Apache-2.0 工具 `wb32-dfu-updater` 的
//! `src_common/dfufwdevice.c`；这里只做**逐字节对齐**的移植，不自行发明字段。
//!
//! 帧结构统一为 12 字节头（READ 是 10 字节）+ 可选数据，多字节字段小端：
//!
//! ```text
//! ERASE       5E 00 00 00 <addr u32> <pages u32>
//! WRITE_PAGE  6A 00 00 00 <addr u32> <len u32> <data...>
//! READ        72 00 00 00 <addr u32> <len u16>
//! RESET       83 00 00 00 <delay_ms u32>
//! GET_INFO    01 <info_id>
//! ```
//!
//! 响应固定为 `[<回显>, <状态>, ...]`；`GET_INFO` 在状态后多一个长度字节，
//! `READ` 的数据从下标 2 开始——这个不对称是官方固件行为，必须照抄。

use crate::error::{Error, Result};

/// 读芯片信息。
pub const CMD_GET_INFO: u8 = 0x01;
/// 擦除页（或整片）。
pub const CMD_ERASE: u8 = 0x5E;
/// 写一页。
pub const CMD_WRITE_PAGE: u8 = 0x6A;
/// 读 flash。
pub const CMD_READ: u8 = 0x72;
/// 复位（可带延时）。
pub const CMD_RESET: u8 = 0x83;

/// 擦除方式：按页。
pub const ERASE_METHOD_PAGE: u8 = 0x00;

/// flash 页大小（也是单次擦/写粒度）。
pub const FLASH_PAGE_SIZE: usize = 256;
/// 应用区起点。
pub const APP_BASE: u32 = 0x0800_0000;
/// bootloader 单次响应缓冲区上限。
pub const RESPONSE_SIZE: usize = 1024;
/// 单次读 flash 的块大小。
pub const READ_CHUNK: usize = 256;
/// 默认命令超时。
pub const DEFAULT_TIMEOUT_MS: u64 = 5000;
/// 复位延时（与官方 `-R` 一致）。
pub const RESET_DELAY_MS: u32 = 1000;
/// 已知芯片：WB32FQ95 的低 14 位。
pub const WB32FQ95_CHIP_ID_MASK: u32 = 0x3FFF;
/// 已知芯片：WB32FQ95。
pub const WB32FQ95_CHIP_ID: u32 = 0x2980;

/// bootloader 返回状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// 成功。
    Success,
    /// 参数错误。
    ArgErr,
    /// 擦除失败。
    EraseFail,
    /// 写入失败。
    WriteFail,
    /// 读保护。
    ReadProtect,
    /// 无效命令。
    Invalid,
    /// 未收录的状态码。
    Unknown(u8),
}

impl Status {
    /// 把响应里的状态字节映射为枚举。
    #[must_use]
    pub const fn from_byte(value: u8) -> Self {
        match value {
            0x00 => Self::Success,
            0x01 => Self::ArgErr,
            0x11 => Self::EraseFail,
            0x12 => Self::WriteFail,
            0x1A => Self::ReadProtect,
            0xFF => Self::Invalid,
            other => Self::Unknown(other),
        }
    }

    /// 是否成功。
    #[must_use]
    pub const fn is_success(self) -> bool {
        matches!(self, Self::Success)
    }
}

impl core::fmt::Display for Status {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Success => write!(f, "成功"),
            Self::ArgErr => write!(f, "参数错误 (0x01)"),
            Self::EraseFail => write!(f, "擦除失败 (0x11)"),
            Self::WriteFail => write!(f, "写入失败 (0x12)"),
            Self::ReadProtect => write!(f, "芯片读保护 (0x1A)"),
            Self::Invalid => write!(f, "无效命令 (0xFF)"),
            Self::Unknown(code) => write!(f, "未知状态 0x{code:02X}"),
        }
    }
}

/// `GET_INFO` 返回的芯片信息（13 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawChipInfo {
    /// bootloader 主版本。
    pub bootloader_major: u8,
    /// bootloader 次版本。
    pub bootloader_minor: u8,
    /// 芯片 ID（含批次位）。
    pub chip_id: u32,
    /// flash 字节数。
    pub flash_size: u32,
    /// SRAM 字节数。
    pub sram_size: u32,
}

impl RawChipInfo {
    /// 解析 `fn_get_info(0)` 的 13 字节数据区。
    ///
    /// # Errors
    ///
    /// 数据区不足 13 字节时返回协议错误。
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 13 {
            return Err(Error::Protocol(format!(
                "GET_INFO 数据区只有 {} 字节，至少需要 13",
                bytes.len()
            )));
        }
        Ok(Self {
            bootloader_major: bytes[0] >> 4,
            bootloader_minor: bytes[0] & 0x0F,
            chip_id: u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]),
            flash_size: u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]),
            sram_size: u32::from_le_bytes([bytes[9], bytes[10], bytes[11], bytes[12]]),
        })
    }

    /// 是否是我们支持的芯片。
    #[must_use]
    pub const fn is_wb32fq95(&self) -> bool {
        self.chip_id & WB32FQ95_CHIP_ID_MASK == WB32FQ95_CHIP_ID
    }

    /// 应用区上界（不含）。
    #[must_use]
    pub const fn app_limit(&self) -> u32 {
        APP_BASE.saturating_add(self.flash_size)
    }
}

/// `GET_INFO` 请求帧。
#[must_use]
pub fn encode_get_info(info_id: u8) -> Vec<u8> {
    vec![CMD_GET_INFO, info_id]
}

/// `READ` 请求帧（`count` 是 u16，调用方保证 ≤ 256）。
#[must_use]
pub fn encode_read(address: u32, count: usize) -> Vec<u8> {
    let mut frame = Vec::with_capacity(10);
    frame.push(CMD_READ);
    frame.extend_from_slice(&[0, 0, 0]);
    frame.extend_from_slice(&address.to_le_bytes());
    frame.extend_from_slice(&(count as u16).to_le_bytes());
    frame
}

/// `ERASE`（按页）请求帧。
#[must_use]
pub fn encode_erase_pages(address: u32, pages: u32) -> Vec<u8> {
    let mut frame = Vec::with_capacity(12);
    frame.push(CMD_ERASE);
    frame.push(ERASE_METHOD_PAGE);
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(&address.to_le_bytes());
    frame.extend_from_slice(&pages.to_le_bytes());
    frame
}

/// `WRITE_PAGE` 请求帧。
///
/// # Panics
///
/// 仅当 `data` 超过一页时由调用方前置校验，正常路径不会触发。
#[must_use]
pub fn encode_write_page(address: u32, data: &[u8]) -> Vec<u8> {
    debug_assert!(data.len() <= FLASH_PAGE_SIZE, "单页最多 256 字节");
    let mut frame = Vec::with_capacity(12 + data.len());
    frame.push(CMD_WRITE_PAGE);
    frame.extend_from_slice(&[0, 0, 0]);
    frame.extend_from_slice(&address.to_le_bytes());
    frame.extend_from_slice(&(data.len() as u32).to_le_bytes());
    frame.extend_from_slice(data);
    frame
}

/// `RESET` 请求帧。
#[must_use]
pub fn encode_reset(delay_ms: u32) -> Vec<u8> {
    let mut frame = Vec::with_capacity(8);
    frame.push(CMD_RESET);
    frame.extend_from_slice(&[0, 0, 0]);
    frame.extend_from_slice(&delay_ms.to_le_bytes());
    frame
}

/// 从响应里取状态字节（下标 1）。
///
/// # Errors
///
/// 响应短于 2 字节时返回协议错误。
pub fn parse_status(response: &[u8]) -> Result<Status> {
    let byte = *response
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("DFU 响应过短：{} 字节", response.len())))?;
    Ok(Status::from_byte(byte))
}

/// 解析 `GET_INFO` 响应，返回 13 字节数据区。
///
/// # Errors
///
/// 状态非成功或长度字段与实际数据不一致时返回协议错误。
pub fn parse_get_info(response: &[u8]) -> Result<Vec<u8>> {
    let status = parse_status(response)?;
    if !status.is_success() {
        return Err(Error::Command {
            command: "GET_INFO",
            status,
        });
    }
    let length = usize::from(
        *response
            .get(2)
            .ok_or_else(|| Error::Protocol("GET_INFO 响应缺少长度字节".to_string()))?,
    );
    let data = response.get(3..3 + length).ok_or_else(|| {
        Error::Protocol(format!(
            "GET_INFO 声称 {length} 字节，实际只有 {}",
            response.len().saturating_sub(3)
        ))
    })?;
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erase_frame_matches_official_layout() {
        let frame = encode_erase_pages(0x0800_1000, 2);
        assert_eq!(
            frame,
            vec![
                0x5E, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x08, 0x02, 0x00, 0x00, 0x00
            ]
        );
    }

    #[test]
    fn write_page_frame_carries_address_length_and_payload() {
        let frame = encode_write_page(0x0800_0000, &[0xAA, 0xBB]);
        assert_eq!(&frame[..12], &[0x6A, 0, 0, 0, 0, 0, 0, 0x08, 2, 0, 0, 0]);
        assert_eq!(&frame[12..], &[0xAA, 0xBB]);
    }

    #[test]
    fn read_frame_is_ten_bytes_with_u16_length() {
        let frame = encode_read(0x0800_0200, 256);
        assert_eq!(frame.len(), 10);
        assert_eq!(&frame[..4], &[0x72, 0, 0, 0]);
        assert_eq!(&frame[4..8], &[0x00, 0x02, 0x00, 0x08]);
        assert_eq!(&frame[8..], &[0x00, 0x01]);
    }

    #[test]
    fn reset_frame_carries_delay() {
        let frame = encode_reset(1000);
        assert_eq!(frame, vec![0x83, 0, 0, 0, 0xE8, 0x03, 0x00, 0x00]);
    }

    #[test]
    fn status_codes_cover_official_table() {
        assert_eq!(Status::from_byte(0x00), Status::Success);
        assert_eq!(Status::from_byte(0x11), Status::EraseFail);
        assert_eq!(Status::from_byte(0x12), Status::WriteFail);
        assert_eq!(Status::from_byte(0x1A), Status::ReadProtect);
        assert_eq!(Status::from_byte(0xFF), Status::Invalid);
        assert_eq!(Status::from_byte(0x42), Status::Unknown(0x42));
    }

    #[test]
    fn get_info_parses_length_prefixed_payload() {
        let mut response = vec![0x01, 0x00, 13];
        response.extend_from_slice(&[0x14, 0x80, 0x29, 0x12, 0x00]);
        response.extend_from_slice(&0x0002_0000u32.to_le_bytes());
        response.extend_from_slice(&0x0000_4000u32.to_le_bytes());
        let data = parse_get_info(&response).expect("应当解析成功");
        let info = RawChipInfo::parse(&data).expect("13 字节");
        assert_eq!(info.bootloader_major, 1);
        assert_eq!(info.bootloader_minor, 4);
        assert_eq!(info.chip_id, 0x0012_2980);
        assert!(info.is_wb32fq95());
        assert_eq!(info.flash_size, 0x0002_0000);
        assert_eq!(info.app_limit(), 0x0802_0000);
    }

    #[test]
    fn get_info_reports_read_protection() {
        let response = [0x01, 0x1A, 0x00];
        let error = parse_get_info(&response).expect_err("0x1A 必须报错");
        assert!(matches!(
            error,
            Error::Command {
                command: "GET_INFO",
                status: Status::ReadProtect
            }
        ));
    }

    #[test]
    fn short_payload_is_rejected() {
        assert!(RawChipInfo::parse(&[0u8; 12]).is_err());
        assert!(parse_status(&[0x00]).is_err());
    }
}
