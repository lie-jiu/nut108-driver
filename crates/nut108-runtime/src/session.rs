//! 协议会话：把「发一帧、收一帧」翻译成 VIA 事务。
//!
//! 只管协议，不管线程、状态机与租约（那些在 [`crate::actor`]）。
//! 传输层出现 [`nut108_core::Error::Transport`] 时 `alive` 置 false，
//! 上层据此把状态推到 `Disconnected` 而不是继续写。

use nut108_core::error::{Error, Result};
use nut108_core::protocol::{
    DEFAULT_TIMEOUT_MS, LOGICAL_LED_COUNT, SrgbCommand, ViaCommand, encode_write, validate_response,
};
use nut108_core::transport::{HidTransport, TransportInfo};
use nut108_core::types::{DeviceCapabilities, DeviceInfo, FirmwareKind, HsColor, LightingState};

/// 握手结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    /// 设备信息。
    pub info: DeviceInfo,
    /// 能力集合。
    pub capabilities: DeviceCapabilities,
    /// 宏条数（`0x0C`）。
    pub macro_count: u8,
}

/// 一次 VIA 会话。
#[derive(Debug)]
pub struct Session<T: HidTransport> {
    transport: T,
    via_protocol: u16,
    firmware_kind: FirmwareKind,
    alive: bool,
}

