//! 传输层常量与命令号。
//!
//! 事实来源：固件 `lie-jiu/nut108-signalrgb@2d28bf8`（`signalrgb.h`、`docs/protocol.md`）
//! 与官方 Web Driver 前端封装（见 `docs/baseline/official-web-driver.md`）。

use crate::error::{Error, Result};
use crate::types::HsColor;

/// `0x342D`：WEIKAV / LEKU。
pub const VENDOR_ID: u16 = 0x342D;
/// `0xE554`：NUT108。
pub const PRODUCT_ID: u16 = 0xE554;
/// raw HID usage page `0xFF60`。
pub const USAGE_PAGE: u16 = 0xFF60;
/// raw HID usage `0x61`。
pub const USAGE: u16 = 0x61;

/// 单包负载长度，无 report ID。
pub const REPORT_SIZE: usize = 32;
/// 主机写入的整帧长度：`0x00 + 32` 字节负载。
pub const WRITE_SIZE: usize = 33;

/// 矩阵行数。
pub const MATRIX_ROWS: u8 = 7;
/// 矩阵列数。
pub const MATRIX_COLS: u8 = 21;
/// RGB record 的矩阵槽位数（`7 × 21`）。
pub const MATRIX_CELLS: u16 = 147;

/// 逻辑灯总数：109 按键灯 + 21 侧灯锚点。
pub const LOGICAL_LED_COUNT: u16 = 130;
/// 按键灯数量。
pub const KEY_LED_COUNT: u16 = 109;
/// 侧灯锚点数量。
pub const ANCHOR_COUNT: u16 = 21;

/// 默认查询超时，单位毫秒；按官方行为校准，M1b 复核。
pub const DEFAULT_TIMEOUT_MS: u64 = 350;

/// VIA 标准命令（`0x01`–`0x21`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ViaCommand {
    /// 协议版本，响应 `[1]<<8 | [2]`。
    GetProtocolVersion = 0x01,
    /// 读 keyboard value。
    GetKeyboardValue = 0x02,
    /// 写 keyboard value。
    SetKeyboardValue = 0x03,
    /// 读单键。
    DynamicKeymapGetKeycode = 0x04,
    /// 写单键。
    DynamicKeymapSetKeycode = 0x05,
    /// custom channel 写。
    CustomMenuSetValue = 0x07,
    /// custom channel 读。
    CustomMenuGetValue = 0x08,
    /// custom channel 保存。
    CustomMenuSave = 0x09,
    /// EEPROM 重置（高风险，默认隐藏）。
    EepromReset = 0x0A,
    /// 跳 bootloader（本固件未确认可用）。
    BootloaderJump = 0x0B,
    /// 宏数量。
    MacroGetCount = 0x0C,
    /// 宏缓冲容量（u16 大端）。
    MacroGetBufferSize = 0x0D,
    /// 宏缓冲读取。
    MacroGetBuffer = 0x0E,
    /// 宏缓冲写入。
    MacroSetBuffer = 0x0F,
    /// 宏缓冲清空。
    MacroReset = 0x10,
    /// 层数。
    GetLayerCount = 0x11,
    /// keymap buffer 读。
    DynamicKeymapGetBuffer = 0x12,
    /// keymap buffer 写。
    DynamicKeymapSetBuffer = 0x13,
    /// 编码器读。
    DynamicKeymapGetEncoder = 0x14,
    /// 编码器写。
    DynamicKeymapSetEncoder = 0x15,
    /// 厂商命令号，与 SignalRGB 的 `GET_QMK_VERSION` 冲突。
    VendorConfig = 0x21,
}

