//! 宏字节流编解码（VIA / QMK dynamic keymap 宏缓冲）。
//!
//! 格式来自 QMK `dynamic_keymap_macro_send()` → `send_string` 的 NVM 解析
//! （`quantum/send_string/send_string.c`）。每条宏以 `0x00` 结尾，
//! **每个控制码前必须有前缀 `0x01`（`SS_QMK_PREFIX`）**：
//!
//! | 字节序列 | 含义 | 后随 |
//! |---|---|---|
//! | `01 01` | 点按（tap） | 1 个键码字节 |
//! | `01 02` | 按下（down） | 1 个键码字节 |
//! | `01 03` | 抬起（up） | 1 个键码字节 |
//! | `01 04` | 延迟（delay） | 十进制数字（`0x30`–`0x39`），以 `0x7C`（`|`）结束 |
//!
//! 没有前缀的 `0x04` 会被当成普通 ASCII 字符（EOT，实际不产生按键），
//! 后面的数字则会原样打出——实机验证时输出过 `120|`，就是漏了前缀。
//!
//! 缓冲最后一个字节是「写入完成」标记：非 0 表示写入中断，固件会拒绝发送任何宏
//! （`dynamic_keymap_macro_send` 的守卫）。因此写缓冲必须以 `0x00` 收尾，
//! 且哨兵写在 `capacity - 1` 处。
//!
//! 容量与条数**必须来自设备**（`0x0D` / `0x0C`），不能按 QMK 默认 510 硬编码：
//! 实测这台 NUT108 是 16 条 / 1380 字节。

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::keycode::Keycode;

/// 控制码与分隔符。
pub mod opcode {
    /// 控制码前缀（`SS_QMK_PREFIX`）。
    pub const PREFIX: u8 = 0x01;
    /// 点按（`SS_TAP_CODE`）。
    pub const TAP: u8 = 0x01;
    /// 按下（`SS_DOWN_CODE`）。
    pub const DOWN: u8 = 0x02;
    /// 抬起（`SS_UP_CODE`）。
    pub const UP: u8 = 0x03;
    /// 延迟（`SS_DELAY_CODE`）。
    pub const DELAY: u8 = 0x04;
    /// 延迟参数结束符 `|`。
    pub const DELAY_END: u8 = 0x7C;
    /// 宏结束。
    pub const END: u8 = 0x00;
}

/// 一个宏动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroAction {
    /// 点按。
    Tap(Keycode),
    /// 按下。
    Down(Keycode),
    /// 抬起。
    Up(Keycode),
    /// 延迟（毫秒）。
    Delay(u16),
}

impl MacroAction {
    /// 编码成字节。
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        match self {
            Self::Tap(key) => vec![opcode::PREFIX, opcode::TAP, (key.raw() & 0xFF) as u8],
            Self::Down(key) => vec![opcode::PREFIX, opcode::DOWN, (key.raw() & 0xFF) as u8],
            Self::Up(key) => vec![opcode::PREFIX, opcode::UP, (key.raw() & 0xFF) as u8],
            Self::Delay(ms) => {
                let mut bytes = vec![opcode::PREFIX, opcode::DELAY];
                bytes.extend(ms.to_string().bytes());
                bytes.push(opcode::DELAY_END);
                bytes
            }
        }
    }

    /// 人类可读形式，用于 CLI 输出与日志。
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Tap(key) => format!("tap {}", key.name()),
            Self::Down(key) => format!("down {}", key.name()),
            Self::Up(key) => format!("up {}", key.name()),
            Self::Delay(ms) => format!("delay {ms}ms"),
        }
    }
}

/// 一组宏（每条是一串动作）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacroSet {
    /// 宏列表；顺序即设备上的 M0、M1……
    pub macros: Vec<Vec<MacroAction>>,
}

impl MacroSet {
    /// 新建。
    #[must_use]
    pub fn new(macros: Vec<Vec<MacroAction>>) -> Self {
        Self { macros }
    }

