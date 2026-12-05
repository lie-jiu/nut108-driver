//! 跨层数据模型。CLI、Tauri command 和前端都消费这些类型。

use serde::{Deserialize, Serialize};

use crate::indices::{KeyIndex, MatrixCellIndex};
use crate::protocol::MATRIX_CELLS;

/// HS 颜色。设备里存的是 `[S, H]` 两字节，不含亮度：
/// V 由全局亮度决定，逐键上色只能控制色相与饱和度。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsColor {
    /// 色相 0–255（0°–360° 映射）。
    pub h: u8,
    /// 饱和度 0–255。
    pub s: u8,
}

impl HsColor {
    /// 黑色：`[S=0, H=0]`，EEPROM 里的 `0x0000`。
    pub const BLACK: Self = Self { h: 0, s: 0 };
    /// 白色：`[S=1, H=1]`，EEPROM 里的 `0x0101`。
    pub const WHITE: Self = Self { h: 1, s: 1 };

    /// 新建。
    #[must_use]
    pub const fn new(h: u8, s: u8) -> Self {
        Self { h, s }
    }

    /// 转成 EEPROM 的两字节顺序 `[S, H]`。
    #[must_use]
    pub const fn to_eeprom_bytes(self) -> [u8; 2] {
        [self.s, self.h]
    }

    /// 从 EEPROM 两字节 `[S, H]` 还原。
    #[must_use]
    pub const fn from_eeprom_bytes(bytes: [u8; 2]) -> Self {
        Self {
            h: bytes[1],
            s: bytes[0],
        }
    }
}

/// 一个通道的逐键颜色记录：147 个矩阵槽位。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbRecord {
    /// 通道号 0–3。
    pub channel: u8,
    /// 147 个槽位，索引是 [`MatrixCellIndex`]。
    pub cells: Vec<HsColor>,
}

impl RgbRecord {
    /// 新建空记录（全黑）。
    #[must_use]
    pub fn new(channel: u8) -> Self {
        Self {
            channel,
            cells: vec![HsColor::BLACK; MATRIX_CELLS as usize],
        }
    }

    /// 取某个矩阵槽位的颜色。
    #[must_use]
    pub fn get(&self, cell: MatrixCellIndex) -> Option<HsColor> {
        self.cells.get(cell.get() as usize).copied()
    }

    /// 长度必须是 147。
    #[must_use]
    pub fn is_well_formed(&self) -> bool {
        self.cells.len() == MATRIX_CELLS as usize
    }
}

/// 键位表：`layers × rows × cols` 个 16 位键码。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keymap {
    /// 层数。
    pub layers: u8,
    /// 行数。
    pub rows: u8,
    /// 列数。
    pub cols: u8,
    /// 扁平键码数组，长度应为 `layers * rows * cols`。
    pub keycodes: Vec<u16>,
}

impl Keymap {
    /// 期望的键码数量。
    #[must_use]
    pub fn expected_len(&self) -> usize {
        self.layers as usize * self.rows as usize * self.cols as usize
    }

    /// 长度是否自洽。
    #[must_use]
    pub fn is_well_formed(&self) -> bool {
        self.keycodes.len() == self.expected_len()
    }

    /// 读某个键；越界返回 `None`。
    #[must_use]
    pub fn get(&self, layer: u8, key: KeyIndex) -> Option<u16> {
        let index = layer as usize * self.rows as usize * self.cols as usize + key.get() as usize;
        self.keycodes.get(index).copied()
    }
}

/// 宏缓冲。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroBuffer {
    /// 宏条数（`0x0C`）。
    pub count: u8,
    /// 缓冲容量（`0x0D`）。
    pub capacity: u16,
    /// 原始字节。
    pub bytes: Vec<u8>,
}

impl MacroBuffer {
    /// 字节数是否超过容量。
    #[must_use]
    pub fn fits(&self) -> bool {
        self.bytes.len() <= self.capacity as usize
    }
}

/// 标准灯效状态（custom channel 3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingState {
    /// 效果编号（QMK effect id）。
    pub effect: u8,
    /// 亮度。
    pub brightness: u8,
    /// 速度。
    pub speed: u8,
    /// 颜色。
    pub color: HsColor,
}