impl ViaCommand {
    /// 命令号。
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// 由命令号反查；未知命令返回 `None`。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0x01 => Self::GetProtocolVersion,
            0x02 => Self::GetKeyboardValue,
            0x03 => Self::SetKeyboardValue,
            0x04 => Self::DynamicKeymapGetKeycode,
            0x05 => Self::DynamicKeymapSetKeycode,
            0x07 => Self::CustomMenuSetValue,
            0x08 => Self::CustomMenuGetValue,
            0x09 => Self::CustomMenuSave,
            0x0A => Self::EepromReset,
            0x0B => Self::BootloaderJump,
            0x0C => Self::MacroGetCount,
            0x0D => Self::MacroGetBufferSize,
            0x0E => Self::MacroGetBuffer,
            0x0F => Self::MacroSetBuffer,
            0x10 => Self::MacroReset,
            0x11 => Self::GetLayerCount,
            0x12 => Self::DynamicKeymapGetBuffer,
            0x13 => Self::DynamicKeymapSetBuffer,
            0x14 => Self::DynamicKeymapGetEncoder,
            0x15 => Self::DynamicKeymapSetEncoder,
            0x21 => Self::VendorConfig,
            _ => return None,
        })
    }
}

/// SignalRGB 固件的自定义命令（`0x21`–`0x2C`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SrgbCommand {
    /// 返回 `[0x21, 0, 0, 0]`；与 [`ViaCommand::VendorConfig`] 同号。
    GetQmkVersion = 0x21,
    /// 返回 `[0x22, 1, 0, 6]`。
    GetProtocolVersion = 0x22,
    /// 返回 `[0x23, 0, 0, 0]`。
    GetUniqueIdentifier = 0x23,
    /// 推流，成功无响应。
    StreamRgbData = 0x24,
    /// 接管灯效。
    SetModeEnable = 0x25,
    /// 交还灯效。
    SetModeDisable = 0x26,
    /// 返回可寻址灯数（compact 时 21，否则 130）。
    GetTotalLeds = 0x27,
    /// 返回 `[0x28, 2]`。
    GetFirmwareType = 0x28,
    /// 精简推流开关，本项目扩展。
    SetCompact = 0x29,
    /// 整帧提交：compact 下 shadow → active（69.0.1 起，无成功响应）。
    FrameCommit = 0x2A,
    /// 21 段电平：键区从下往上亮的高度（69.0.2 起，无成功响应）。
    SetLevels = 0x2B,
    /// 方向键装饰灯脉冲：`[0x2C, action]` → `[0x2C, action, status]`（69.0.3 起）。
    SetArrowLight = 0x2C,
    /// 读当前实际灯色：`[0x2D, start, count]` → `[0x2D, start, count, status, rgb…]`（69.1.0 起）。
    GetLedColors = 0x2D,
    /// 读设备状态：电量 / 连接方式 / 接管标志（69.1.0 起）。
    GetDeviceStatus = 0x2E,
    /// 上色层：锁定键在动态灯效/律动之后逐帧覆写（69.2.0 起）。
    SetPaintLayer = 0x2F,
}

impl SrgbCommand {
    /// 命令号。
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// 由命令号反查。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0x21 => Self::GetQmkVersion,
            0x22 => Self::GetProtocolVersion,
            0x23 => Self::GetUniqueIdentifier,
            0x24 => Self::StreamRgbData,
            0x25 => Self::SetModeEnable,
            0x26 => Self::SetModeDisable,
            0x27 => Self::GetTotalLeds,
            0x28 => Self::GetFirmwareType,
            0x29 => Self::SetCompact,
            0x2A => Self::FrameCommit,
            0x2B => Self::SetLevels,
            0x2C => Self::SetArrowLight,
            0x2D => Self::GetLedColors,
            0x2E => Self::GetDeviceStatus,
            0x2F => Self::SetPaintLayer,
            _ => return None,
        })
    }
}

/// `0x2F` 的子操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PaintLayerOp {
    /// 写 130 bit 位图，一次发完。
    SetMask = 0,
    /// 写颜色（H/S），单包最多 [`PAINT_LEDS_PER_PACKET`] 颗。
    SetColors = 1,
    /// 清空 mask 与颜色。
    Clear = 2,
    /// 启停上色层，不清数据。
    Enable = 3,
}

/// `0x2F` 的响应状态（`response[2]`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PaintLayerStatus {
    /// 成功。
    Ok = 0,
    /// `start + count > 130`。
    Bounds = 253,
    /// 单包数量超限或请求过短。
    LedCount = 254,
    /// 未知子操作。
    UnknownOp = 255,
}

impl PaintLayerStatus {
    /// 由响应字节反查。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Ok),
            253 => Some(Self::Bounds),
            254 => Some(Self::LedCount),
            255 => Some(Self::UnknownOp),
            _ => None,
        }
    }
}