    /// 编码成完整缓冲（每条宏以 `0x00` 结尾）。
    ///
    /// 返回的字节**不含**容量填充；写入时由 [`crate::macros::pad_to_capacity`] 补零。
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for actions in &self.macros {
            for action in actions {
                bytes.extend(action.encode());
            }
            bytes.push(opcode::END);
        }
        bytes
    }

    /// 从缓冲解码；遇到末尾补零即停止。
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let mut macros = Vec::new();
        let mut current: Vec<MacroAction> = Vec::new();
        let mut index = 0usize;

        while index < bytes.len() {
            // 当前宏已收尾且剩余全是补零 → 后面没有更多宏了
            if current.is_empty() && bytes[index..].iter().all(|byte| *byte == 0) {
                break;
            }
            let byte = bytes[index];
            index += 1;
            if byte == opcode::END {
                macros.push(std::mem::take(&mut current));
                continue;
            }
            if byte != opcode::PREFIX {
                // 普通 ASCII 字符：设备会原样打出，我们保留为「未知动作」直接报错
                return Err(Error::Protocol(format!(
                    "偏移 {} 处是普通字符 0x{byte:02X}，控制码必须带 0x01 前缀",
                    index - 1
                )));
            }
            let control = *bytes
                .get(index)
                .ok_or_else(|| Error::Protocol("宏以 0x01 前缀结尾，缺少控制码".into()))?;
            index += 1;
            match control {
                opcode::TAP | opcode::DOWN | opcode::UP => {
                    let key = *bytes.get(index).ok_or_else(|| {
                        Error::Protocol(format!("宏在偏移 {index} 处缺少键码字节"))
                    })?;
                    index += 1;
                    let keycode = Keycode::new(u16::from(key));
                    current.push(match control {
                        opcode::TAP => MacroAction::Tap(keycode),
                        opcode::DOWN => MacroAction::Down(keycode),
                        _ => MacroAction::Up(keycode),
                    });
                }
                opcode::DELAY => {
                    let mut digits = String::new();
                    loop {
                        let byte = *bytes
                            .get(index)
                            .ok_or_else(|| Error::Protocol("宏延迟缺少 `|` 结束符".into()))?;
                        index += 1;
                        if byte == opcode::DELAY_END {
                            break;
                        }
                        if !byte.is_ascii_digit() {
                            return Err(Error::Protocol(format!(
                                "宏延迟里出现非数字字节 0x{byte:02X}"
                            )));
                        }
                        digits.push(char::from(byte));
                    }
                    let ms: u16 = digits
                        .parse()
                        .map_err(|_| Error::Protocol(format!("宏延迟数值非法 {digits:?}")))?;
                    current.push(MacroAction::Delay(ms));
                }
                other => {
                    return Err(Error::Protocol(format!(
                        "偏移 {} 处出现未知控制码 0x{other:02X}",
                        index - 1
                    )));
                }
            }
        }

        if !current.is_empty() {
            // 末尾没有 0x00：视为写入未完成
            return Err(Error::Protocol("宏缓冲在动作中途结束（缺少结束符）".into()));
        }
        Ok(Self { macros })
    }

    /// 去掉全空宏，避免把设备的空白槽位也写回去。
    #[must_use]
    pub fn trimmed(&self) -> Self {
        let mut macros = self.macros.clone();
        while macros.last().is_some_and(Vec::is_empty) {
            macros.pop();
        }
        Self { macros }
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.trimmed().macros.is_empty()
    }
}

/// 宏动作（界面编辑用的 DTO）。
///
/// `#[serde(tag = "kind")]` 的形状是前端契约：`{"kind":"tap","keycode":4}`。
/// 定义在 core 而不是界面层，是因为守护进程也要用同一份——两个进程各写一份
/// 序列化形状，迟早会漂移。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MacroActionDto {
    /// 点按。
    Tap {
        /// 键码。
        keycode: u16,
    },
    /// 按下。
    Down {
        /// 键码。
        keycode: u16,
    },
    /// 抬起。
    Up {
        /// 键码。
        keycode: u16,
    },
    /// 延迟。
    Delay {
        /// 毫秒。
        ms: u16,
    },
}