/// 方向键装饰灯的动作。
///
/// 那两组灯（「⊐」形导光条 + 右上角方灯）挂在一颗外部灯控芯片上，固件只有
/// 一根 D2，靠脉冲宽度区分命令：50 ms 切下一档、100 ms 加亮度。芯片没有读回
/// 通道，所以这里只有「下一档」，没有「选第 N 档」，也没有「亮度 −」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrowLightAction {
    /// 切下一档预设（50 ms 脉冲）。
    Mode,
    /// 亮度 +1（100 ms 脉冲）。
    Brightness,
}

impl ArrowLightAction {
    /// 固件 `0x2C` 的 action 字节。
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Mode => 0,
            Self::Brightness => 1,
        }
    }

    /// 给 UI/CLI 的中文名。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mode => "切下一档预设",
            Self::Brightness => "亮度 +",
        }
    }
}

/// 固件分支。`0x21` 的语义取决于它。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FirmwareKind {
    /// 原厂固件。
    Stock,
    /// SignalRGB 固件（`GET_FIRMWARE_TYPE = 2`）。
    SignalRgb,
    /// 未识别：禁止任何写入。
    Unknown,
}

/// 固件自有版本（`0x21` 返回的三个字节）。
///
/// SignalRGB 生态版本（`0x22`）与它是两套编号，不能混用。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FirmwareVersion(pub u8, pub u8, pub u8);

impl FirmwareVersion {
    /// 从 `0x21` 响应字节构造。
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 3]) -> Self {
        Self(bytes[0], bytes[1], bytes[2])
    }
}

impl std::fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// 键盘当前的物理连接方式（`0x2E` 的 `devs` 字节）。
///
/// 蓝牙没有 raw HID 通道（无线模块不把 raw 包转回 USB HID），驱动永远连不上，
/// 这里只用于把「已连接但走的是蓝牙」如实告诉用户。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectionKind {
    /// USB 有线。
    Usb,
    /// 蓝牙 1–5 通道。
    Bluetooth,
    /// 2.4G dongle。
    Wireless24,
    /// 未识别（未来扩展值）。
    Unknown,
}

/// 键盘侧的传输通道（`transport_t`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transport {
    /// 无。
    None,
    /// USB。
    Usb,
    /// 无线（2.4G / 蓝牙共用）。
    Wireless,
}

/// 无线模块连接态（`MD_STATE_*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleState {
    /// 模块未初始化。
    None,
    /// 配对中。
    Pairing,
    /// 已连接。
    Connected,
    /// 未连接（dongle 不在 / 对端断开）。
    Disconnected,
    /// 配对被拒。
    Reject,
}

/// 一次 `0x2E` 查询的结果。
///
/// 电量口径：只有 `transport == Wireless && module == Connected` 才可信。USB 直连
/// 时无线模块不在线，固件里的 `md_info.bat` 恒为初值 100，展示假数字比不展示更糟。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceStatus {
    /// 固件回报的原始电量 0–100（初值 100，不代表真实电量）。
    pub battery: u8,
    /// 物理连接方式。
    pub connection: ConnectionKind,
    /// 蓝牙通道 1–5；非蓝牙为 `None`。
    pub bluetooth_channel: Option<u8>,
    /// 传输通道。
    pub transport: Transport,
    /// 无线模块状态。
    pub module: ModuleState,
    /// 正在充电。
    pub charging: bool,
    /// 已充满。
    pub full: bool,
    /// SignalRGB 接管中。
    pub srgb_active: bool,
    /// compact 模式生效中。
    pub compact: bool,
    /// `0x2B` 电平有效。
    pub levels_valid: bool,
}

impl DeviceStatus {
    /// 可展示的电量百分比；不可信时返回 `None`。
    #[must_use]
    pub const fn battery_display(&self) -> Option<u8> {
        match (self.transport, self.module) {
            (Transport::Wireless, ModuleState::Connected) => Some(self.battery),
            _ => None,
        }
    }

