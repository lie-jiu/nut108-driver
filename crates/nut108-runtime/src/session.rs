//! 协议会话：把「发一帧、收一帧」翻译成 VIA 事务。
//!
//! 只管协议，不管线程、状态机与租约（那些在 [`crate::actor`]）。
//! 传输层出现 [`nut108_core::Error::Transport`] 时 `alive` 置 false，
//! 上层据此把状态推到 `Disconnected` 而不是继续写。

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keymap::{self, bytes_per_layer, decode, encode, layer_offset, plan_chunks};
use nut108_core::protocol::{
    ANCHOR_COUNT, ArrowLightStatus, DEFAULT_TIMEOUT_MS, LOGICAL_LED_COUNT, MAX_LEDS_PER_PACKET,
    PAINT_LEDS_PER_PACKET, PAINT_MASK_BYTES, PaintLayerStatus, REPORT_SIZE, SrgbCommand,
    ViaCommand, WRITE_SIZE, decode_device_status, decode_led_colors, decode_paint_response,
    encode_arrow_light, encode_led_colors_query, encode_paint_clear, encode_paint_colors,
    encode_paint_enable, encode_paint_mask, encode_write, validate_response,
};
use nut108_core::rgb;
use nut108_core::transport::{HidTransport, TransportInfo};
use nut108_core::types::{
    ArrowLightAction, DeviceCapabilities, DeviceInfo, DeviceStatus, FirmwareKind, FirmwareVersion,
    HsColor, Keymap, LightingState,
};

/// 读色流水线的单包等待上限。
///
/// 实测 USB 单包往返 2–5 ms、2.4G 约 20 ms；120 ms 足够覆盖抖动，又比默认
/// 350 ms 少让预览线程干等一个坏包。
const COLOR_READ_TIMEOUT_MS: u64 = 120;