impl MacroActionDto {
    /// 转成设备动作。
    #[must_use]
    pub fn to_action(&self) -> MacroAction {
        match *self {
            Self::Tap { keycode } => MacroAction::Tap(Keycode::new(keycode)),
            Self::Down { keycode } => MacroAction::Down(Keycode::new(keycode)),
            Self::Up { keycode } => MacroAction::Up(Keycode::new(keycode)),
            Self::Delay { ms } => MacroAction::Delay(ms),
        }
    }

    /// 从设备动作转回 DTO。
    #[must_use]
    pub fn from_action(action: MacroAction) -> Self {
        match action {
            MacroAction::Tap(key) => Self::Tap { keycode: key.raw() },
            MacroAction::Down(key) => Self::Down { keycode: key.raw() },
            MacroAction::Up(key) => Self::Up { keycode: key.raw() },
            MacroAction::Delay(ms) => Self::Delay { ms },
        }
    }
}

/// 宏视图：条数、容量、已用字节与逐条动作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MacroView {
    /// 宏条数上限（来自设备 `0x0C`）。
    pub count: u8,
    /// 容量（字节，来自设备 `0x0D`）。
    pub capacity: u16,
    /// 已用字节。
    pub used: usize,
    /// 每条宏的动作。
    pub macros: Vec<Vec<MacroActionDto>>,
    /// 解析失败时的提示。
    pub warning: Option<String>,
}

impl MacroView {
    /// 从设备读到的原始缓冲构建。解析失败不报错，转成 `warning` 交给界面展示——
    /// 一条坏宏不该让整个宏页打不开。
    #[must_use]
    pub fn from_bytes(bytes: &[u8], count: u8, capacity: u16) -> Self {
        match MacroSet::decode(bytes) {
            Ok(set) => {
                let used = set.trimmed().encode().len();
                Self {
                    count,
                    capacity,
                    used,
                    macros: set
                        .macros
                        .into_iter()
                        .map(|actions| {
                            actions
                                .into_iter()
                                .map(MacroActionDto::from_action)
                                .collect()
                        })
                        .collect(),
                    warning: None,
                }
            }
            Err(error) => Self {
                count,
                capacity,
                used: 0,
                macros: Vec::new(),
                warning: Some(format!("设备上的宏无法解析：{error}")),
            },
        }
    }
}

/// 把编码结果补齐到容量；超出容量返回错误。
pub fn pad_to_capacity(bytes: &[u8], capacity: u16) -> Result<Vec<u8>> {
    if bytes.len() > capacity as usize {
        return Err(Error::Profile(format!(
            "宏内容 {} 字节，超过设备容量 {capacity}",
            bytes.len()
        )));
    }
    let mut padded = bytes.to_vec();
    padded.resize(capacity as usize, 0);
    Ok(padded)
}