/// 130 个逻辑灯位的 mask 字节数（17 字节 = 136 bit，末 6 bit 未用）。
pub const PAINT_MASK_BYTES: usize = 17;
/// 0x2F 颜色单包上限：4 字节头 + 14 × 2 字节 H/S = 32。
pub const PAINT_LEDS_PER_PACKET: usize = 14;

/// 编码 `0x2F` 写 mask。
pub fn encode_paint_mask(mask: &[u8]) -> Result<Vec<u8>> {
    if mask.len() != PAINT_MASK_BYTES {
        return Err(Error::Protocol(format!(
            "上色层 mask 需要 {PAINT_MASK_BYTES} 字节，收到 {}",
            mask.len()
        )));
    }
    let mut payload = Vec::with_capacity(2 + PAINT_MASK_BYTES);
    payload.push(SrgbCommand::SetPaintLayer.code());
    payload.push(PaintLayerOp::SetMask as u8);
    payload.extend_from_slice(mask);
    Ok(payload)
}

/// 编码 `0x2F` 写一段颜色：`[0x2F, 1, start, count, H,S, ...]`。
pub fn encode_paint_colors(start: u8, colors: &[HsColor]) -> Result<Vec<u8>> {
    if colors.is_empty() {
        return Err(Error::Protocol("上色层颜色包不能为空".into()));
    }
    if colors.len() > PAINT_LEDS_PER_PACKET {
        return Err(Error::Protocol(format!(
            "上色层单包 {} 颗，超过 {PAINT_LEDS_PER_PACKET}",
            colors.len()
        )));
    }
    if u16::from(start) + colors.len() as u16 > LOGICAL_LED_COUNT {
        return Err(Error::Protocol(format!(
            "上色层区间 {start}..{} 超出上限 {LOGICAL_LED_COUNT}",
            u16::from(start) + colors.len() as u16
        )));
    }
    let mut payload = Vec::with_capacity(4 + colors.len() * 2);
    payload.extend_from_slice(&[
        SrgbCommand::SetPaintLayer.code(),
        PaintLayerOp::SetColors as u8,
        start,
        colors.len() as u8,
    ]);
    for color in colors {
        payload.push(color.h);
        payload.push(color.s);
    }
    Ok(payload)
}

/// 编码 `0x2F` 清空上色层。
#[must_use]
pub fn encode_paint_clear() -> [u8; 2] {
    [SrgbCommand::SetPaintLayer.code(), PaintLayerOp::Clear as u8]
}

/// 编码 `0x2F` 启停上色层。
#[must_use]
pub fn encode_paint_enable(enabled: bool) -> [u8; 3] {
    [
        SrgbCommand::SetPaintLayer.code(),
        PaintLayerOp::Enable as u8,
        u8::from(enabled),
    ]
}

/// 解码 `0x2F` 响应，返回 `(op, status)`。
pub fn decode_paint_response(response: &[u8]) -> Result<(u8, PaintLayerStatus)> {
    if response.len() != REPORT_SIZE {
        return Err(Error::Protocol(format!(
            "0x2F 响应 {} 字节，期望 {REPORT_SIZE}",
            response.len()
        )));
    }
    if response[0] != SrgbCommand::SetPaintLayer.code() {
        return Err(Error::Protocol(format!(
            "0x2F 响应命令号 {:#04x} 不符",
            response[0]
        )));
    }
    let op = response[1];
    let status = PaintLayerStatus::from_code(response[2])
        .ok_or_else(|| Error::Protocol(format!("0x2F 响应状态 {} 未知", response[2])))?;
    Ok((op, status))
}

/// `0x2D` 的响应状态（`response[3]`）。
///
/// 数值与推流错误码同源：253 = 区间越界，254 = 单包灯数超限。读色只读实际
/// 显示缓冲，不改任何状态，失败时主机重发即可。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LedColorStatus {
    /// 成功。
    Ok = 0,
    /// `start + count > 130`。
    Bounds = 253,
    /// `count > 9`。
    Count = 254,
}

impl LedColorStatus {
    /// 由响应字节反查。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Ok),
            253 => Some(Self::Bounds),
            254 => Some(Self::Count),
            _ => None,
        }
    }
}