/// 读色流水线窗口上限：最多允许同时有多少包「已发出、未收回」。
///
/// 真机 USB 实测窗口 8 时仍在途 0 掉包（连续 600 帧），整帧从 64 ms 降到 26 ms。
pub const COLOR_READ_WINDOW_MAX: usize = 8;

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

    /// 换一条新传输（重连用）：协议版本与固件分支清零，等下一次握手重新识别。
    ///
    /// 只换句柄，不清上层缓存 —— 设备信息由 actor 在握手成功后整体替换。
    pub fn replace_transport(&mut self, transport: T) {
        self.transport = transport;
        self.via_protocol = 0;
        self.firmware_kind = FirmwareKind::Unknown;
        self.alive = true;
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

    /// 原始收发：发出去，回什么算什么（不校验命令号），用于排查未知 value。
    pub fn raw_transact(&mut self, payload: &[u8], timeout_ms: u64) -> Result<Vec<u8>> {
        let frame = encode_write(payload)?;
        self.transport.write(&frame)?;
        self.transport.read(timeout_ms)
    }

    /// 丢弃设备 / 无线 dongle 里残留的旧响应。
    ///
    /// 2.4G dongle 会缓存上一个进程退出前没被消费的 raw 响应：CLI 每次新开进程，
    /// 下一次打开时可能先读到旧包，表现为「响应命令号 0x26 与请求 0x11 不符」。
    /// 握手前清一遍（最多 8 帧、每帧等 1 ms），长连接不受影响。
    pub fn drain_pending(&mut self) {
        for _ in 0..8 {
            match self.transport.read(1) {
                Ok(_) => continue,
                Err(Error::Transport(_)) => {
                    self.alive = false;
                    break;
                }
                Err(_) => break,
            }
        }
    }

    /// 标准 VIA 握手：协议版本、层数、宏容量、固件类型。
    pub fn handshake(&mut self) -> Result<Handshake> {
        self.drain_pending();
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

        let firmware_version = if self.firmware_kind == FirmwareKind::SignalRgb {
            self.read_firmware_version()?
        } else {
            None
        };
        if let Some(version) = firmware_version {
            capabilities.apply_signalrgb_version(version);
        }

        Ok(Handshake {
            info: DeviceInfo {
                path: transport.path,
                product_name: transport.product_name,
                vendor_id: transport.vendor_id,
                product_id: transport.product_id,
                serial: transport.serial,
                via_protocol: self.via_protocol,
                firmware_version: firmware_version.map(|version| version.to_string()),
                firmware_kind: self.firmware_kind,
            },
            capabilities,
            macro_count,
        })
    }

    /// 读 SignalRGB 固件自有版本（`0x21`）。
    ///
    /// 只有 `0x28` 已确认 SignalRGB 分支时才调用：`0x21` 在原厂固件里是
    /// 语义未确认的厂商命令。超时/协议错误返回 `None`，传输错误仍然上报。
    fn read_firmware_version(&mut self) -> Result<Option<FirmwareVersion>> {
        match self.transact(&[SrgbCommand::GetQmkVersion.code()], DEFAULT_TIMEOUT_MS) {
            Ok(response) => Ok(Some(FirmwareVersion::from_bytes([
                response[1],
                response[2],
                response[3],
            ]))),
            Err(Error::Timeout(_) | Error::Protocol(_)) => Ok(None),
            Err(other) => Err(other),
        }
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

    /// 读单键 HS：`08 00 03 <record> <row> <col>` → `resp[6]=S, resp[7]=H`。
    pub fn read_key_hs(&mut self, record: u8, row: u8, col: u8) -> Result<HsColor> {
        rgb::check_record(record)?;
        let response = self.transact(
            &[
                ViaCommand::CustomMenuGetValue.code(),
                0x00,
                0x03,
                record,
                row,
                col,
            ],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(HsColor::from_eeprom_bytes([response[6], response[7]]))
    }

    /// 批量读 RGB record（26 字节 = 13 格）。**只对记录 0 生效**。
    pub fn read_rgb_chunk(&mut self, offset: u16, len: u8) -> Result<Vec<u8>> {
        if len > rgb::MAX_CHUNK_BYTES {
            return Err(Error::Protocol(format!("RGB 批量 {len} 字节超过 26")));
        }
        let payload = [
            ViaCommand::CustomMenuGetValue.code(),
            0x00,
            0x04,
            (offset >> 8) as u8,
            offset as u8,
            len,
        ];
        let response = self.transact(&payload, DEFAULT_TIMEOUT_MS)?;
        match response.get(6..6 + len as usize) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(Error::Protocol("RGB 批量响应过短".into())),
        }
    }

    /// 读一个记录的 147 格。
    ///
    /// 记录 0 走批量（12 包）；记录 1–3 只能逐格（147 次往返），这是固件限制。
    pub fn read_rgb_record(&mut self, record: u8) -> Result<Vec<HsColor>> {
        rgb::check_record(record)?;
        if record == 0 {
            let mut cells = Vec::with_capacity(rgb::CELLS_PER_RECORD as usize);
            for chunk in rgb::plan_cell_chunks(0, rgb::CELLS_PER_RECORD) {
                let bytes = self.read_rgb_chunk(rgb::cell_offset(chunk.cell), chunk.count * 2)?;
                cells.extend(decode_hs(&bytes)?);
            }
            return Ok(cells);
        }

        let mut cells = Vec::with_capacity(rgb::CELLS_PER_RECORD as usize);
        for cell in 0..rgb::CELLS_PER_RECORD {
            let (row, col) = rgb::cell_to_row_col(cell)?;
            cells.push(self.read_key_hs(record, row, col)?);
        }
        Ok(cells)
    }

    /// 写单格 HS（只允许固件渲染用的记录 0）。
    pub fn write_key_hs(&mut self, record: u8, row: u8, col: u8, color: HsColor) -> Result<()> {
        rgb::check_writable(record)?;
        self.transact(
            &[
                ViaCommand::CustomMenuSetValue.code(),
                0x00,
                0x03,
                record,
                row,
                col,
                // EEPROM 顺序是 [S, H]：读回 resp[6]=S、resp[7]=H（官方 JS 同样映射）
                color.s,
                color.h,
            ],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(())
    }

    /// 保存逐键颜色到 EEPROM（`07 00 02 00`）。
    pub fn save_rgb_record(&mut self) -> Result<()> {
        self.transact(
            &[ViaCommand::CustomMenuSetValue.code(), 0x00, 0x02, 0x00],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(())
    }

    /// 读灯效状态（通道 3：效果/亮度/速度/颜色）。
    pub fn read_lighting(&mut self) -> Result<LightingState> {
        let effect = self.read_channel3(0x02)?;
        let brightness = self.read_channel3(0x01)?;
        let speed = self.read_channel3(0x03)?;
        let response = self.transact(
            &[ViaCommand::CustomMenuGetValue.code(), 0x03, 0x04],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(LightingState {
            effect,
            brightness,
            speed,
            // 颜色帧回显三字节命令头（08 03 04），H/S 在 response[3]/[4]。
            // 之前误读 response[2]/[3] 把命令号 04 当 H、真 H 当 S。
            color: HsColor::new(response[3], response[4]),
        })
    }

    fn read_channel3(&mut self, value: u8) -> Result<u8> {
        let response = self.transact(
            &[ViaCommand::CustomMenuGetValue.code(), 0x03, value],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(response[3])
    }

    /// 写灯效字段（`07 03 <value> ...`）。
    pub fn write_lighting(&mut self, state: LightingState, save: bool) -> Result<()> {
        let set = ViaCommand::CustomMenuSetValue.code();
        self.transact(&[set, 0x03, 0x02, state.effect], DEFAULT_TIMEOUT_MS)?;
        self.transact(&[set, 0x03, 0x01, state.brightness], DEFAULT_TIMEOUT_MS)?;
        self.transact(&[set, 0x03, 0x03, state.speed], DEFAULT_TIMEOUT_MS)?;
        self.transact(
            &[set, 0x03, 0x04, state.color.h, state.color.s],
            DEFAULT_TIMEOUT_MS,
        )?;
        if save {
            self.transact(
                &[ViaCommand::CustomMenuSave.code(), 0x03],
                DEFAULT_TIMEOUT_MS,
            )?;
        }
        Ok(())
    }

    /// 接管灯效（`0x25`）。
    pub fn enable_stream(&mut self) -> Result<()> {
        self.transact(&[SrgbCommand::SetModeEnable.code()], DEFAULT_TIMEOUT_MS)?;
        Ok(())
    }

    /// 交还固件灯效（`0x26`）。
    pub fn disable_stream(&mut self) -> Result<()> {
        self.transact(&[SrgbCommand::SetModeDisable.code()], DEFAULT_TIMEOUT_MS)?;
        Ok(())
    }

    /// 开关 compact；返回固件是否确认。
    pub fn set_compact(&mut self, on: bool) -> Result<bool> {
        let response = self.transact(
            &[SrgbCommand::SetCompact.code(), u8::from(on)],
            DEFAULT_TIMEOUT_MS,
        )?;
        Ok(response[0] == SrgbCommand::SetCompact.code())
    }

    /// 写一整帧：`0x24`×N →（可选）`0x2B` →（可选）`0x2A`。
    ///
    /// 三个命令都没有成功响应，错误帧异步返回 `[0x24, code, ...]`。写完立刻
    /// 非阻塞排空一次，把本帧的错误尽早暴露给调用方；actor 串行持有传输，
    /// 不会和普通查询的响应混淆。
    pub fn write_stream_frame(
        &mut self,
        colors: &[[u8; 3]],
        levels: Option<&[u8; ANCHOR_COUNT as usize]>,
        commit: bool,
    ) -> Result<usize> {
        if colors.is_empty() || colors.len() > LOGICAL_LED_COUNT as usize {
            return Err(Error::Protocol(format!(
                "推流颜色数 {} 不在 1..={LOGICAL_LED_COUNT}",
                colors.len()
            )));
        }
        let mut writes = 0;
        for (index, chunk) in colors.chunks(MAX_LEDS_PER_PACKET).enumerate() {
            let start = index * MAX_LEDS_PER_PACKET;
            // 直接按 `encode_write(encode_stream_packet(..))` 的字节布局写栈帧：
            // 本路径 colors ≤ 130、chunk ≤ 9、start + count ≤ 130、payload ≤ 30，
            // 两个编码函数里的长度/边界/空负载分支全都不可达，字节完全相同。
            let mut frame = [0u8; WRITE_SIZE];
            frame[1] = SrgbCommand::StreamRgbData.code();
            frame[2] = start as u8;
            frame[3] = chunk.len() as u8;
            for (offset, color) in chunk.iter().enumerate() {
                frame[4 + offset * 3..7 + offset * 3].copy_from_slice(color);
            }
            self.write_frame(&frame)?;
            writes += 1;
        }
        if let Some(levels) = levels {
            // 同上：`0x2B` + 21 段电平 = 22 字节，远小于一帧。
            let mut frame = [0u8; WRITE_SIZE];
            frame[1] = SrgbCommand::SetLevels.code();
            frame[2..2 + levels.len()].copy_from_slice(levels);
            self.write_frame(&frame)?;
            writes += 1;
        }
        if commit {
            let mut frame = [0u8; WRITE_SIZE];
            frame[1] = SrgbCommand::FrameCommit.code();
            self.write_frame(&frame)?;
            writes += 1;
        }
        self.drain_stream_errors()?;
        Ok(writes)
    }

    /// 写一整帧；失败语义与原 `write_no_response` 一致（传输错误即判死）。
    fn write_frame(&mut self, frame: &[u8; WRITE_SIZE]) -> Result<()> {
        if let Err(error) = self.transport.write(frame) {
            self.alive = false;
            return Err(error);
        }
        Ok(())
    }

    /// 非阻塞读取流式错误帧。任何非超时结果都必须被解释，不能静默丢弃。
    ///
    /// 每帧最多解析一包：错误帧没有序号，多读只会把下一帧的响应提前消费；
    /// 残留错误留给下一帧的这次检查。
    fn drain_stream_errors(&mut self) -> Result<()> {
        match self.transport.read(0) {
            Ok(response) => {
                if response.len() != REPORT_SIZE {
                    return Err(Error::Protocol(format!(
                        "流式响应 {} 字节，期望 {REPORT_SIZE}",
                        response.len()
                    )));
                }
                match response[0] {
                    0x24 => {
                        let code = response[1];
                        Err(Error::Protocol(format!("固件拒绝推流包：错误码 {code}")))
                    }
                    0xFE => Err(Error::Protocol("固件返回 0xFE（error）".into())),
                    0xFF => Err(Error::Protocol("固件返回 0xFF（unhandled）".into())),
                    other => Err(Error::Protocol(format!(
                        "推流期间出现非预期响应 {other:#04x}"
                    ))),
                }
            }
            Err(Error::Timeout(_)) => Ok(()),
            Err(error) => {
                if matches!(error, Error::Transport(_)) {
                    self.alive = false;
                }
                Err(error)
            }
        }
    }

    /// 灯数上限：SignalRGB + compact 时应为 21，其余 130。
    pub fn logical_led_limit(&self) -> u16 {
        LOGICAL_LED_COUNT
    }

    /// 发一次方向键装饰灯脉冲（`0x2C`）。
    ///
    /// 固件同步等到脉冲结束才回响应（50 ms / 100 ms），所以这一来一回比普通
    /// 查询慢，但仍在默认超时之内。成功只代表「脉冲发出去了」：外部灯控芯片
    /// 没有读回通道，当前档位依旧未知。
    pub fn pulse_arrow_light(&mut self, action: ArrowLightAction) -> Result<()> {
        let response = self.transact(&encode_arrow_light(action.code()), DEFAULT_TIMEOUT_MS)?;
        match ArrowLightStatus::from_code(response[2]) {
            Some(ArrowLightStatus::Ok) => Ok(()),
            Some(ArrowLightStatus::UnknownAction) => Err(Error::Protocol(format!(
                "固件不认识方向键装饰灯动作 {}（{}）",
                action.code(),
                action.label()
            ))),
            Some(ArrowLightStatus::Unsupported) => Err(Error::Protocol(
                "该键盘没有方向键装饰灯控制脚，0x2C 不适用".into(),
            )),
            None => Err(Error::Protocol(format!(
                "0x2C 响应状态 {} 未知",
                response[2]
            ))),
        }
    }

    /// 写入上色层（`0x2F`，69.2.0 起）。
    ///
    /// mask 是 130 个逻辑灯位的 17 字节位图；colors 是同一套逻辑序的 130 个
    /// H/S。只写固件 RAM，不碰 EEPROM。颜色按每包 14 颗拆包。
    pub fn apply_paint_layer(
        &mut self,
        mask: &[u8],
        colors: &[HsColor],
        enabled: bool,
    ) -> Result<()> {
        if mask.len() != PAINT_MASK_BYTES {
            return Err(Error::Protocol(format!(
                "上色层 mask 需要 {PAINT_MASK_BYTES} 字节，收到 {}",
                mask.len()
            )));
        }
        // 130 位之后没有灯位；高 6 位必须为 0，避免主机把越界位误发给固件。
        if mask[PAINT_MASK_BYTES - 1] & 0b1111_1100 != 0 {
            return Err(Error::Protocol("上色层 mask 超出 130 个灯位".into()));
        }
        if colors.len() != LOGICAL_LED_COUNT as usize {
            return Err(Error::Protocol(format!(
                "上色层颜色需要 {LOGICAL_LED_COUNT} 颗，收到 {}",
                colors.len()
            )));
        }

        self.paint_transact(&encode_paint_mask(mask)?, 0)?;
        for (index, chunk) in colors.chunks(PAINT_LEDS_PER_PACKET).enumerate() {
            let start = (index * PAINT_LEDS_PER_PACKET) as u8;
            self.paint_transact(&encode_paint_colors(start, chunk)?, 1)?;
        }
        self.paint_transact(&encode_paint_enable(enabled), 3)?;
        Ok(())
    }

    /// 清空固件里的上色层，并把图层开关恢复到 `enabled`。
    ///
    /// 固件 `CLEAR` 会把图层重新置为启用，这里显式补一帧 `ENABLE`，
    /// 不让主机侧开关状态依赖 UI 后续补发。
    pub fn clear_paint_layer(&mut self, enabled: bool) -> Result<()> {
        self.paint_transact(&encode_paint_clear(), 2)?;
        self.paint_transact(&encode_paint_enable(enabled), 3)
    }

    fn paint_transact(&mut self, payload: &[u8], expected_op: u8) -> Result<()> {
        let response = self.transact(payload, DEFAULT_TIMEOUT_MS)?;
        let (op, status) = decode_paint_response(&response)?;
        if op != expected_op {
            return Err(Error::Protocol(format!(
                "0x2F 响应子操作 {op} 与请求 {expected_op} 不符"
            )));
        }
        match status {
            PaintLayerStatus::Ok => Ok(()),
            PaintLayerStatus::Bounds => Err(Error::Protocol("上色层区间越界".into())),
            PaintLayerStatus::LedCount => Err(Error::Protocol("上色层单包数量超限".into())),
            PaintLayerStatus::UnknownOp => Err(Error::Protocol("固件不认识该上色层子操作".into())),
        }
    }

    /// VIA 协议版本；`>= 8` 才能用批量 keymap 命令。
    #[must_use]
    pub fn via_protocol(&self) -> u16 {
        self.via_protocol
    }

    /// 读设备状态（`0x2E`，固件 69.1.0 起）。
    ///
    /// 电量、连接方式与接管标志一包返回。固件会自己补一次 `INQVOL`（节流 1 s），
    /// 所以接管期间（`housekeeping_task_user` 被短路）也能拿到新值。
    pub fn device_status(&mut self) -> Result<DeviceStatus> {
        let response = self.transact(&[SrgbCommand::GetDeviceStatus.code()], DEFAULT_TIMEOUT_MS)?;
        decode_device_status(&response)
    }

    /// 读一段当前灯色（`0x2D`，单包最多 9 颗，索引固定 130 语义）。
    pub fn read_led_colors(&mut self, start: u8, count: u8) -> Result<Vec<[u8; 3]>> {
        let payload = encode_led_colors_query(start, count)?;
        let response = self.transact(&payload, DEFAULT_TIMEOUT_MS)?;
        Ok(decode_led_colors(&response)?.colors)
    }

    /// 读全部 130 颗当前灯色（15 包，一包一发一收）。
    ///
    /// 只读预览用途：USB 约 15 ms，2.4G 实测约 305 ms。**不要放进 30 fps 推流
    /// 路径**——15 包查询会打乱 `0x24` → `0x2A` 的帧序，律动期间由上层禁用。
    ///
    /// 逐键、低频、对延迟不敏感的场景走这条；要帧率用
    /// [`Self::read_all_led_colors_pipelined`]。
    pub fn read_all_led_colors(&mut self) -> Result<Vec<[u8; 3]>> {
        self.read_all_led_colors_with(1, DEFAULT_TIMEOUT_MS)
    }

    /// 读全部 130 颗当前灯色，允许先发后收（流水线）。
    ///
    /// `window` 是在途未完成包数上限：1 等价于一包一发一收，8 是实测上限。
    /// 15 包里有 8 包在途时，USB 整帧从 64 ms 降到 26 ms（约 38 fps）。
    ///
    /// 响应按发帧顺序回，所以只需校验每包回显的 `start` 与请求一致：一旦对不上
    /// （上一帧迟到的包、固件丢包）就丢掉剩余在途响应并返回错误，让上层丢帧重来，
    /// 不会把错位的颜色拼进同一帧。
    pub fn read_all_led_colors_pipelined(&mut self, window: usize) -> Result<Vec<[u8; 3]>> {
        self.read_all_led_colors_with(
            window.clamp(1, COLOR_READ_WINDOW_MAX),
            COLOR_READ_TIMEOUT_MS,
        )
    }

    fn read_all_led_colors_with(&mut self, window: usize, timeout_ms: u64) -> Result<Vec<[u8; 3]>> {
        let plan = COLOR_READ_PLAN;
        let mut colors = Vec::with_capacity(LOGICAL_LED_COUNT as usize);
        let mut sent = 0usize;
        let mut received = 0usize;
        while received < plan.len() {
            while sent < plan.len() && sent - received < window {
                let (start, count) = plan[sent];
                let payload = encode_led_colors_query(start, count)?;
                let frame = encode_write(&payload)?;
                if let Err(error) = self.transport.write(&frame) {
                    self.alive = false;
                    return Err(error);
                }
                sent += 1;
            }
            let (start, count) = plan[received];
            let response = match self.transport.read(timeout_ms) {
                Ok(response) => response,
                Err(error) => {
                    if matches!(error, Error::Transport(_)) {
                        self.alive = false;
                    } else {
                        self.discard_responses(sent - received);
                    }
                    return Err(error);
                }
            };
            match decode_led_colors(&response) {
                Ok(chunk) if chunk.start == start && chunk.colors.len() == usize::from(count) => {
                    colors.extend(chunk.colors);
                }
                Ok(chunk) => {
                    self.discard_responses(sent - received);
                    return Err(Error::Protocol(format!(
                        "读色响应区间 {}（{} 颗）与请求 {start}+{count} 不符",
                        chunk.start,
                        chunk.colors.len()
                    )));
                }
                Err(error) => {
                    self.discard_responses(sent - received);
                    return Err(error);
                }
            }
            received += 1;
        }
        Ok(colors)
    }

    /// 丢掉还在路上的读色响应，避免它们被下一个命令当成自己的回包。
    ///
    /// 只在出错路径用：先按在途包数收，再多收两包兜底迟到的；收到超时就停。
    fn discard_responses(&mut self, outstanding: usize) {
        for _ in 0..outstanding.max(1) + 2 {
            if self.transport.read(5).is_err() {
                break;
            }
        }
    }

    /// 读一段 keymap 缓冲（`0x12`），返回 `len` 字节。
    pub fn read_keymap_chunk(&mut self, offset: u32, len: u8) -> Result<Vec<u8>> {
        if len as usize > keymap::MAX_CHUNK_BYTES {
            return Err(Error::Protocol(format!("分块 {len} 字节超过 28")));
        }
        let payload = [
            ViaCommand::DynamicKeymapGetBuffer.code(),
            (offset >> 8) as u8,
            offset as u8,
            len,
        ];
        let response = self.transact(&payload, DEFAULT_TIMEOUT_MS)?;
        let end = 4 + len as usize;
        match response.get(4..end) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(Error::Protocol("keymap 响应过短".into())),
        }
    }

    /// 写一段 keymap 缓冲（`0x13`）。
    pub fn write_keymap_chunk(&mut self, offset: u32, bytes: &[u8]) -> Result<()> {
        if bytes.len() > keymap::MAX_CHUNK_BYTES {
            return Err(Error::Protocol(format!("分块 {} 字节超过 28", bytes.len())));
        }
        // 栈上拼 payload：4 字节头 + ≤28 字节数据 = ≤32，正好一帧，不再分配 Vec。
        let mut payload = [0u8; 4 + keymap::MAX_CHUNK_BYTES];
        payload[0] = ViaCommand::DynamicKeymapSetBuffer.code();
        payload[1] = (offset >> 8) as u8;
        payload[2] = offset as u8;
        payload[3] = bytes.len() as u8;
        payload[4..4 + bytes.len()].copy_from_slice(bytes);
        self.transact(&payload[..4 + bytes.len()], DEFAULT_TIMEOUT_MS)?;
        Ok(())
    }

    /// 读一层键位：协议 <8 或 `fast == false` 时退回逐键读。
    pub fn read_layer(
        &mut self,
        layer: u8,
        rows: u8,
        cols: u8,
        fast: bool,
    ) -> Result<Vec<Keycode>> {
        if fast && self.via_protocol >= 8 {
            self.read_layer_fast(layer, rows, cols)
        } else {
            self.read_layer_slow(layer, rows, cols)
        }
    }

    fn read_layer_fast(&mut self, layer: u8, rows: u8, cols: u8) -> Result<Vec<Keycode>> {
        let base = layer_offset(layer, rows, cols);
        let total = bytes_per_layer(rows, cols);
        let mut bytes = Vec::with_capacity(total);
        for chunk in plan_chunks(base, total) {
            bytes.extend_from_slice(&self.read_keymap_chunk(chunk.offset, chunk.len)?);
        }
        decode(&bytes)
    }

    fn read_layer_slow(&mut self, layer: u8, rows: u8, cols: u8) -> Result<Vec<Keycode>> {
        let mut keys = Vec::with_capacity(rows as usize * cols as usize);
        for row in 0..rows {
            for col in 0..cols {
                let response = self.transact(
                    &[ViaCommand::DynamicKeymapGetKeycode.code(), layer, row, col],
                    DEFAULT_TIMEOUT_MS,
                )?;
                keys.push(Keycode::new(u16::from_be_bytes([response[4], response[5]])));
            }
        }
        Ok(keys)
    }

    /// 读全部层。
    pub fn read_keymap(&mut self, layers: u8, rows: u8, cols: u8, fast: bool) -> Result<Keymap> {
        let mut keycodes = Vec::with_capacity(layers as usize * rows as usize * cols as usize);
        for layer in 0..layers {
            let layer_keys = self.read_layer(layer, rows, cols, fast)?;
            keycodes.extend(layer_keys.iter().map(|key| key.raw()));
        }
        Ok(Keymap {
            layers,
            rows,
            cols,
            keycodes,
        })
    }

    /// 写一层键位（批量）。
    pub fn write_layer(&mut self, layer: u8, keys: &[Keycode], rows: u8, cols: u8) -> Result<()> {
        let expected = rows as usize * cols as usize;
        if keys.len() != expected {
            return Err(Error::Protocol(format!(
                "一层应有 {expected} 个键码，收到 {}",
                keys.len()
            )));
        }
        let bytes = encode(keys);
        let base = layer_offset(layer, rows, cols);
        for chunk in plan_chunks(base, bytes.len()) {
            let start = (chunk.offset - base) as usize;
            let end = start + chunk.len as usize;
            self.write_keymap_chunk(chunk.offset, &bytes[start..end])?;
        }
        Ok(())
    }

    /// 读一段宏缓冲（`0x0E`），返回 `len` 字节。
    pub fn read_macro_chunk(&mut self, offset: u16, len: u8) -> Result<Vec<u8>> {
        if len as usize > keymap::MAX_CHUNK_BYTES {
            return Err(Error::Protocol(format!("宏分块 {len} 字节超过 28")));
        }
        let payload = [
            ViaCommand::MacroGetBuffer.code(),
            (offset >> 8) as u8,
            offset as u8,
            len,
        ];
        let response = self.transact(&payload, DEFAULT_TIMEOUT_MS)?;
        match response.get(4..4 + len as usize) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => Err(Error::Protocol("宏响应过短".into())),
        }
    }

    /// 按设备容量读满整个宏缓冲。
    pub fn read_macro_buffer(&mut self, capacity: u16) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(capacity as usize);
        let mut offset = 0u16;
        while offset < capacity {
            let len = (capacity - offset).min(keymap::MAX_CHUNK_BYTES as u16) as u8;
            bytes.extend_from_slice(&self.read_macro_chunk(offset, len)?);
            offset += u16::from(len);
        }
        Ok(bytes)
    }

    /// 清空宏缓冲（`0x10`）。
    pub fn reset_macros(&mut self) -> Result<()> {
        self.transact(&[ViaCommand::MacroReset.code()], DEFAULT_TIMEOUT_MS)?;
        Ok(())
    }

    /// 写宏缓冲。顺序与固件守卫一致：
    /// `0x10` 清空 → `cap-1` 写 `0xFF` 哨兵 → 28 字节分块写正文 → `cap-1` 写 `0x00` 收尾。
    ///
    /// 最后一步不能省：缓冲末字节非 0 时固件会拒绝发送任何宏。
    pub fn write_macro_buffer(&mut self, bytes: &[u8], capacity: u16) -> Result<()> {
        if bytes.len() > capacity as usize {
            return Err(Error::Profile(format!(
                "宏内容 {} 字节，超过设备容量 {capacity}",
                bytes.len()
            )));
        }
        self.reset_macros()?;

        let sentinel = capacity - 1;
        self.write_macro_chunk(sentinel, &[0xFF])?;
        for chunk in plan_chunks(0, bytes.len()) {
            let start = chunk.offset as usize;
            let end = start + chunk.len as usize;
            self.write_macro_chunk(chunk.offset as u16, &bytes[start..end])?;
        }
        self.write_macro_chunk(sentinel, &[0x00])?;
        Ok(())
    }

    fn write_macro_chunk(&mut self, offset: u16, bytes: &[u8]) -> Result<()> {
        if bytes.len() > keymap::MAX_CHUNK_BYTES {
            return Err(Error::Protocol(format!(
                "宏分块 {} 字节超过 28",
                bytes.len()
            )));
        }
        // 同 keymap 分块：4 字节头 + ≤28 字节数据，栈数组直接给 transact。
        let mut payload = [0u8; 4 + keymap::MAX_CHUNK_BYTES];
        payload[0] = ViaCommand::MacroSetBuffer.code();
        payload[1] = (offset >> 8) as u8;
        payload[2] = offset as u8;
        payload[3] = bytes.len() as u8;
        payload[4..4 + bytes.len()].copy_from_slice(bytes);
        self.transact(&payload[..4 + bytes.len()], DEFAULT_TIMEOUT_MS)?;
        Ok(())
    }

    /// 写一层并读回比对；返回差异（空 = 一致）。
    pub fn write_layer_verified(
        &mut self,
        layer: u8,
        keys: &[Keycode],
        rows: u8,
        cols: u8,
        fast: bool,
    ) -> Result<Vec<keymap::KeyDiff>> {
        self.write_layer(layer, keys, rows, cols)?;
        let readback = self.read_layer(layer, rows, cols, fast)?;
        keymap::diff(keys, &readback)
    }
}

/// 130 颗逻辑灯的读色分页：`(start, count)`，14 包 × 9 颗 + 末页 4 颗。
///
/// 固定表而不是每次现算：回读预览 30 fps 时每帧都要这份计划。
const COLOR_READ_PLAN: [(u8, u8); 15] = [
    (0, 9),
    (9, 9),
    (18, 9),
    (27, 9),
    (36, 9),
    (45, 9),
    (54, 9),
    (63, 9),
    (72, 9),
    (81, 9),
    (90, 9),
    (99, 9),
    (108, 9),
    (117, 9),
    (126, 4),
];

/// 编译期守住「表覆盖全部逻辑灯」：改 `LOGICAL_LED_COUNT` 或分页上限时这里先炸。
const _: () = {
    let mut index = 0;
    let mut total = 0usize;
    while index < COLOR_READ_PLAN.len() {
        assert!(COLOR_READ_PLAN[index].1 as usize <= MAX_LEDS_PER_PACKET);
        total += COLOR_READ_PLAN[index].1 as usize;
        index += 1;
    }
    assert!(total == LOGICAL_LED_COUNT as usize);
};

/// 26 字节 `[S,H]` 序列 → HS 列表。
fn decode_hs(bytes: &[u8]) -> Result<Vec<HsColor>> {
    if !bytes.len().is_multiple_of(2) {
        return Err(Error::Protocol("RGB 批量字节数为奇数".into()));
    }
    Ok(bytes
        .chunks(2)
        .map(|pair| HsColor::from_eeprom_bytes([pair[0], pair[1]]))
        .collect())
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
            Step::response(0x21, &[(1, 69), (2, 0), (3, 2)]),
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
        assert_eq!(handshake.info.firmware_version.as_deref(), Some("69.0.2"));
        assert_eq!(
            handshake.capabilities.firmware_version,
            Some(FirmwareVersion(69, 0, 2))
        );
        assert!(handshake.capabilities.supports_compact);
        assert!(handshake.capabilities.supports_frame_commit);
        assert!(handshake.capabilities.supports_levels);
        assert!(
            !handshake.capabilities.supports_arrow_light,
            "69.0.2 没有 0x2C"
        );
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
    fn read_lighting_decodes_hs_from_response_3_and_4() {
        // 通道 3 四帧：效果 02、亮度 01、速度 03、颜色 04。
        // 颜色帧回显命令头 `08 03 04`，真 H/S 在 [3]/[4]，不是 [2]/[3]。
        let script = vec![
            Step::response(0x08, &[(3, 43)]),                         // effect
            Step::response(0x08, &[(3, 117)]),                        // brightness
            Step::response(0x08, &[(3, 175)]),                        // speed
            Step::response(0x08, &[(2, 0x04), (3, 0x21), (4, 0xFF)]), // H=33 S=255
        ];
        let mut session = Session::new(ScriptedTransport::new(script));
        let state = session.read_lighting().expect("灯效读取成功");
        assert_eq!(state.effect, 43);
        assert_eq!(state.brightness, 117);
        assert_eq!(state.speed, 175);
        assert_eq!((state.color.h, state.color.s), (33, 255));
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

    #[derive(Debug)]
    struct StreamingTransport {
        info: TransportInfo,
        reads: std::collections::VecDeque<Option<Vec<u8>>>,
        written: Vec<[u8; nut108_core::protocol::WRITE_SIZE]>,
    }

    impl StreamingTransport {
        fn new(reads: impl IntoIterator<Item = Option<Vec<u8>>>) -> Self {
            Self {
                info: TransportInfo::new("fake://stream", "NUT108 (fake)", 0x342D, 0xE554, 1),
                reads: reads.into_iter().collect(),
                written: Vec::new(),
            }
        }
    }

    impl HidTransport for StreamingTransport {
        fn info(&self) -> &TransportInfo {
            &self.info
        }

        fn write(&mut self, frame: &[u8; nut108_core::protocol::WRITE_SIZE]) -> Result<()> {
            self.written.push(*frame);
            Ok(())
        }

        fn read(&mut self, timeout_ms: u64) -> Result<Vec<u8>> {
            match self.reads.pop_front().flatten() {
                Some(bytes) => Ok(bytes),
                None => Err(Error::Timeout(timeout_ms)),
            }
        }
    }

    #[test]
    fn compact_stream_frame_is_stream_levels_commit_in_order() {
        let mut session = Session::new(StreamingTransport::new([]));
        // 先构造，再取回传输检查字节
        let colors = [[1u8, 2, 3]; ANCHOR_COUNT as usize];
        let levels = [9u8; ANCHOR_COUNT as usize];
        let writes = session
            .write_stream_frame(&colors, Some(&levels), true)
            .expect("帧写入成功");
        assert_eq!(writes, 5);
        let transport = session.transport;
        let cmds: Vec<u8> = transport.written.iter().map(|frame| frame[1]).collect();
        assert_eq!(cmds, [0x24, 0x24, 0x24, 0x2B, 0x2A]);
        assert_eq!((transport.written[0][2], transport.written[0][3]), (0, 9));
        assert_eq!((transport.written[1][2], transport.written[1][3]), (9, 9));
        assert_eq!((transport.written[2][2], transport.written[2][3]), (18, 3));
        assert_eq!(transport.written[3][1 + 21], 9);
    }

    #[test]
    fn full_stream_frame_uses_fifteen_packets() {
        let mut session = Session::new(StreamingTransport::new([]));
        let colors = [[7u8, 8, 9]; LOGICAL_LED_COUNT as usize];
        let writes = session.write_stream_frame(&colors, None, true).unwrap();
        assert_eq!(writes, 16, "15 个颜色包 + 1 个提交");
    }

    /// 栈帧快路径必须与公共 `encode_write(encode_stream_packet(..))` 逐字节一致。
    #[test]
    fn stream_frames_match_public_encoders() {
        let colors: Vec<[u8; 3]> = (0..LOGICAL_LED_COUNT)
            .map(|index| [index as u8, (index * 2) as u8, (index * 3) as u8])
            .collect();
        let levels = [17u8; ANCHOR_COUNT as usize];
        let mut session = Session::new(StreamingTransport::new([]));
        session
            .write_stream_frame(&colors, Some(&levels), true)
            .expect("帧写入成功");
        let written = session.transport.written;

        let mut expected = Vec::new();
        for (index, chunk) in colors.chunks(MAX_LEDS_PER_PACKET).enumerate() {
            let payload = nut108_core::protocol::encode_stream_packet(
                (index * MAX_LEDS_PER_PACKET) as u16,
                chunk,
            )
            .unwrap();
            expected.push(encode_write(&payload).unwrap());
        }
        expected.push(encode_write(&nut108_core::protocol::encode_levels(&levels)).unwrap());
        expected.push(encode_write(&nut108_core::protocol::encode_frame_commit()).unwrap());

        assert_eq!(written.len(), expected.len());
        for (index, (got, want)) in written.iter().zip(expected.iter()).enumerate() {
            assert_eq!(got, want, "第 {index} 帧");
        }
    }

    #[test]
    fn asynchronous_stream_error_is_reported() {
        let mut error = vec![0u8; REPORT_SIZE];
        error[..2].copy_from_slice(&[0x24, 253]);
        let mut session = Session::new(StreamingTransport::new([Some(error)]));
        let error = session
            .write_stream_frame(&[[1, 2, 3]], None, false)
            .unwrap_err();
        assert_eq!(error.code(), "protocol");
        assert!(error.to_string().contains("253"));
    }

    #[test]
    fn paint_layer_splits_colors_and_checks_status() {
        let mut script = vec![Step::response(0x2F, &[(1, 0), (2, 0)])];
        for _ in 0..10 {
            script.push(Step::response(0x2F, &[(1, 1), (2, 0)]));
        }
        script.push(Step::response(0x2F, &[(1, 3), (2, 0)]));

        let mut session = Session::new(ScriptedTransport::new(script));
        let colors = vec![HsColor::new(9, 8); 130];
        let mut mask = [0u8; PAINT_MASK_BYTES];
        mask[0] = 1;
        session
            .apply_paint_layer(&mask, &colors, true)
            .expect("上色层写入成功");

        let written = session.transport.written();
        assert_eq!(written.len(), 12, "1 mask + 10 color + 1 enable");
        assert_eq!(&written[0][1..3], &[0x2F, 0]);
        assert_eq!(&written[1][1..5], &[0x2F, 1, 0, 14]);
        assert_eq!(&written[10][1..5], &[0x2F, 1, 126, 4]);
        assert_eq!(&written[11][1..4], &[0x2F, 3, 1]);
    }

    #[test]
    fn clear_paint_layer_restores_enable_state() {
        let script = vec![
            Step::response(0x2F, &[(1, 2), (2, 0)]),
            Step::response(0x2F, &[(1, 3), (2, 0)]),
        ];
        let mut session = Session::new(ScriptedTransport::new(script));
        session.clear_paint_layer(true).expect("清空并恢复启用");

        let written = session.transport.written();
        assert_eq!(written.len(), 2, "CLEAR + ENABLE");
        assert_eq!(&written[0][1..3], &[0x2F, 2]);
        assert_eq!(&written[1][1..4], &[0x2F, 3, 1]);
    }

    #[test]
    fn arrow_light_pulse_sends_action_and_checks_status() {
        let mut session = Session::new(ScriptedTransport::new([Step::response(
            0x2C,
            &[(1, 1), (2, 0)],
        )]));
        session
            .pulse_arrow_light(ArrowLightAction::Brightness)
            .expect("status 0 应成功");
        // 写帧是 `00 2C <action> 00 …`
        assert_eq!(&session.transport.written()[0][1..3], &[0x2C, 1]);
    }

    #[test]
    fn arrow_light_pulse_surfaces_unsupported_and_unknown_action() {
        let mut session = Session::new(ScriptedTransport::new([Step::response(
            0x2C,
            &[(1, 0), (2, 2)],
        )]));
        let error = session
            .pulse_arrow_light(ArrowLightAction::Mode)
            .unwrap_err();
        assert_eq!(error.code(), "protocol");
        assert!(error.to_string().contains("控制脚"));

        let mut session = Session::new(ScriptedTransport::new([Step::response(0x2C, &[(2, 1)])]));
        let error = session
            .pulse_arrow_light(ArrowLightAction::Mode)
            .unwrap_err();
        assert!(error.to_string().contains("不认识"));
    }

    #[test]
    fn replace_transport_revives_a_dead_session_and_clears_protocol() {
        let mut session = Session::new(ScriptedTransport::new([Step::TransportError(
            "拔线".into(),
        )]));
        assert!(session.transact(&[0x01], 5).is_err());
        assert!(!session.is_alive());

        session.replace_transport(ScriptedTransport::new(happy_script()));
        assert!(session.is_alive(), "换句柄后必须重新可用");
        assert_eq!(session.via_protocol(), 0, "协议版本要等下次握手重新识别");
        assert_eq!(session.firmware_kind(), FirmwareKind::Unknown);

        let handshake = session.handshake().expect("新句柄应能握手");
        assert_eq!(handshake.info.via_protocol, 12);
        assert_eq!(handshake.capabilities.layers, 5);
    }

    #[test]
    fn device_status_decodes_wireless_fields() {
        let mut session = Session::new(ScriptedTransport::new([Step::response(
            0x2E,
            &[(1, 0), (2, 78), (3, 6), (4, 2), (5, 2), (6, 0x02)],
        )]));
        let status = session.device_status().expect("状态查询成功");
        assert_eq!(status.battery_display(), Some(78));
        assert_eq!(status.label(), "2.4G 已连接");
        assert!(status.full);
        assert!(!status.charging);
    }

    #[test]
    fn read_all_led_colors_pages_nine_per_packet() {
        let script: Vec<Step> = (0..15)
            .map(|page| {
                let start = page * 9;
                let count = if page == 14 { 4 } else { 9 };
                let mut fields = vec![(1, start as u8), (2, count as u8), (3, 0)];
                for offset in 0..count {
                    let base = 4 + offset * 3;
                    fields.push((base, (start + offset) as u8));
                    fields.push((base + 1, 0));
                    fields.push((base + 2, 0));
                }
                Step::response(0x2D, &fields)
            })
            .collect();
        let mut session = Session::new(ScriptedTransport::new(script));
        let colors = session.read_all_led_colors().expect("15 包读色");
        assert_eq!(colors.len(), 130);
        assert_eq!(colors[0], [0, 0, 0]);
        assert_eq!(colors[129], [129, 0, 0]);
    }

    /// 构造 15 包读色脚本；`override_page` 可把某一页的 `start` 改错。
    fn color_script(override_page: Option<(usize, u8)>) -> Vec<Step> {
        (0..15)
            .map(|page| {
                let start = page * 9;
                let count = if page == 14 { 4 } else { 9 };
                let echoed = match override_page {
                    Some((target, value)) if target == page => value,
                    _ => start as u8,
                };
                let mut fields = vec![(1, echoed), (2, count as u8), (3, 0)];
                for offset in 0..count {
                    let base = 4 + offset * 3;
                    fields.push((base, (start + offset) as u8));
                    fields.push((base + 1, 0));
                    fields.push((base + 2, 0));
                }
                Step::response(0x2D, &fields)
            })
            .collect()
    }

    #[test]
    fn pipelined_read_issues_fifteen_queries_in_order() {
        let mut session = Session::new(ScriptedTransport::new(color_script(None)));
        let colors = session
            .read_all_led_colors_pipelined(8)
            .expect("流水线读色");
        assert_eq!(colors.len(), 130);
        assert_eq!(colors[0], [0, 0, 0]);
        assert_eq!(colors[129], [129, 0, 0]);
        let writes = session.transport.written();
        assert_eq!(writes.len(), 15, "15 包查询，不多不少");
        let pages: Vec<(u8, u8)> = writes.iter().map(|frame| (frame[2], frame[3])).collect();
        let expected: Vec<(u8, u8)> = (0..15)
            .map(|page: u8| {
                let start = page * 9;
                (start, if page == 14 { 4 } else { 9 })
            })
            .collect();
        assert_eq!(pages, expected);
    }

    #[test]
    fn pipelined_read_clamps_window_and_still_reads_all() {
        let mut session = Session::new(ScriptedTransport::new(color_script(None)));
        let colors = session
            .read_all_led_colors_pipelined(0)
            .expect("窗口 0 按 1 处理");
        assert_eq!(colors.len(), 130);
        let mut session = Session::new(ScriptedTransport::new(color_script(None)));
        let colors = session
            .read_all_led_colors_pipelined(99)
            .expect("窗口超上限按 8 处理");
        assert_eq!(colors.len(), 130);
    }

    #[test]
    fn pipelined_read_rejects_misaligned_pages() {
        // 第 3 页回显 start=27（重复下一页），说明有迟到/丢包，整帧作废
        let mut session = Session::new(ScriptedTransport::new(color_script(Some((2, 27)))));
        let error = session.read_all_led_colors_pipelined(4).unwrap_err();
        assert_eq!(error.code(), "protocol");
        assert!(error.to_string().contains("不符"));
        assert!(session.is_alive(), "协议错位不是掉线");
    }

    #[test]
    fn read_led_colors_rejects_oversize_packet() {
        let mut session = Session::new(ScriptedTransport::new([]));
        let error = session.read_led_colors(0, 10).unwrap_err();
        assert_eq!(error.code(), "protocol");
    }
}