    /// 给 CLI / UI 的一句话连接说明。
    #[must_use]
    pub fn label(&self) -> String {
        match self.connection {
            ConnectionKind::Usb => "USB 有线".to_string(),
            ConnectionKind::Wireless24 => match self.module {
                ModuleState::Connected => "2.4G 已连接".to_string(),
                ModuleState::Pairing => "2.4G 配对中".to_string(),
                ModuleState::Disconnected => "2.4G 未连接（dongle 不在？）".to_string(),
                ModuleState::Reject => "2.4G 配对被拒绝".to_string(),
                ModuleState::None => "2.4G（模块未就绪）".to_string(),
            },
            ConnectionKind::Bluetooth => format!(
                "蓝牙{}（驱动没有 raw HID 通道，请切 USB / 2.4G）",
                self.bluetooth_channel
                    .map(|channel| channel.to_string())
                    .unwrap_or_else(|| "?".into())
            ),
            ConnectionKind::Unknown => "未知连接方式".to_string(),
        }
    }

    /// 充电状态文案。
    #[must_use]
    pub const fn charging_label(&self) -> &'static str {
        if self.full {
            "已充满"
        } else if self.charging {
            "充电中"
        } else {
            "未充电"
        }
    }
}

/// 设备信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// 系统路径（hidapi）。
    pub path: String,
    /// 产品名。
    pub product_name: String,
    /// VID。
    pub vendor_id: u16,
    /// PID。
    pub product_id: u16,
    /// 序列号。
    pub serial: Option<String>,
    /// VIA 协议版本。
    pub via_protocol: u16,
    /// 固件版本（能读到才有）。
    pub firmware_version: Option<String>,
    /// 固件分支。
    pub firmware_kind: FirmwareKind,
}

/// 能力集合。UI 的开关全部按这里渲染，不靠猜。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    /// 固件分支。
    pub firmware_kind: FirmwareKind,
    /// VIA 协议版本。
    pub via_protocol: u16,
    /// 层数。
    pub layers: u8,
    /// 宏缓冲容量。
    pub macro_capacity: u16,
    /// 可读 RGB 通道（v0.1 固定 0..=3）。
    pub rgb_channels_read: u8,
    /// 可写 RGB 通道（v0.1 只有 3）。
    pub rgb_channels_write: u8,
    /// 厂商 `0x21` 是否可用；未确认语义时必须为 `false`。
    pub vendor_0x21: bool,
    /// SignalRGB 固件自有版本；原厂固件为 `None`。
    pub firmware_version: Option<FirmwareVersion>,
    /// 是否支持 `0x29` 精简推流（需在推流开始时实际握手确认）。
    pub supports_compact: bool,
    /// 是否支持 `0x2A` 整帧提交（69.0.1 起）。
    pub supports_frame_commit: bool,
    /// 是否支持 `0x2B` 21 段电平（69.0.2 起）。
    pub supports_levels: bool,
    /// 是否支持 `0x2C` 方向键装饰灯脉冲（69.0.3 起）。
    pub supports_arrow_light: bool,
    /// 是否支持 `0x2D` 读当前灯色（69.1.0 起）。
    pub supports_led_readback: bool,
    /// 是否支持 `0x2E` 设备状态（69.1.0 起）。
    pub supports_device_status: bool,
    /// 是否支持 `0x2F` 上色层（69.2.0 起）：动态灯效/律动不会改变锁定键。
    pub supports_paint_layer: bool,
}

impl DeviceCapabilities {
    /// v0.1 的默认能力：四通道只读，逐键只写固件渲染用的记录 0，`0x21` 不可写。
    #[must_use]
    pub fn v0_1(firmware_kind: FirmwareKind, via_protocol: u16, layers: u8) -> Self {
        Self {
            firmware_kind,
            via_protocol,
            layers,
            macro_capacity: 0,
            rgb_channels_read: 4,
            rgb_channels_write: 1,
            vendor_0x21: false,
            firmware_version: None,
            supports_compact: false,
            supports_frame_commit: false,
            supports_levels: false,
            supports_arrow_light: false,
            supports_led_readback: false,
            supports_device_status: false,
            supports_paint_layer: false,
        }
    }