/// 一包读色结果：`start` 是逻辑灯下标（固定 130 语义，不随 compact 变）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedColorChunk {
    /// 起始逻辑灯下标。
    pub start: u8,
    /// 本包颜色，最多 9 颗。
    pub colors: Vec<[u8; 3]>,
}

/// 推流错误码：固件回 `[0x24, code, 0, …]`，该包颜色不生效。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SrgbStreamError {
    /// 越界：`start_led + led_count > 上限`。
    LedBounds = 253,
    /// 单包灯数 ≥ 10。
    LedCount = 254,
}

impl SrgbStreamError {
    /// 由响应字节反查。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            253 => Some(Self::LedBounds),
            254 => Some(Self::LedCount),
            _ => None,
        }
    }
}

/// 单包最多推 9 颗灯（`led_count < 10`）。
pub const MAX_LEDS_PER_PACKET: usize = 9;
/// 单包颜色负载上限。
pub const MAX_STREAM_PAYLOAD: usize = MAX_LEDS_PER_PACKET * 3;

/// `0x2C` 的响应状态（`response[2]`）。
///
/// 方向键装饰灯挂在一颗外部灯控芯片上，固件只能靠 D2 的脉冲宽度发命令，
/// 没有读回通道 —— 所以成功只代表「脉冲发出去了」，不代表档位已知。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ArrowLightStatus {
    /// 脉冲已发出，D2 已回到低电平。
    Ok = 0,
    /// 固件不认识这个 action，未发脉冲。
    UnknownAction = 1,
    /// 该键盘没有 `HS_SIDE_LIGHT_MODE_PIN`，未发脉冲。
    Unsupported = 2,
}

impl ArrowLightStatus {
    /// 由响应字节反查；未知状态返回 `None`。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Ok),
            1 => Some(Self::UnknownAction),
            2 => Some(Self::Unsupported),
            _ => None,
        }
    }
}

/// 把命令 + 负载编码成 33 字节写帧：首字节 `0x00`，其余补零。
pub fn encode_write(payload: &[u8]) -> Result<[u8; WRITE_SIZE]> {
    if payload.len() > REPORT_SIZE {
        return Err(Error::Protocol(format!(
            "负载 {} 字节，超过 {REPORT_SIZE}",
            payload.len()
        )));
    }
    if payload.is_empty() {
        return Err(Error::Protocol("写帧缺少命令号".into()));
    }
    let mut frame = [0u8; WRITE_SIZE];
    frame[1..1 + payload.len()].copy_from_slice(payload);
    Ok(frame)
}

/// 校验响应帧：长度 32、`response[0]` 等于请求命令、不是 `0xFE`/`0xFF`。
pub fn validate_response(cmd: u8, response: &[u8]) -> Result<()> {
    if response.len() != REPORT_SIZE {
        return Err(Error::Protocol(format!(
            "响应 {} 字节，期望 {REPORT_SIZE}",
            response.len()
        )));
    }
    match response[0] {
        0xFE => Err(Error::Protocol("固件返回 0xFE（error）".into())),
        0xFF => Err(Error::Protocol("固件返回 0xFF（unhandled）".into())),
        got if got != cmd => Err(Error::Protocol(format!(
            "响应命令号 {got:#04x} 与请求 {cmd:#04x} 不符"
        ))),
        _ => Ok(()),
    }
}

/// 编码一个 `0x24` 推流包：`[0x24, start, count, r0,g0,b0, ...]`。
///
/// 固件单包上限 9 颗灯；颜色数必须与 `count` 一致。
pub fn encode_stream_packet(start: u16, colors: &[[u8; 3]]) -> Result<Vec<u8>> {
    let count =
        u16::try_from(colors.len()).map_err(|_| Error::Protocol("推流颜色数超出 u16".into()))?;
    validate_stream_packet(start, count, LOGICAL_LED_COUNT)?;
    if colors.is_empty() {
        return Err(Error::Protocol("推流包不能为空".into()));
    }
    let mut payload = Vec::with_capacity(3 + colors.len() * 3);
    payload.extend_from_slice(&[SrgbCommand::StreamRgbData.code(), start as u8, count as u8]);
    for color in colors {
        payload.extend_from_slice(color);
    }
    Ok(payload)
}

