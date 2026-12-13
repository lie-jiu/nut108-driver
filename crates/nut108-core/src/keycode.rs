//! 键码解析：把 16 位原始值翻译成「是什么 + 怎么显示 + 怎么写回去」。
//!
//! 区间常量来自 `qmk/qmk_firmware@6ed61c6` 的 `quantum/keycodes.h`，
//! 基础键码名由 `tools/gen/gen_keycode_table.py` 生成（见 [`crate::keycode_table`]）。
//!
//! 注意：`MT` / `LM` / `OSM` 的修饰键字段只有 5 位（`& 0x1F`），
//! 右 Shift/Alt/GUI 表达不了 —— 这是 QMK 的限制，不是解析遗漏。

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::keycode_table::{BASIC_ALIASES, BASIC_KEYCODES, EXTENDED_KEYCODES};

/// QK 区间起点（`quantum/keycodes.h`）。
mod range {
    pub const MOD_TAP: u16 = 0x2000;
    pub const LAYER_TAP: u16 = 0x4000;
    pub const LAYER_MOD: u16 = 0x5000;
    pub const LAYER_MOD_MAX: u16 = 0x51FF;
    pub const TO: u16 = 0x5200;
    pub const MOMENTARY: u16 = 0x5220;
    pub const DEF_LAYER: u16 = 0x5240;
    pub const TOGGLE_LAYER: u16 = 0x5260;
    pub const ONE_SHOT_LAYER: u16 = 0x5280;
    pub const ONE_SHOT_MOD: u16 = 0x52A0;
    pub const LAYER_TAP_TOGGLE: u16 = 0x52C0;
    pub const PERSISTENT_DEF_LAYER: u16 = 0x52E0;
    pub const TAP_DANCE: u16 = 0x5700;
    pub const TAP_DANCE_MAX: u16 = 0x57FF;
    pub const MACRO: u16 = 0x7700;
    pub const MACRO_MAX: u16 = 0x777F;
    pub const KB: u16 = 0x7E00;
    pub const KB_MAX: u16 = 0x7E3F;

    pub const BASIC_MIN: u16 = 0x0004;
    pub const BASIC_MAX: u16 = 0x00E7;
}

/// 修饰键位。与 QMK `MOD_*` 一致。
pub mod mods {
    /// 左 Ctrl。
    pub const LCTL: u8 = 0x01;
    /// 左 Shift。
    pub const LSFT: u8 = 0x02;
    /// 左 Alt。
    pub const LALT: u8 = 0x04;
    /// 左 GUI。
    pub const LGUI: u8 = 0x08;
    /// 右 Ctrl。
    pub const RCTL: u8 = 0x10;
    /// 右 Shift（**不进** 5 位字段）。
    pub const RSFT: u8 = 0x20;
    /// 右 Alt（**不进** 5 位字段）。
    pub const RALT: u8 = 0x40;
    /// 右 GUI（**不进** 5 位字段）。
    pub const RGUI: u8 = 0x80;
}

/// 层操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayerOp {
    /// `TO`：切到该层。
    To,
    /// `MO`：按住生效。
    Momentary,
    /// `DF`：设为默认层。
    DefaultLayer,
    /// `TG`：切换开关。
    Toggle,
    /// `OSL`：一次性层。
    OneShotLayer,
    /// `OSM`：一次性修饰（参数是 mods 不是层）。
    OneShotMod,
    /// `TT`：点按切换、按住生效。
    LayerTapToggle,
    /// `PDF`：持久化默认层。
    PersistentDefault,
}

impl LayerOp {
    /// QMK 宏名。
    #[must_use]
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::To => "TO",
            Self::Momentary => "MO",
            Self::DefaultLayer => "DF",
            Self::Toggle => "TG",
            Self::OneShotLayer => "OSL",
            Self::OneShotMod => "OSM",
            Self::LayerTapToggle => "TT",
            Self::PersistentDefault => "PDF",
        }
    }
}