impl<T: HidTransport> Session<T> {
    /// 新建会话；此时还没握手。
    #[must_use]
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            via_protocol: 0,
            firmware_kind: FirmwareKind::Unknown,
            alive: true,
        }
    }

    /// 传输层信息。
    #[must_use]
    pub fn transport_info(&self) -> &TransportInfo {
        self.transport.info()
    }

    /// 传输层是否仍然可用。
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.alive
    }

    /// 当前识别的固件分支。
    #[must_use]
    pub fn firmware_kind(&self) -> FirmwareKind {
        self.firmware_kind
    }

    /// 发一帧并校验响应；返回完整 32 字节响应。
    pub fn transact(&mut self, payload: &[u8], timeout_ms: u64) -> Result<Vec<u8>> {
        let frame = encode_write(payload)?;
        if let Err(error) = self.transport.write(&frame) {
            self.alive = false;
            return Err(error);
        }
        match self.transport.read(timeout_ms) {
            Ok(response) => {
                validate_response(payload[0], &response)?;
                Ok(response)
            }
            Err(error) => {
                if matches!(error, Error::Transport(_)) {
                    self.alive = false;
                }
                Err(error)
            }
        }
    }

    /// 标准 VIA 握手：协议版本、层数、宏容量、固件类型。
    pub fn handshake(&mut self) -> Result<Handshake> {
        let protocol =
            self.transact(&[ViaCommand::GetProtocolVersion.code()], DEFAULT_TIMEOUT_MS)?;
        self.via_protocol = u16::from_be_bytes([protocol[1], protocol[2]]);

        let layers = self.transact(&[ViaCommand::GetLayerCount.code()], DEFAULT_TIMEOUT_MS)?[1];
        let macro_count =
            self.transact(&[ViaCommand::MacroGetCount.code()], DEFAULT_TIMEOUT_MS)?[1];
        let buffer = self.transact(&[ViaCommand::MacroGetBufferSize.code()], DEFAULT_TIMEOUT_MS)?;
        let macro_capacity = u16::from_be_bytes([buffer[1], buffer[2]]);

        self.firmware_kind = self.detect_firmware_kind()?;

        let transport = self.transport.info().clone();
        let mut capabilities =
            DeviceCapabilities::v0_1(self.firmware_kind, self.via_protocol, layers);
        capabilities.macro_capacity = macro_capacity;

        Ok(Handshake {
            info: DeviceInfo {
                path: transport.path,
                product_name: transport.product_name,
                vendor_id: transport.vendor_id,
                product_id: transport.product_id,
                serial: transport.serial,
                via_protocol: self.via_protocol,
                firmware_version: None,
                firmware_kind: self.firmware_kind,
            },
            capabilities,
            macro_count,
        })
    }

    /// 识别固件分支。
    ///
    /// `0x28` 只在 SignalRGB 固件里有定义：返回 `[0x28, 2]` 即判定为 SignalRGB。
    /// 原厂固件对未知命令回 `0xFE`/`0xFF` 或干脆不回包，这些情况一律视为 Stock，
    /// **不能**因此让握手失败。
    fn detect_firmware_kind(&mut self) -> Result<FirmwareKind> {
        match self.transact(&[SrgbCommand::GetFirmwareType.code()], DEFAULT_TIMEOUT_MS) {
            Ok(response) => Ok(if response[1] == 2 {
                FirmwareKind::SignalRgb
            } else {
                FirmwareKind::Stock
            }),
            Err(Error::Timeout(_) | Error::Protocol(_)) => Ok(FirmwareKind::Stock),
            Err(other) => Err(other),
        }
    }

    /// 读休眠时间（`0x08 [0,1]` → `resp[3]`）。
    pub fn read_sleep(&mut self) -> Result<u8> {
        let response = self.transact(
            &[ViaCommand::CustomMenuGetValue.code(), 0x00, 0x01],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(response[3])
    }

    /// 写休眠时间（`0x07 [0,1,v]`）。
    pub fn write_sleep(&mut self, seconds: u8) -> Result<()> {
        self.transact(
            &[ViaCommand::CustomMenuSetValue.code(), 0x00, 0x01, seconds],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(())
    }

    /// 读灯效通道（`0x08 [3,1]` → `resp[3]`）。
    pub fn read_brightness(&mut self) -> Result<u8> {
        let response = self.transact(
            &[ViaCommand::CustomMenuGetValue.code(), 0x03, 0x01],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(response[3])
    }

    /// 读单键 HS（`0x08 [0,3,0,row,col]` → `resp[6]=S, resp[7]=H`）。
    pub fn read_key_color(&mut self, row: u8, col: u8) -> Result<HsColor> {
        let response = self.transact(
            &[
                ViaCommand::CustomMenuGetValue.code(),
                0x00,
                0x03,
                0x00,
                row,
                col,
            ],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(HsColor::from_eeprom_bytes([response[6], response[7]]))
    }

    /// 读灯效状态里的亮度/速度（只做 UI 需要的最小集）。
    pub fn read_lighting(&mut self) -> Result<LightingState> {
        let effect = self.transact(
            &[ViaCommand::CustomMenuGetValue.code(), 0x03, 0x02],
            DEFAULT_TIMEOUT_MS,
        )?[3];
        let brightness = self.read_brightness()?;
        let speed = self.transact(
            &[ViaCommand::CustomMenuGetValue.code(), 0x03, 0x03],
            DEFAULT_TIMEOUT_MS,
        )?[3];
        Ok(LightingState {
            effect,
            brightness,
            speed,
            color: HsColor::BLACK,
        })
    }

    /// 灯数上限：SignalRGB + compact 时应为 21，其余 130。
    pub fn logical_led_limit(&self) -> u16 {
        LOGICAL_LED_COUNT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{ScriptedTransport, Step};

    fn happy_script() -> Vec<Step> {
        vec![
            Step::response(0x01, &[(1, 0), (2, 12)]),
            Step::response(0x11, &[(1, 5)]),
            Step::response(0x0C, &[(1, 16)]),
            Step::response(0x0D, &[(1, 1), (2, 0xFE)]),
            Step::response(0x28, &[(1, 2)]),
        ]
    }

    #[test]
    fn handshake_reads_protocol_layers_macros_and_firmware() {
        let mut session = Session::new(ScriptedTransport::new(happy_script()));
        let handshake = session.handshake().expect("握手成功");
        assert_eq!(handshake.info.via_protocol, 12);
        assert_eq!(handshake.info.firmware_kind, FirmwareKind::SignalRgb);
        assert_eq!(handshake.capabilities.layers, 5);
        assert_eq!(handshake.capabilities.macro_capacity, 510);
        assert_eq!(handshake.macro_count, 16);
        assert!(session.is_alive());
    }

    #[test]
    fn unknown_firmware_type_falls_back_to_stock() {
        let script = vec![
            Step::response(0x01, &[(2, 12)]),
            Step::response(0x11, &[(1, 5)]),
            Step::response(0x0C, &[(1, 16)]),
            Step::response(0x0D, &[(1, 1), (2, 0xFE)]),
            Step::Malformed(vec![0xFE, 0, 0, 0]),
        ];
        let mut session = Session::new(ScriptedTransport::new(script));
        let handshake = session.handshake().expect("原厂固件也要能握手");
        assert_eq!(handshake.info.firmware_kind, FirmwareKind::Stock);
    }

    #[test]
    fn missing_firmware_type_response_falls_back_to_stock() {
        let script = vec![
            Step::response(0x01, &[(2, 12)]),
            Step::response(0x11, &[(1, 4)]),
            Step::response(0x0C, &[(1, 16)]),
            Step::response(0x0D, &[(1, 1), (2, 0xFE)]),
            Step::Timeout,
        ];
        let mut session = Session::new(ScriptedTransport::new(script));
        let handshake = session.handshake().expect("超时不算致命");
        assert_eq!(handshake.info.firmware_kind, FirmwareKind::Stock);
    }

    #[test]
    fn wrong_command_number_is_a_protocol_error() {
        let mut session = Session::new(ScriptedTransport::new([Step::response(0x99, &[])]));
        let error = session
            .transact(&[ViaCommand::GetProtocolVersion.code()], 10)
            .unwrap_err();
        assert_eq!(error.code(), "protocol");
    }

    #[test]
    fn short_frame_is_a_protocol_error() {
        let mut session =
            Session::new(ScriptedTransport::new([Step::Malformed(vec![0x01, 0, 12])]));
        let error = session
            .transact(&[ViaCommand::GetProtocolVersion.code()], 10)
            .unwrap_err();
        assert_eq!(error.code(), "protocol");
    }

    #[test]
    fn transport_failure_marks_session_dead() {
        let mut session = Session::new(ScriptedTransport::new([Step::TransportError(
            "unplugged".into(),
        )]));
        let error = session
            .transact(&[ViaCommand::GetProtocolVersion.code()], 10)
            .unwrap_err();
        assert_eq!(error.code(), "transport");
        assert!(!session.is_alive());
    }

    #[test]
    fn timeout_does_not_kill_the_session() {
        let mut session = Session::new(ScriptedTransport::new([Step::Timeout]));
        assert!(session.transact(&[0x01], 5).is_err());
        assert!(session.is_alive());
    }
}