/// 编码 `0x2B` 的 21 段电平。
#[must_use]
pub fn encode_levels(levels: &[u8; ANCHOR_COUNT as usize]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(1 + levels.len());
    payload.push(SrgbCommand::SetLevels.code());
    payload.extend_from_slice(levels);
    payload
}

/// 编码 `0x2A` 整帧提交。
#[must_use]
pub fn encode_frame_commit() -> [u8; 1] {
    [SrgbCommand::FrameCommit.code()]
}

/// 编码 `0x2C` 方向键装饰灯脉冲：`[0x2C, action]`。
///
/// `action` 只有 0（切下一档，50 ms）和 1（加亮度，100 ms）两个合法值，
/// 取值校验由调用方（[`crate::types::ArrowLightAction`]）保证。
#[must_use]
pub fn encode_arrow_light(action: u8) -> [u8; 2] {
    [SrgbCommand::SetArrowLight.code(), action]
}

/// 编码 `0x2D` 读色请求：`[0x2D, start, count]`。
///
/// `count` 上限与推流同源（9 颗/包）；`start + count ≤ 130`。`count = 0` 合法
/// （固件回空区间），驱动侧的整段读取不会用到它。
pub fn encode_led_colors_query(start: u8, count: u8) -> Result<Vec<u8>> {
    if count as usize > MAX_LEDS_PER_PACKET {
        return Err(Error::Protocol(format!(
            "读色单包 {count} 颗，超过 {MAX_LEDS_PER_PACKET}"
        )));
    }
    if u16::from(start) + u16::from(count) > LOGICAL_LED_COUNT {
        return Err(Error::Protocol(format!(
            "读色区间 {start}..{} 超出上限 {LOGICAL_LED_COUNT}",
            u16::from(start) + u16::from(count)
        )));
    }
    Ok(vec![SrgbCommand::GetLedColors.code(), start, count])
}

/// 解码 `0x2D` 响应。
///
/// 失败分支也回填 `start`/`count`，但驱动侧只关心错误码：调用的区间是主机自己
/// 发的，重算即可。
pub fn decode_led_colors(response: &[u8]) -> Result<LedColorChunk> {
    if response.len() != REPORT_SIZE {
        return Err(Error::Protocol(format!(
            "0x2D 响应 {} 字节，期望 {REPORT_SIZE}",
            response.len()
        )));
    }
    if response[0] != SrgbCommand::GetLedColors.code() {
        return Err(Error::Protocol(format!(
            "0x2D 响应命令号 {:#04x} 不符",
            response[0]
        )));
    }
    let (start, count, status) = (response[1], response[2], response[3]);
    match LedColorStatus::from_code(status) {
        Some(LedColorStatus::Ok) => {}
        Some(LedColorStatus::Bounds) => {
            return Err(Error::Protocol(format!(
                "固件拒绝读色区间 {start}+{count}：超出 {LOGICAL_LED_COUNT}"
            )));
        }
        Some(LedColorStatus::Count) => {
            return Err(Error::Protocol(format!(
                "固件拒绝读色单包 {count} 颗：超过 {MAX_LEDS_PER_PACKET}"
            )));
        }
        None => {
            return Err(Error::Protocol(format!("0x2D 响应状态 {status} 未知")));
        }
    }
    let count = usize::from(count);
    let end = 4 + count * 3;
    let bytes = response
        .get(4..end)
        .ok_or_else(|| Error::Protocol("0x2D 响应过短".into()))?;
    let (colors, _rest) = bytes.as_chunks::<3>();
    Ok(LedColorChunk {
        start,
        colors: colors.to_vec(),
    })
}