/// 解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeycodeKind {
    /// `KC_NO`。
    None,
    /// `KC_TRNS`。
    Transparent,
    /// 基础键码 / 单修饰键。
    Basic {
        /// HID usage 或 QMK 基础码。
        usage: u8,
        /// 规范名，如 `KC_A`。
        name: &'static str,
    },
    /// 带修饰的键，如 `LCTL(KC_C)`。
    Modified {
        /// 修饰位。
        mods: u8,
        /// 基础键。
        base: Keycode,
    },
    /// `MT(mod, kc)`。
    ModTap {
        /// 修饰位（5 位）。
        mods: u8,
        /// 点按键。
        tap: Keycode,
    },
    /// `LT(layer, kc)`。
    LayerTap {
        /// 层号 0–15。
        layer: u8,
        /// 点按键。
        tap: Keycode,
    },
    /// `LM(layer, mod)`。
    LayerMod {
        /// 层号 0–15。
        layer: u8,
        /// 修饰位（5 位）。
        mods: u8,
    },
    /// `TO/MO/DF/TG/OSL/OSM/TT/PDF`。
    LayerOp {
        /// 操作。
        op: LayerOp,
        /// 层号或修饰位（取低 5 位）。
        arg: u8,
    },
    /// `TD(n)`。
    TapDance(u8),
    /// `QK_MACRO`：宏键。
    Macro(u8),
    /// `QK_KB`：VIA 自定义键码。
    Custom(u8),
    /// 扩展键码：magic / lighting / quantum（`0x7000`–`0x7DFF`）。
    Named {
        /// 原始值。
        raw: u16,
        /// 规范名，如 `QK_UNDERGLOW_MODE_NEXT`。
        name: &'static str,
    },
    /// 未识别。
    Unknown(u16),
}

/// 16 位键码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Keycode(u16);

impl Keycode {
    /// `KC_NO`。
    pub const NO: Self = Self(0x0000);
    /// `KC_TRNS`。
    pub const TRANSPARENT: Self = Self(0x0001);

    /// 由原始值构造（不校验）。
    #[must_use]
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    /// 原始值。
    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// 解析分类。
    #[must_use]
    pub fn kind(self) -> KeycodeKind {
        let raw = self.0;
        match raw {
            0x0000 => return KeycodeKind::None,
            0x0001 => return KeycodeKind::Transparent,
            _ => {}
        }
        if (range::BASIC_MIN..=range::BASIC_MAX).contains(&raw) {
            let usage = raw as u8;
            let name = basic_name(usage).unwrap_or("KC_UNKNOWN");
            return KeycodeKind::Basic { usage, name };
        }
        if (0x0100..range::MOD_TAP).contains(&raw) {
            return KeycodeKind::Modified {
                mods: ((raw >> 8) & 0x1F) as u8,
                base: Self(raw & 0xFF),
            };
        }
        if (range::MOD_TAP..range::LAYER_TAP).contains(&raw) {
            return KeycodeKind::ModTap {
                mods: ((raw >> 8) & 0x1F) as u8,
                tap: Self(raw & 0xFF),
            };
        }
        if (range::LAYER_TAP..range::LAYER_MOD).contains(&raw) {
            return KeycodeKind::LayerTap {
                layer: ((raw >> 8) & 0x0F) as u8,
                tap: Self(raw & 0xFF),
            };
        }
        if (range::LAYER_MOD..=range::LAYER_MOD_MAX).contains(&raw) {
            return KeycodeKind::LayerMod {
                layer: ((raw >> 5) & 0x0F) as u8,
                mods: (raw & 0x1F) as u8,
            };
        }
        for (op, base) in [
            (LayerOp::To, range::TO),
            (LayerOp::Momentary, range::MOMENTARY),
            (LayerOp::DefaultLayer, range::DEF_LAYER),
            (LayerOp::Toggle, range::TOGGLE_LAYER),
            (LayerOp::OneShotLayer, range::ONE_SHOT_LAYER),
            (LayerOp::OneShotMod, range::ONE_SHOT_MOD),
            (LayerOp::LayerTapToggle, range::LAYER_TAP_TOGGLE),
            (LayerOp::PersistentDefault, range::PERSISTENT_DEF_LAYER),
        ] {
            if (base..base + 0x20).contains(&raw) {
                return KeycodeKind::LayerOp {
                    op,
                    arg: (raw & 0x1F) as u8,
                };
            }
        }
        if (range::TAP_DANCE..range::TAP_DANCE_MAX).contains(&raw) {
            return KeycodeKind::TapDance((raw & 0xFF) as u8);
        }
        if (range::MACRO..range::MACRO_MAX).contains(&raw) {
            return KeycodeKind::Macro((raw & 0x7F) as u8);
        }
        if (range::KB..=range::KB_MAX).contains(&raw) {
            return KeycodeKind::Custom((raw & 0x3F) as u8);
        }
        if let Ok(index) = EXTENDED_KEYCODES.binary_search_by_key(&raw, |(value, _)| *value) {
            return KeycodeKind::Named {
                raw,
                name: EXTENDED_KEYCODES[index].1,
            };
        }
        KeycodeKind::Unknown(raw)
    }