/// 读回缓冲是否等于「写入字节 + 尾部补零到容量」。
///
/// 与 `pad_to_capacity(bytes, capacity)? == readback` 完全同义，但不再复制一份
/// 期望值：宏写回校验每次都会走这条路径。
#[must_use]
pub fn readback_matches(bytes: &[u8], readback: &[u8], capacity: u16) -> bool {
    let capacity = capacity as usize;
    if bytes.len() > capacity || readback.len() != capacity {
        return false;
    }
    readback[..bytes.len()] == bytes[..] && readback[bytes.len()..].iter().all(|&byte| byte == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> Keycode {
        Keycode::parse(name).unwrap()
    }

    #[test]
    fn tap_down_up_encode_as_qmk_bytes() {
        assert_eq!(
            MacroAction::Tap(key("KC_A")).encode(),
            vec![0x01, 0x01, 0x04]
        );
        assert_eq!(
            MacroAction::Down(key("KC_LSFT")).encode(),
            vec![0x01, 0x02, 0xE1]
        );
        assert_eq!(
            MacroAction::Up(key("KC_LSFT")).encode(),
            vec![0x01, 0x03, 0xE1]
        );
    }

    #[test]
    fn delay_uses_ascii_digits_and_pipe() {
        assert_eq!(MacroAction::Delay(250).encode(), b"\x01\x04250|".to_vec());
        assert_eq!(MacroAction::Delay(0).encode(), b"\x01\x040|".to_vec());
    }

    #[test]
    fn set_round_trips() {
        let set = MacroSet::new(vec![
            vec![
                MacroAction::Tap(key("KC_H")),
                MacroAction::Tap(key("KC_I")),
                MacroAction::Delay(120),
                MacroAction::Down(key("KC_LSFT")),
                MacroAction::Tap(key("KC_1")),
                MacroAction::Up(key("KC_LSFT")),
            ],
            vec![MacroAction::Tap(key("KC_ENTER"))],
        ]);
        let bytes = set.encode();
        assert_eq!(bytes.last(), Some(&0x00));
        assert_eq!(MacroSet::decode(&bytes).unwrap(), set);
    }

    #[test]
    fn empty_slots_are_trimmed() {
        let set = MacroSet::new(vec![vec![MacroAction::Tap(key("KC_A"))], vec![], vec![]]);
        assert_eq!(set.trimmed().macros.len(), 1);
        assert!(!set.is_empty());
        assert!(MacroSet::default().is_empty());
        // 全部为空槽位时 trimmed 为空
        assert!(MacroSet::new(vec![vec![], vec![]]).trimmed().is_empty());
    }

    #[test]
    fn decode_stops_at_trailing_zeros() {
        let bytes = [0x01, 0x01, 0x04, 0x00, 0x00, 0x00];
        let set = MacroSet::decode(&bytes).unwrap();
        assert_eq!(set.macros.len(), 1);
        assert_eq!(set.macros[0].len(), 1);
    }

    #[test]
    fn bad_input_is_rejected() {
        assert!(MacroSet::decode(&[0x01, 0x01]).is_err(), "缺少键码");
        assert!(MacroSet::decode(&[0x01, 0x04, 0x31]).is_err(), "缺 |");
        assert!(
            MacroSet::decode(&[0x01, 0x04, 0x41, 0x7C]).is_err(),
            "非数字"
        );
        assert!(MacroSet::decode(&[0x01, 0x09, 0x00]).is_err(), "未知控制码");
        assert!(MacroSet::decode(&[0x01, 0x01, 0x04]).is_err(), "缺少结束符");
        assert!(MacroSet::decode(&[0x01]).is_err(), "只有前缀");
        // 缺前缀 → 设备会当普通字符打出来，解码时必须拒绝
        assert!(MacroSet::decode(&[0x04, 0x31, 0x32, 0x30, 0x7C, 0x00]).is_err());
    }

    #[test]
    fn padding_respects_capacity() {
        let padded = pad_to_capacity(&[1, 4, 0], 1380).unwrap();
        assert_eq!(padded.len(), 1380);
        assert_eq!(&padded[..3], &[1, 4, 0]);
        assert!(pad_to_capacity(&[0; 1381], 1380).is_err());
    }

    /// 读回比对必须与「补齐后整体相等」完全同义，且不复制期望值。
    #[test]
    fn readback_matches_padded_compare() {
        for capacity in [0u16, 1, 4, 28, 1380] {
            for len in 0..=capacity as usize {
                let bytes: Vec<u8> = (0..len).map(|index| (index % 251) as u8).collect();
                let padded = pad_to_capacity(&bytes, capacity).unwrap();
                assert!(
                    readback_matches(&bytes, &padded, capacity),
                    "capacity {capacity} len {len}"
                );
                // 尾部任何一位非 0 都不算匹配（除非写入本身覆盖了那一位）。
                if !bytes.is_empty() {
                    let mut dirty = padded.clone();
                    dirty[len - 1] ^= 0xFF;
                    assert!(!readback_matches(&bytes, &dirty, capacity));
                }
            }
            // 超出容量：pad_to_capacity 报错，比对一律 false。
            let too_long = vec![0u8; capacity as usize + 1];
            assert!(!readback_matches(&too_long, &too_long, capacity));
        }
    }

    #[test]
    fn labels_are_human_readable() {
        assert_eq!(MacroAction::Tap(key("KC_A")).label(), "tap KC_A");
        assert_eq!(MacroAction::Delay(50).label(), "delay 50ms");
    }
}