/// 解码 `0x2E` 设备状态响应。
///
/// `status = 1` 表示固件是非无线构建（没有 `md_*` 模块），驱动按「不支持」处理，
/// 不把它当成故障。电量只在 `transport == WLS && md_state == CONNECTED` 时可展示：
/// USB 直连时无线模块不在线，固件里的 `md_info.bat` 恒为初值 100。
pub fn decode_device_status(response: &[u8]) -> Result<crate::types::DeviceStatus> {
    use crate::types::{ConnectionKind, DeviceStatus, ModuleState, Transport};

    if response.len() != REPORT_SIZE {
        return Err(Error::Protocol(format!(
            "0x2E 响应 {} 字节，期望 {REPORT_SIZE}",
            response.len()
        )));
    }
    if response[0] != SrgbCommand::GetDeviceStatus.code() {
        return Err(Error::Protocol(format!(
            "0x2E 响应命令号 {:#04x} 不符",
            response[0]
        )));
    }
    match response[1] {
        0 => {}
        1 => {
            return Err(Error::Protocol(
                "该固件没有无线模块，0x2E 不提供电量与连接方式".into(),
            ));
        }
        status => {
            return Err(Error::Protocol(format!("0x2E 响应状态 {status} 未知")));
        }
    }

    let battery = response[2];
    let (connection, bluetooth_channel) = match response[3] {
        0 => (ConnectionKind::Usb, None),
        1..=5 => (ConnectionKind::Bluetooth, Some(response[3])),
        6 => (ConnectionKind::Wireless24, None),
        other => (ConnectionKind::Unknown, Some(other)),
    };
    let transport = match response[4] {
        1 => Transport::Usb,
        2 => Transport::Wireless,
        _ => Transport::None,
    };
    let module = match response[5] {
        1 => ModuleState::Pairing,
        2 => ModuleState::Connected,
        3 => ModuleState::Disconnected,
        4 => ModuleState::Reject,
        _ => ModuleState::None,
    };
    let flags = response[6];
    Ok(DeviceStatus {
        battery,
        connection,
        bluetooth_channel,
        transport,
        module,
        charging: flags & 0b0000_0001 != 0,
        full: flags & 0b0000_0010 != 0,
        srgb_active: flags & 0b0000_0100 != 0,
        compact: flags & 0b0000_1000 != 0,
        levels_valid: flags & 0b0001_0000 != 0,
    })
}