    /// 人类可读名。未知键码回 `0x7C01` 形式。
    #[must_use]
    pub fn name(self) -> String {
        let mut out = String::new();
        // 写 String 不会失败；忽略返回值只为不引入 unwrap。
        let _ = write!(out, "{self}");
        out
    }

    /// `name()` 与 `Display` 共用的格式化逻辑：`Display` 直接写格式化器，
    /// 不再先分配一个 String 再 `write_str`。
    fn fmt_name(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.kind() {
            KeycodeKind::None => f.write_str("KC_NO"),
            KeycodeKind::Transparent => f.write_str("KC_TRNS"),
            KeycodeKind::Basic { name, .. } => f.write_str(name),
            // 嵌套键直接走 Display，省掉 base.name() 的中间 String。
            KeycodeKind::Modified { mods, base } => write!(f, "{}({base})", mods_name(mods)),
            KeycodeKind::ModTap { mods, tap } => write!(f, "MT({},{tap})", mods_name(mods)),
            KeycodeKind::LayerTap { layer, tap } => write!(f, "LT({layer},{tap})"),
            KeycodeKind::LayerMod { layer, mods } => {
                write!(f, "LM({layer},{})", mods_name(mods))
            }
            KeycodeKind::LayerOp { op, arg } => {
                if op == LayerOp::OneShotMod {
                    write!(f, "{}({})", op.mnemonic(), mods_name(arg))
                } else {
                    write!(f, "{}({arg})", op.mnemonic())
                }
            }
            KeycodeKind::TapDance(index) => write!(f, "TD({index})"),
            KeycodeKind::Macro(index) => write!(f, "MACRO({index})"),
            KeycodeKind::Custom(index) => write!(f, "KB({index})"),
            KeycodeKind::Named { name, .. } => f.write_str(name),
            KeycodeKind::Unknown(raw) => write!(f, "0x{raw:04X}"),
        }
    }

