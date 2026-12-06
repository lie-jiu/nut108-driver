//! 键码目录：改键页选择器与宏编辑器共用的一份扁平表。
//!
//! 由编译期常量派生，进程内不变：第一次调用时构造（约 700 项，含 `parse`），
//! 之后每次只 clone 一份返回。守护进程通过 `session.bootstrap` 把它发给界面，
//! CLI 与界面各自也能直接调 [`entries`]。
//!
//! 同一个 `raw` 只保留一条：`EXTENDED_KEYCODES` 已含 `QK_MACRO`..`QK_MACRO_15`
//! （0x7700–0x770F），与参数化的 `MACRO(0)`..`MACRO(15)` 撞值。前端 Mantine 的
//! `Select` 遇到重复 value 会直接抛错并卸载整棵 React 树（表现为黑屏），所以
//! 在数据源头去重；参数化名更适合宏编辑器，覆盖扩展表里的名字。

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Serialize;

use crate::keycode::Keycode;
use crate::keycode_table::{BASIC_KEYCODES, EXTENDED_KEYCODES};

/// VIA 定义（`nut108-via-v3.json`）里的 21 个 customKeycodes，按声明顺序
/// 落到 `QK_KB_0..20` = 0x7E00..0x7E14。用 shortName 显示，前面几项是设备
/// 专有功能；前灯/拾音模式都在这一段，必须能在改键页分配给按键。
const VIA_CUSTOM_KEYCODES: &[&str] = &[
    "DEV BT1", "DEV BT2", "DEV BT3", "DEV 2.4G", "DEV USB", "BATQ", "LED_TOG", "DEB_TOG",
    "KC_TESTW", "SYS_CUT", "RL_MOD", "RL_VAI", "RL_VAD", "MUS_CUT", "MUS_STA", "HS_DESK",
    "RL1_MOD", "RL1_VAI", "NUM_TOG", "FREQU_T", "BT_TEST",
];

/// 键码目录项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeycodeEntry {
    /// 原始键码。
    pub raw: u16,
    /// 显示名。
    pub name: String,
    /// 分类：special / basic / extended / layer / macro / custom。
    pub category: &'static str,
}

/// 取键码目录（已去重、已缓存）。
#[must_use]
pub fn entries() -> Vec<KeycodeEntry> {
    static CACHE: OnceLock<Vec<KeycodeEntry>> = OnceLock::new();
    CACHE.get_or_init(build).clone()
}

fn build() -> Vec<KeycodeEntry> {
    let mut entries = Vec::with_capacity(600);
    entries.push(KeycodeEntry {
        raw: 0,
        name: "KC_NO".into(),
        category: "special",
    });
    entries.push(KeycodeEntry {
        raw: 1,
        name: "KC_TRNS".into(),
        category: "special",
    });
    for (usage, name) in BASIC_KEYCODES {
        entries.push(KeycodeEntry {
            raw: u16::from(*usage),
            name: (*name).to_string(),
            category: "basic",
        });
    }
    for (raw, name) in EXTENDED_KEYCODES {
        entries.push(KeycodeEntry {
            raw: *raw,
            name: (*name).to_string(),
            category: "extended",
        });
    }
    for layer in 0..5u8 {
        for template in ["MO({layer})", "TG({layer})", "TO({layer})", "DF({layer})"] {
            let name = template.replace("{layer}", &layer.to_string());
            if let Ok(keycode) = Keycode::parse(&name) {
                entries.push(KeycodeEntry {
                    raw: keycode.raw(),
                    name,
                    category: "layer",
                });
            }
        }
    }
    for index in 0..16u8 {
        for template in ["MACRO({index})", "TD({index})"] {
            let name = template.replace("{index}", &index.to_string());
            if let Ok(keycode) = Keycode::parse(&name) {
                entries.push(KeycodeEntry {
                    raw: keycode.raw(),
                    name,
                    category: "macro",
                });
            }
        }
    }
    for (index, name) in VIA_CUSTOM_KEYCODES.iter().enumerate() {
        let raw = 0x7E00u16 + index as u16;
        entries.push(KeycodeEntry {
            raw,
            name: (*name).to_string(),
            category: "custom",
        });
    }
    for index in VIA_CUSTOM_KEYCODES.len()..32usize {
        let name = format!("KB({index})");
        if let Ok(keycode) = Keycode::parse(&name) {
            entries.push(KeycodeEntry {
                raw: keycode.raw(),
                name,
                category: "custom",
            });
        }
    }

    // 去重时后出现的覆盖先出现的：参数化名（`MACRO(0)`）比扩展表里的裸名更适合编辑器。
    let mut positions: HashMap<u16, usize> = HashMap::new();
    let mut unique: Vec<KeycodeEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if let Some(&index) = positions.get(&entry.raw) {
            unique[index] = entry;
        } else {
            positions.insert(entry.raw, unique.len());
            unique.push(entry);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_non_empty_and_unique() {
        let entries = entries();
        assert!(entries.len() > 600, "目录太小：{}", entries.len());
        let mut raws: Vec<u16> = entries.iter().map(|entry| entry.raw).collect();
        raws.sort_unstable();
        let before = raws.len();
        raws.dedup();
        assert_eq!(before, raws.len(), "目录里有重复 raw");
    }

    #[test]
    fn catalog_is_cached_between_calls() {
        assert_eq!(entries(), entries());
    }

    #[test]
    fn custom_keycodes_land_at_qk_kb() {
        let entries = entries();
        let find = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .map(|entry| entry.raw)
        };
        // 前灯条两个键必须可分配，且位置与固件 `QK_KB_16/17` 一致。
        assert_eq!(find("RL1_MOD"), Some(0x7E10));
        assert_eq!(find("RL1_VAI"), Some(0x7E11));
        assert_eq!(find("DEV USB"), Some(0x7E04));
    }

    #[test]
    fn parameterised_macro_names_win_over_extended_table() {
        let entries = entries();
        let macro_zero = entries
            .iter()
            .find(|entry| entry.raw == 0x7700)
            .expect("应有 QK_MACRO_0");
        assert_eq!(macro_zero.name, "MACRO(0)");
        assert_eq!(macro_zero.category, "macro");
    }
}