/// 推流包的最小校验：`led_count ≤ 9`，且不越界。
pub fn validate_stream_packet(start: u16, count: u16, limit: u16) -> Result<()> {
    if count as usize > MAX_LEDS_PER_PACKET {
        return Err(Error::Protocol(format!(
            "单包 {count} 灯，超过 {MAX_LEDS_PER_PACKET}"
        )));
    }
    if start.saturating_add(count) > limit {
        return Err(Error::Protocol(format!(
            "推流区间 {start}..{} 超出上限 {limit}",
            start.saturating_add(count)
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_and_sizes() {
        assert_eq!((VENDOR_ID, PRODUCT_ID), (0x342D, 0xE554));
        assert_eq!((USAGE_PAGE, USAGE), (0xFF60, 0x61));
        assert_eq!(WRITE_SIZE, REPORT_SIZE + 1);
    }

    #[test]
    fn index_counts_add_up() {
        assert_eq!(KEY_LED_COUNT + ANCHOR_COUNT, LOGICAL_LED_COUNT);
        assert_eq!(MATRIX_ROWS as u16 * MATRIX_COLS as u16, MATRIX_CELLS);
    }

    #[test]
    fn via_command_round_trips() {
        for code in [
            0x01u8, 0x04, 0x05, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11,
            0x12, 0x13, 0x21,
        ] {
            let cmd = ViaCommand::from_code(code).expect("已知命令");
            assert_eq!(cmd.code(), code);
        }
        assert!(ViaCommand::from_code(0x06).is_none());
        assert!(ViaCommand::from_code(0x22).is_none());
    }

    #[test]
    fn srgb_command_round_trips() {
        for code in 0x21u8..=0x2F {
            let cmd = SrgbCommand::from_code(code).expect("已知命令");
            assert_eq!(cmd.code(), code);
        }
        assert!(SrgbCommand::from_code(0x30).is_none());
    }

    #[test]
    fn led_color_query_bounds() {
        assert_eq!(encode_led_colors_query(0, 9).unwrap(), [0x2D, 0, 9]);
        assert_eq!(encode_led_colors_query(121, 9).unwrap(), [0x2D, 121, 9]);
        assert_eq!(encode_led_colors_query(130, 0).unwrap(), [0x2D, 130, 0]);
        assert!(encode_led_colors_query(0, 10).is_err(), "单包上限 9");
        assert!(encode_led_colors_query(122, 9).is_err(), "122+9 越界");
    }

    #[test]
    fn led_color_response_decodes_echo_and_colors() {
        let mut resp = [0u8; REPORT_SIZE];
        resp[0] = 0x2D;
        resp[1] = 109;
        resp[2] = 2;
        resp[3] = 0;
        resp[4..10].copy_from_slice(&[10, 20, 30, 40, 50, 60]);
        let chunk = decode_led_colors(&resp).unwrap();
        assert_eq!(chunk.start, 109);
        assert_eq!(chunk.colors, vec![[10, 20, 30], [40, 50, 60]]);
    }

    #[test]
    fn led_color_response_reports_firmware_status() {
        let mut resp = [0u8; REPORT_SIZE];
        resp[0] = 0x2D;
        resp[1] = 127;
        resp[2] = 9;
        resp[3] = 253;
        assert!(decode_led_colors(&resp).is_err(), "越界必须报错");
        resp[3] = 254;
        assert!(decode_led_colors(&resp).is_err(), "单包超限必须报错");
        resp[3] = 7;
        assert!(decode_led_colors(&resp).is_err(), "未知状态必须报错");
        resp[0] = 0x2E;
        assert!(decode_led_colors(&resp).is_err(), "命令号不符必须报错");
    }

    #[test]
    fn device_status_decodes_usb_and_wireless() {
        let mut resp = [0u8; REPORT_SIZE];
        resp[0] = 0x2E;
        resp[2] = 100;
        resp[3] = 0;
        resp[4] = 1;
        resp[5] = 3;
        resp[6] = 0b0000_0011;
        let usb = decode_device_status(&resp).unwrap();
        assert_eq!(usb.connection, crate::types::ConnectionKind::Usb);
        assert_eq!(usb.transport, crate::types::Transport::Usb);
        assert!(usb.charging && usb.full);
        assert_eq!(usb.battery_display(), None);

        resp[2] = 78;
        resp[3] = 6;
        resp[4] = 2;
        resp[5] = 2;
        resp[6] = 0b0001_1110;
        let wireless = decode_device_status(&resp).unwrap();
        assert_eq!(
            wireless.connection,
            crate::types::ConnectionKind::Wireless24
        );
        assert_eq!(wireless.battery_display(), Some(78));
        assert!(wireless.srgb_active && wireless.compact && wireless.levels_valid);

        resp[1] = 1;
        assert!(decode_device_status(&resp).is_err(), "非无线构建要报不支持");
    }

    #[test]
    fn vendor_command_conflicts_with_qmk_version() {
        assert_eq!(
            ViaCommand::from_code(0x21).map(ViaCommand::code),
            SrgbCommand::from_code(0x21).map(SrgbCommand::code)
        );
    }

    #[test]
    fn encode_write_prefixes_zero_and_pads() {
        let frame = encode_write(&[0x22]).unwrap();
        assert_eq!(frame.len(), 33);
        assert_eq!(frame[0], 0x00);
        assert_eq!(frame[1], 0x22);
        assert!(frame[2..].iter().all(|b| *b == 0));
    }

    #[test]
    fn encode_write_rejects_oversize_and_empty() {
        assert!(encode_write(&[0; 33]).is_err());
        assert!(encode_write(&[]).is_err());
    }

    #[test]
    fn response_validation_catches_errors() {
        let mut resp = [0u8; REPORT_SIZE];
        resp[0] = 0x12;
        assert!(validate_response(0x12, &resp).is_ok());
        assert!(validate_response(0x13, &resp).is_err());
        resp[0] = 0xFE;
        assert!(validate_response(0xFE, &resp).is_err());
        resp[0] = 0xFF;
        assert!(validate_response(0xFF, &resp).is_err());
        assert!(validate_response(0x12, &resp[..31]).is_err());
    }

    #[test]
    fn stream_packet_bounds() {
        assert!(validate_stream_packet(0, 9, LOGICAL_LED_COUNT).is_ok());
        assert!(validate_stream_packet(121, 9, LOGICAL_LED_COUNT).is_ok());
        assert!(validate_stream_packet(0, 10, LOGICAL_LED_COUNT).is_err());
        assert!(validate_stream_packet(122, 9, LOGICAL_LED_COUNT).is_err());
        assert!(validate_stream_packet(0, 9, ANCHOR_COUNT).is_ok());
        assert!(validate_stream_packet(13, 9, ANCHOR_COUNT).is_err());
    }

    #[test]
    fn stream_frame_encoders_match_wire_format() {
        let colors = [[1, 2, 3], [4, 5, 6]];
        assert_eq!(
            encode_stream_packet(7, &colors).unwrap(),
            vec![0x24, 7, 2, 1, 2, 3, 4, 5, 6]
        );
        assert!(encode_stream_packet(129, &colors).is_err());
        assert!(encode_stream_packet(0, &[[0; 3]; 10]).is_err());

        let levels = [7u8; ANCHOR_COUNT as usize];
        let encoded = encode_levels(&levels);
        assert_eq!(encoded.len(), 22);
        assert_eq!((encoded[0], encoded[21]), (0x2B, 7));
        assert_eq!(encode_frame_commit(), [0x2A]);
    }

    #[test]
    fn paint_layer_encoders_match_wire_format() {
        let mut mask = [0u8; PAINT_MASK_BYTES];
        mask[0] = 0b0000_0101;
        let encoded = encode_paint_mask(&mask).unwrap();
        assert_eq!(encoded.len(), 2 + PAINT_MASK_BYTES);
        assert_eq!((encoded[0], encoded[1]), (0x2F, 0));
        assert_eq!(&encoded[2..], &mask);

        let colors = [HsColor::new(10, 20), HsColor::new(30, 40)];
        let encoded = encode_paint_colors(7, &colors).unwrap();
        assert_eq!(encoded, vec![0x2F, 1, 7, 2, 10, 20, 30, 40]);
        assert!(encode_paint_colors(0, &[]).is_err());
        assert!(encode_paint_colors(0, &[HsColor::new(0, 0); 15]).is_err());
        assert!(encode_paint_colors(129, &colors).is_err(), "129+2 越界");

        assert_eq!(encode_paint_clear(), [0x2F, 2]);
        assert_eq!(encode_paint_enable(true), [0x2F, 3, 1]);
        assert_eq!(encode_paint_enable(false), [0x2F, 3, 0]);

        let mut resp = [0u8; REPORT_SIZE];
        resp[0] = 0x2F;
        resp[1] = 1;
        resp[2] = 0;
        assert_eq!(
            decode_paint_response(&resp).unwrap(),
            (1, PaintLayerStatus::Ok)
        );
        for (code, status) in [
            (253, PaintLayerStatus::Bounds),
            (254, PaintLayerStatus::LedCount),
            (255, PaintLayerStatus::UnknownOp),
        ] {
            resp[2] = code;
            assert_eq!(decode_paint_response(&resp).unwrap().1, status);
        }
        resp[2] = 7;
        assert!(decode_paint_response(&resp).is_err(), "未知状态必须报错");
        resp[0] = 0x2E;
        resp[2] = 0;
        assert!(decode_paint_response(&resp).is_err(), "命令号不符必须报错");
    }

    #[test]
    fn stream_error_codes() {
        assert_eq!(
            SrgbStreamError::from_code(253),
            Some(SrgbStreamError::LedBounds)
        );
        assert_eq!(
            SrgbStreamError::from_code(254),
            Some(SrgbStreamError::LedCount)
        );
        assert_eq!(SrgbStreamError::from_code(255), None);
    }

    #[test]
    fn arrow_light_frame_and_status_codes() {
        assert_eq!(encode_arrow_light(0), [0x2C, 0]);
        assert_eq!(encode_arrow_light(1), [0x2C, 1]);
        assert_eq!(ArrowLightStatus::from_code(0), Some(ArrowLightStatus::Ok));
        assert_eq!(
            ArrowLightStatus::from_code(1),
            Some(ArrowLightStatus::UnknownAction)
        );
        assert_eq!(
            ArrowLightStatus::from_code(2),
            Some(ArrowLightStatus::Unsupported)
        );
        assert_eq!(ArrowLightStatus::from_code(3), None);
    }
}