    /// 从文本解析。支持 `KC_A`、`MO(1)`、`LT(2,KC_A)`、`0x0024`、`36`。
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Protocol("空键码".into()));
        }
        if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            let raw = u16::from_str_radix(hex, 16)
                .map_err(|_| Error::Protocol(format!("非法十六进制键码 {text}")))?;
            return Ok(Self(raw));
        }
        if text.chars().all(|c| c.is_ascii_digit()) {
            let raw: u16 = text
                .parse()
                .map_err(|_| Error::Protocol(format!("非法十进制键码 {text}")))?;
            return Ok(Self(raw));
        }

        // 常见路径不分配：直接大小写不敏感比较，只有带参数的形式才大写化 head。
        if text.eq_ignore_ascii_case("KC_NO") || text.eq_ignore_ascii_case("NO") {
            return Ok(Self::NO);
        }
        if text.eq_ignore_ascii_case("KC_TRNS")
            || text.eq_ignore_ascii_case("KC_TRANSPARENT")
            || text.eq_ignore_ascii_case("TRNS")
        {
            return Ok(Self::TRANSPARENT);
        }
        if let Some(name) = BASIC_KEYCODES
            .iter()
            .find(|(_, candidate)| candidate.eq_ignore_ascii_case(text))
            .map(|(value, _)| *value)
        {
            return Ok(Self(u16::from(name)));
        }
        if let Some((_, value)) = BASIC_ALIASES
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(text))
        {
            return Ok(Self(u16::from(*value)));
        }
        if let Some((value, _)) = EXTENDED_KEYCODES
            .iter()
            .find(|(_, candidate)| candidate.eq_ignore_ascii_case(text))
        {
            return Ok(Self(*value));
        }

        let (head, tail) = text
            .split_once('(')
            .ok_or_else(|| Error::Protocol(format!("无法解析键码 {text}")))?;
        let args = tail
            .strip_suffix(')')
            .ok_or_else(|| Error::Protocol(format!("括号不匹配 {text}")))?;
        let head = head.to_ascii_uppercase();

        match head.as_str() {
            "MO" | "TO" | "DF" | "TG" | "OSL" | "TT" | "PDF" => {
                let layer = parse_u8(args)?;
                let base = match head.as_str() {
                    "TO" => range::TO,
                    "MO" => range::MOMENTARY,
                    "DF" => range::DEF_LAYER,
                    "TG" => range::TOGGLE_LAYER,
                    "OSL" => range::ONE_SHOT_LAYER,
                    "TT" => range::LAYER_TAP_TOGGLE,
                    _ => range::PERSISTENT_DEF_LAYER,
                };
                Ok(Self(base | u16::from(layer & 0x1F)))
            }
            "OSM" => Ok(Self(
                range::ONE_SHOT_MOD | u16::from(parse_mods(args)? & 0x1F),
            )),
            "LT" => {
                let (layer, key) = split_args(args)?;
                Ok(Self(
                    range::LAYER_TAP
                        | (u16::from(parse_u8(layer)? & 0x0F) << 8)
                        | (Keycode::parse(key)?.raw() & 0xFF),
                ))
            }
            "MT" => {
                let (mods, key) = split_args(args)?;
                Ok(Self(
                    range::MOD_TAP
                        | (u16::from(parse_mods(mods)? & 0x1F) << 8)
                        | (Keycode::parse(key)?.raw() & 0xFF),
                ))
            }
            "LM" => {
                let (layer, mods) = split_args(args)?;
                Ok(Self(
                    range::LAYER_MOD
                        | (u16::from(parse_u8(layer)? & 0x0F) << 5)
                        | u16::from(parse_mods(mods)? & 0x1F),
                ))
            }
            "TD" => Ok(Self(range::TAP_DANCE | u16::from(parse_u8(args)?))),
            "MACRO" | "M" => Ok(Self(range::MACRO | u16::from(parse_u8(args)? & 0x7F))),
            "KB" | "CUSTOM" => Ok(Self(range::KB | u16::from(parse_u8(args)? & 0x3F))),
            _ => {
                // 形如 `LCTL(KC_C)` 的修饰组合
                let mods = parse_mods(&head)?;
                let base = Self::parse(args)?;
                Ok(Self((u16::from(mods) << 8) | base.raw()))
            }
        }
    }
}

impl core::fmt::Display for Keycode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.fmt_name(f)
    }
}

/// 基础键码 usage → 规范名。
///
/// `BASIC_KEYCODES` 按 usage 升序且唯一（见测试），二分查找与逐项扫描等价。
fn basic_name(usage: u8) -> Option<&'static str> {
    BASIC_KEYCODES
        .binary_search_by_key(&usage, |(value, _)| *value)
        .ok()
        .map(|index| BASIC_KEYCODES[index].1)
}

/// 修饰位 → `LCTL|LSFT` 形式。
#[must_use]
pub fn mods_name(mods: u8) -> String {
    if mods == 0 {
        return "MOD_NONE".into();
    }
    // 直接拼字符串：最多 4 个名字 + 3 个分隔符，预分配够用，不再走 Vec + join。
    let mut out = String::with_capacity(24);
    for (bit, name) in [
        (mods::LCTL, "LCTL"),
        (mods::LSFT, "LSFT"),
        (mods::LALT, "LALT"),
        (mods::LGUI, "LGUI"),
        (mods::RCTL, "RCTL"),
        (mods::RSFT, "RSFT"),
        (mods::RALT, "RALT"),
        (mods::RGUI, "RGUI"),
    ] {
        if mods & bit != 0 {
            if !out.is_empty() {
                out.push('|');
            }
            out.push_str(name);
        }
    }
    out
}