    /// 按 SignalRGB 固件版本更新流式能力。
    ///
    /// 判定口径与固件 `docs/protocol.md` 一致：`0x29` 是否存在只能实际试，
    /// 这里只按版本给出 `0x2A`（69.0.1）、`0x2B`（69.0.2）、`0x2C`（69.0.3）
    /// 与 `0x2D`/`0x2E`（69.1.0）的确定结论。
    pub fn apply_signalrgb_version(&mut self, version: FirmwareVersion) {
        self.firmware_version = Some(version);
        self.supports_compact = self.firmware_kind == FirmwareKind::SignalRgb && version.0 >= 69;
        self.supports_frame_commit = version >= FirmwareVersion(69, 0, 1);
        self.supports_levels = version >= FirmwareVersion(69, 0, 2);
        self.supports_arrow_light = version >= FirmwareVersion(69, 0, 3);
        self.supports_led_readback = version >= FirmwareVersion(69, 1, 0);
        self.supports_device_status = version >= FirmwareVersion(69, 1, 0);
        self.supports_paint_layer = version >= FirmwareVersion(69, 2, 0);
    }

    /// 通道是否可写。
    ///
    /// 可写通道是只读通道集合末尾的 `rgb_channels_write` 个：v0.1 可读 0..=3、
    /// 可写数量 1，故只有通道 3 可写。必须同时夹紧上下界，
    /// 否则 `channel >= 3` 会把 4..=255 也误判为可写。
    #[must_use]
    pub fn can_write_channel(&self, channel: u8) -> bool {
        if self.rgb_channels_write == 0 || channel >= self.rgb_channels_read {
            return false;
        }
        let first_writable = self
            .rgb_channels_read
            .saturating_sub(self.rgb_channels_write);
        channel >= first_writable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hs_color_eeprom_order_is_s_then_h() {
        let color = HsColor::new(0x40, 0x80);
        assert_eq!(color.to_eeprom_bytes(), [0x80, 0x40]);
        assert_eq!(HsColor::from_eeprom_bytes([0x80, 0x40]), color);
        assert_eq!(HsColor::BLACK.to_eeprom_bytes(), [0, 0]);
        assert_eq!(HsColor::WHITE.to_eeprom_bytes(), [1, 1]);
    }

    #[test]
    fn rgb_record_has_147_cells() {
        let record = RgbRecord::new(3);
        assert!(record.is_well_formed());
        assert_eq!(record.cells.len(), 147);
        assert_eq!(
            record.get(MatrixCellIndex::new(146).unwrap()),
            Some(HsColor::BLACK)
        );
        assert_eq!(
            MatrixCellIndex::new(147).unwrap_err().code(),
            "index-out-of-range"
        );
    }

    #[test]
    fn keymap_indexing_is_layer_major() {
        let keymap = Keymap {
            layers: 2,
            rows: 7,
            cols: 21,
            keycodes: (0..294).collect(),
        };
        assert!(keymap.is_well_formed());
        assert_eq!(keymap.get(0, KeyIndex::new(0).unwrap()), Some(0));
        assert_eq!(keymap.get(0, KeyIndex::new(108).unwrap()), Some(108));
        assert_eq!(keymap.get(1, KeyIndex::new(0).unwrap()), Some(147));
        assert_eq!(keymap.get(2, KeyIndex::new(0).unwrap()), None);
    }

    #[test]
    fn only_channel_3_is_writable() {
        let caps = DeviceCapabilities::v0_1(FirmwareKind::Stock, 12, 5);
        assert!(caps.can_write_channel(3));
        for channel in 0..3 {
            assert!(!caps.can_write_channel(channel));
        }
        // 上界之外的通道不可写（原实现 channel >= 3 会误判为可写）
        assert!(!caps.can_write_channel(4));
        assert!(!caps.can_write_channel(255));
        assert_eq!(caps.rgb_channels_read, 4);
        assert!(!caps.vendor_0x21);
    }

    #[test]
    fn arrow_light_action_codes() {
        assert_eq!(ArrowLightAction::Mode.code(), 0);
        assert_eq!(ArrowLightAction::Brightness.code(), 1);
        assert_eq!(ArrowLightAction::Mode.label(), "切下一档预设");
        // serde 用 kebab-case，前端直接发字符串
        assert_eq!(
            serde_json::to_string(&ArrowLightAction::Brightness).unwrap(),
            "\"brightness\""
        );
    }

    #[test]
    fn arrow_light_requires_firmware_69_0_3() {
        let mut caps = DeviceCapabilities::v0_1(FirmwareKind::SignalRgb, 12, 5);
        assert!(!caps.supports_arrow_light);
        caps.apply_signalrgb_version(FirmwareVersion(69, 0, 2));
        assert!(!caps.supports_arrow_light, "69.0.2 没有 0x2C");
        caps.apply_signalrgb_version(FirmwareVersion(69, 0, 3));
        assert!(caps.supports_arrow_light);
        caps.apply_signalrgb_version(FirmwareVersion(69, 1, 0));
        assert!(caps.supports_arrow_light);
    }

    #[test]
    fn status_queries_require_firmware_69_1_0() {
        let mut caps = DeviceCapabilities::v0_1(FirmwareKind::SignalRgb, 12, 5);
        assert!(!caps.supports_led_readback);
        assert!(!caps.supports_device_status);
        caps.apply_signalrgb_version(FirmwareVersion(69, 0, 3));
        assert!(!caps.supports_led_readback, "69.0.3 没有 0x2D/0x2E");
        caps.apply_signalrgb_version(FirmwareVersion(69, 1, 0));
        assert!(caps.supports_led_readback);
        assert!(caps.supports_device_status);
    }

    #[test]
    fn paint_layer_requires_firmware_69_2_0() {
        let mut caps = DeviceCapabilities::v0_1(FirmwareKind::SignalRgb, 12, 5);
        assert!(!caps.supports_paint_layer);
        caps.apply_signalrgb_version(FirmwareVersion(69, 1, 1));
        assert!(!caps.supports_paint_layer, "69.1.x 没有 0x2F");
        caps.apply_signalrgb_version(FirmwareVersion(69, 2, 0));
        assert!(caps.supports_paint_layer);
    }

    #[test]
    fn battery_only_trusted_on_connected_wireless() {
        let usb = DeviceStatus {
            battery: 100,
            connection: ConnectionKind::Usb,
            bluetooth_channel: None,
            transport: Transport::Usb,
            module: ModuleState::Disconnected,
            charging: true,
            full: true,
            srgb_active: false,
            compact: false,
            levels_valid: false,
        };
        assert_eq!(usb.battery_display(), None, "USB 下电量是初值，不能展示");
        assert_eq!(usb.label(), "USB 有线");
        assert_eq!(usb.charging_label(), "已充满");

        let wireless = DeviceStatus {
            battery: 78,
            connection: ConnectionKind::Wireless24,
            bluetooth_channel: None,
            transport: Transport::Wireless,
            module: ModuleState::Connected,
            srgb_active: true,
            charging: false,
            full: false,
            ..usb
        };
        assert_eq!(wireless.battery_display(), Some(78));
        assert_eq!(wireless.label(), "2.4G 已连接");
        assert_eq!(wireless.charging_label(), "未充电");

        // 前端 TS 字面量按这三串写死，序列化口径不能漂
        assert_eq!(
            serde_json::to_string(&ConnectionKind::Wireless24).unwrap(),
            "\"wireless24\""
        );
        assert_eq!(
            serde_json::to_string(&Transport::Wireless).unwrap(),
            "\"wireless\""
        );
        assert_eq!(
            serde_json::to_string(&ModuleState::Connected).unwrap(),
            "\"connected\""
        );
    }

    #[test]
    fn macro_buffer_capacity_check() {
        let buffer = MacroBuffer {
            count: 16,
            capacity: 510,
            bytes: vec![0; 510],
        };
        assert!(buffer.fits());
        let oversize = MacroBuffer {
            bytes: vec![0; 511],
            ..buffer
        };
        assert!(!oversize.fits());
    }
}