/// `LCTL|LSFT` 形式 → 修饰位。
pub fn parse_mods(text: &str) -> Result<u8> {
    if text.eq_ignore_ascii_case("MOD_NONE") {
        return Ok(0);
    }
    let mut bits = 0u8;
    for part in text.split('|') {
        let bit = match part.trim().to_ascii_uppercase().as_str() {
            "LCTL" | "CTRL" | "C" => mods::LCTL,
            "LSFT" | "SFT" | "S" => mods::LSFT,
            "LALT" | "ALT" | "A" => mods::LALT,
            "LGUI" | "GUI" | "G" => mods::LGUI,
            "RCTL" => mods::RCTL,
            "RSFT" => mods::RSFT,
            "RALT" => mods::RALT,
            "RGUI" => mods::RGUI,
            other => {
                return Err(Error::Protocol(format!("未知修饰键 {other}")));
            }
        };
        bits |= bit;
    }
    Ok(bits)
}

fn parse_u8(text: &str) -> Result<u8> {
    text.trim()
        .parse::<u8>()
        .map_err(|_| Error::Protocol(format!("非法数值 {text}")))
}

fn split_args(args: &str) -> Result<(&str, &str)> {
    args.split_once(',')
        .ok_or_else(|| Error::Protocol(format!("参数不足 {args}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_keycodes_round_trip() {
        let a = Keycode::parse("KC_A").unwrap();
        assert_eq!(a.raw(), 0x0004);
        assert_eq!(a.name(), "KC_A");
        assert!(matches!(a.kind(), KeycodeKind::Basic { usage: 4, .. }));

        let enter = Keycode::parse("KC_ENTER").unwrap();
        assert_eq!(enter.name(), "KC_ENTER");
    }

    #[test]
    fn single_modifiers_are_basic() {
        let lctl = Keycode::parse("KC_LCTL").unwrap();
        assert_eq!(lctl.raw(), 0x00E0);
        assert!(matches!(
            lctl.kind(),
            KeycodeKind::Basic { usage: 0xE0, .. }
        ));
    }

    #[test]
    fn special_names() {
        assert_eq!(Keycode::NO.name(), "KC_NO");
        assert_eq!(Keycode::TRANSPARENT.name(), "KC_TRNS");
        assert_eq!(Keycode::parse("trns").unwrap(), Keycode::TRANSPARENT);
        assert_eq!(Keycode::parse("no").unwrap(), Keycode::NO);
    }

    #[test]
    fn layer_ops_round_trip() {
        for (text, raw) in [
            ("MO(1)", 0x5221u16),
            ("TO(0)", 0x5200),
            ("DF(2)", 0x5242),
            ("TG(3)", 0x5263),
            ("OSL(4)", 0x5284),
            ("TT(5)", 0x52C5),
            ("PDF(1)", 0x52E1),
        ] {
            let key = Keycode::parse(text).unwrap();
            assert_eq!(key.raw(), raw, "{text}");
            assert_eq!(key.name(), text);
        }
    }

    #[test]
    fn layer_tap_and_mod_tap() {
        let lt = Keycode::parse("LT(2,KC_A)").unwrap();
        assert_eq!(lt.raw(), 0x4204);
        assert_eq!(lt.name(), "LT(2,KC_A)");

        let mt = Keycode::parse("MT(LSFT,KC_A)").unwrap();
        assert_eq!(mt.raw(), 0x2204);
        assert_eq!(mt.name(), "MT(LSFT,KC_A)");
    }

    #[test]
    fn modified_keycodes() {
        let key = Keycode::parse("LCTL(KC_C)").unwrap();
        assert_eq!(key.raw(), 0x0106);
        assert_eq!(key.name(), "LCTL(KC_C)");

        let combo = Keycode::parse("LCTL|LSFT(KC_ESC)").unwrap();
        assert_eq!(combo.raw(), 0x0329);
        // 解析接受别名，显示统一回规范名
        assert_eq!(combo.name(), "LCTL|LSFT(KC_ESCAPE)");
    }

    #[test]
    fn macro_tapdance_custom() {
        assert_eq!(Keycode::parse("M(3)").unwrap().raw(), 0x7703);
        assert_eq!(Keycode::parse("TD(7)").unwrap().raw(), 0x5707);
        assert_eq!(Keycode::parse("KB(2)").unwrap().raw(), 0x7E02);
        assert_eq!(Keycode::parse("M(3)").unwrap().name(), "MACRO(3)");
        assert_eq!(Keycode::parse("KB(2)").unwrap().name(), "KB(2)");
    }

    #[test]
    fn numeric_and_hex_forms() {
        assert_eq!(
            Keycode::parse("0x0004").unwrap(),
            Keycode::parse("KC_A").unwrap()
        );
        assert_eq!(Keycode::parse("4").unwrap().raw(), 4);
    }

    #[test]
    fn extended_keycodes_are_named_and_parse_back() {
        let name = Keycode::new(0x7821);
        assert_eq!(name.name(), "QK_UNDERGLOW_MODE_NEXT");
        assert!(matches!(
            name.kind(),
            KeycodeKind::Named { raw: 0x7821, .. }
        ));
        assert_eq!(Keycode::parse("QK_UNDERGLOW_MODE_NEXT").unwrap(), name);
        assert_eq!(Keycode::new(0x7C03).name(), "QK_CLEAR_EEPROM");
        assert_eq!(Keycode::new(0x700B).name(), "QK_MAGIC_TOGGLE_GUI");
    }

    #[test]
    fn unknown_values_are_preserved() {
        // 0x7C01 是 QK_REBOOT（扩展表里有名字），用真正未定义的值测兜底
        let key = Keycode::new(0x7DFF);
        assert_eq!(key.kind(), KeycodeKind::Unknown(0x7DFF));
        assert_eq!(key.name(), "0x7DFF");
        assert_eq!(Keycode::parse("0x7DFF").unwrap(), key);
    }

    #[test]
    fn bad_input_is_rejected() {
        assert!(Keycode::parse("").is_err());
        assert!(Keycode::parse("KC_NOT_A_KEY").is_err());
        assert!(Keycode::parse("MO(").is_err());
        assert!(Keycode::parse("MO(abc)").is_err());
        assert!(Keycode::parse("LT(1)").is_err());
        assert!(Keycode::parse("UNKNOWN(KC_A)").is_err());
    }

    #[test]
    fn mods_bits_and_names() {
        assert_eq!(parse_mods("LCTL|LSFT").unwrap(), 0x03);
        assert_eq!(mods_name(0x03), "LCTL|LSFT");
        assert_eq!(mods_name(0), "MOD_NONE");
        assert!(parse_mods("HYPER").is_err());
    }

    #[test]
    fn zero_keycode_is_not_transparent() {
        // 零键码必须保留，不能被当成「空」丢掉
        assert_ne!(Keycode::NO, Keycode::TRANSPARENT);
        assert_eq!(Keycode::NO.raw(), 0);
    }

    /// 两张表必须升序且唯一：二分查找的前提，也顺手守住生成脚本的产物。
    #[test]
    fn keycode_tables_are_sorted_and_unique() {
        assert!(BASIC_KEYCODES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(
            EXTENDED_KEYCODES
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0)
        );
    }

    /// 全量比对：二分查找与旧的线性扫描在 0..=u16::MAX 上结果完全一致。
    #[test]
    fn binary_lookup_matches_linear_scan_for_every_value() {
        for usage in 0..=u8::MAX {
            let linear = BASIC_KEYCODES
                .iter()
                .find(|(value, _)| *value == usage)
                .map(|(_, name)| *name);
            assert_eq!(basic_name(usage), linear, "usage 0x{usage:02X}");
        }
        for raw in 0..=u16::MAX {
            let linear = EXTENDED_KEYCODES
                .iter()
                .find(|(value, _)| *value == raw)
                .map(|(_, name)| *name);
            let binary = EXTENDED_KEYCODES
                .binary_search_by_key(&raw, |(value, _)| *value)
                .ok()
                .map(|index| EXTENDED_KEYCODES[index].1);
            assert_eq!(binary, linear, "raw 0x{raw:04X}");
        }
    }
}
