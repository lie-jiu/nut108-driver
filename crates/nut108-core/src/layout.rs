//! 布局映射：`fixtures/layout/nut108-layout.json` 的类型化视图与不变量校验。
//!
//! 3D 与 2D 只用 [`KeyLayout`]，两者共享同一份坐标，避免两套布局漂移。
//! 侧灯锚点不渲染成键帽，只用于灯效预览。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::indices::{AnchorIndex, KeyIndex, LogicalLedIndex, MatrixCellIndex, PhysicalLedIndex};
use crate::protocol::{ANCHOR_COUNT, KEY_LED_COUNT, LOGICAL_LED_COUNT, MATRIX_CELLS};

/// fixture 里的一颗键帽。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureKey {
    /// 可渲染键序 0..109。
    pub key_index: u16,
    /// 逻辑灯索引（应等于 `key_index`）。
    pub logical_led: u16,
    /// `g_led_config` 物理灯序。
    pub physical_led: u16,
    /// `row * 21 + col`。
    pub matrix_cell: u16,
    /// 矩阵行。
    pub row: u8,
    /// 矩阵列。
    pub col: u8,
    /// 相对键位单位。
    pub x: f32,
    /// 相对键位单位。
    pub y: f32,
    /// 宽度（单位键位）。
    pub w: f32,
    /// 高度（单位键位）。
    pub h: f32,
}

/// fixture 里的一个侧灯锚点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureAnchor {
    /// 锚点序 0..21。
    pub anchor_index: u16,
    /// 逻辑灯索引（应为 109 + `anchor_index`）。
    pub logical_led: u16,
    /// 物理灯序。
    pub physical_led: u16,
    /// 矩阵槽位。
    pub matrix_cell: u16,
    /// 矩阵行。
    pub row: u8,
    /// 矩阵列。
    pub col: u8,
    /// 物理 `x`（固件坐标，0–224）。
    pub x: i32,
    /// 物理 `y`（锚点恒为 64）。
    pub y: i32,
}

/// 按键灯 → 锚点的吸附关系（compact 推流用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyAnchor {
    /// 按键序。
    pub key_index: u16,
    /// 锚点序。
    pub anchor_index: u16,
}

/// fixture 里的数量与例外。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invariants {
    /// 矩阵槽位总数。
    pub matrix_cells: u16,
    /// 物理灯总数。
    pub physical_leds: u16,
    /// 逻辑灯总数。
    pub logical_leds: u16,
    /// 键数。
    pub keys: u16,
    /// 锚点数。
    pub anchors: u16,
    /// 共享同一矩阵单元的从灯：`"5,3" -> 99`。
    pub mirrored_cells: BTreeMap<String, u16>,
    /// 孤儿灯。
    pub orphan_physical_led: OrphanLed,
    /// 没有任何逻辑灯的矩阵槽位。
    pub unused_matrix_cells: Vec<u16>,
    /// `nut108-via` 里同一个物理键的多套 legend。
    pub via_duplicate_cells: Vec<String>,
    /// 锚点所在的矩阵行。
    pub anchor_row: Vec<u8>,
}

/// 孤儿灯：物理存在、但不在 130 颗逻辑灯里。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrphanLed {
    /// 物理灯序。
    pub physical_index: u16,
    /// 矩阵槽位。
    pub matrix_cell: u16,
}

/// fixture 根结构。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nut108Layout {
    /// schema 版本。
    pub schema_version: u32,
    /// 设备信息（原样保留）。
    pub device: serde_json::Value,
    /// 来源与哈希（原样保留）。
    pub sources: serde_json::Value,
    /// 数量与例外。
    pub invariants: Invariants,
    /// 109 颗键帽。
    pub keys: Vec<FixtureKey>,
    /// 21 个锚点。
    pub anchors: Vec<FixtureAnchor>,
    /// 109 条吸附关系。
    pub key_anchor: Vec<KeyAnchor>,
    /// 每个锚点吸附的按键数（固件 `signalrgb_anchor_key_count` 的逐字节副本）。
    #[serde(default)]
    pub anchor_key_count: Vec<u8>,
    /// 每颗键在所属锚点列里从下往上的序号（固件 `signalrgb_key_rank` 的逐字节副本）。
    #[serde(default)]
    pub key_rank: Vec<u8>,
    /// 生成时间；不参与校验。
    #[serde(default)]
    pub generated_at: Option<String>,
}

impl Nut108Layout {
    /// 从 JSON 文本解析。
    pub fn from_json(text: &str) -> Result<Self> {
        Ok(serde_json::from_str(text)?)
    }

    /// 校验 §6 的全部不变量。任何一条不满足都返回 [`Error::Layout`]。
    pub fn validate(&self) -> Result<()> {
        let fail = |msg: String| Err(Error::Layout(msg));

        if self.schema_version != 1 {
            return fail(format!(
                "schema_version 应为 1，实际 {}",
                self.schema_version
            ));
        }
        if self.invariants.matrix_cells != MATRIX_CELLS
            || self.invariants.logical_leds != LOGICAL_LED_COUNT
            || self.invariants.keys != KEY_LED_COUNT
            || self.invariants.anchors != ANCHOR_COUNT
        {
            return fail(format!(
                "数量不符：matrix {} / logical {} / keys {} / anchors {}",
                self.invariants.matrix_cells,
                self.invariants.logical_leds,
                self.invariants.keys,
                self.invariants.anchors
            ));
        }
        if self.keys.len() != KEY_LED_COUNT as usize {
            return fail(format!("keys 长度 {}", self.keys.len()));
        }
        if self.anchors.len() != ANCHOR_COUNT as usize {
            return fail(format!("anchors 长度 {}", self.anchors.len()));
        }

        let mut key_cells = BTreeSet::new();
        let mut physical = BTreeSet::new();
        for (position, key) in self.keys.iter().enumerate() {
            if key.key_index as usize != position || key.logical_led as usize != position {
                return fail(format!("keys[{position}] 的索引不连续"));
            }
            KeyIndex::new(key.key_index)?;
            LogicalLedIndex::new(key.logical_led)?;
            PhysicalLedIndex::new(key.physical_led)?;
            let cell = MatrixCellIndex::new(key.matrix_cell)?;
            if cell.row_col() != (key.row, key.col) {
                return fail(format!(
                    "keys[{position}] 的 matrix_cell {} 与 ({}, {}) 不符",
                    key.matrix_cell, key.row, key.col
                ));
            }
            if !key_cells.insert(key.matrix_cell) {
                return fail(format!("矩阵槽位 {} 被两颗键占用", key.matrix_cell));
            }
            if !physical.insert(key.physical_led) {
                return fail(format!("物理灯 {} 被两颗键占用", key.physical_led));
            }
        }

        let mut anchor_cells = BTreeSet::new();
        for (position, anchor) in self.anchors.iter().enumerate() {
            if anchor.anchor_index as usize != position
                || anchor.logical_led as usize != KEY_LED_COUNT as usize + position
            {
                return fail(format!("anchors[{position}] 的索引不连续"));
            }
            AnchorIndex::new(anchor.anchor_index)?;
            PhysicalLedIndex::new(anchor.physical_led)?;
            let cell = MatrixCellIndex::new(anchor.matrix_cell)?;
            if cell.row_col() != (anchor.row, anchor.col) {
                return fail(format!(
                    "anchors[{position}] 的 matrix_cell {} 与 ({}, {}) 不符",
                    anchor.matrix_cell, anchor.row, anchor.col
                ));
            }
            if !anchor_cells.insert(anchor.matrix_cell) {
                return fail(format!("锚点槽位 {} 重复", anchor.matrix_cell));
            }
            if !physical.insert(anchor.physical_led) {
                return fail(format!("物理灯 {} 被键和锚点同时占用", anchor.physical_led));
            }
            if !self.invariants.anchor_row.contains(&anchor.row) {
                return fail(format!("锚点落在第 {} 行", anchor.row));
            }
        }

        if let Some(overlap) = key_cells.intersection(&anchor_cells).next() {
            return fail(format!("矩阵槽位 {overlap} 同时属于键和锚点"));
        }

        let used: BTreeSet<u16> = key_cells.union(&anchor_cells).copied().collect();
        if used.len() != LOGICAL_LED_COUNT as usize {
            return fail(format!("并集 {} 个槽位，期望 130", used.len()));
        }
        let unused: BTreeSet<u16> = self
            .invariants
            .unused_matrix_cells
            .iter()
            .copied()
            .collect();
        if unused.len() != MATRIX_CELLS as usize - LOGICAL_LED_COUNT as usize {
            return fail(format!("unused 数量 {}", unused.len()));
        }
        if used.intersection(&unused).next().is_some() {
            return fail("unused 与已用槽位重叠".into());
        }
        let all: BTreeSet<u16> = used.union(&unused).copied().collect();
        if all.len() != MATRIX_CELLS as usize {
            return fail("已用 + unused 未覆盖 147 个槽位".into());
        }

        let orphan = PhysicalLedIndex::new(self.invariants.orphan_physical_led.physical_index)?;
        if physical.contains(&orphan.get()) {
            return fail("孤儿灯不应出现在逻辑灯里".into());
        }
        if self.invariants.mirrored_cells.len() != 1
            || self.invariants.mirrored_cells.get("5,3") != Some(&99)
        {
            return fail("镜像槽位应只有 (5,3): 99".into());
        }

        if self.key_anchor.len() != KEY_LED_COUNT as usize {
            return fail(format!("key_anchor 长度 {}", self.key_anchor.len()));
        }
        for (position, link) in self.key_anchor.iter().enumerate() {
            if link.key_index as usize != position {
                return fail(format!("key_anchor[{position}] 的键序不连续"));
            }
            if link.anchor_index >= ANCHOR_COUNT {
                return fail(format!("key_anchor[{position}] 锚点越界"));
            }
        }

        if self.anchor_key_count.len() != ANCHOR_COUNT as usize {
            return fail(format!(
                "anchor_key_count 长度 {}",
                self.anchor_key_count.len()
            ));
        }
        if self.key_rank.len() != KEY_LED_COUNT as usize {
            return fail(format!("key_rank 长度 {}", self.key_rank.len()));
        }
        let mut counted = [0u8; ANCHOR_COUNT as usize];
        for (position, link) in self.key_anchor.iter().enumerate() {
            let anchor = link.anchor_index as usize;
            counted[anchor] = counted[anchor].saturating_add(1);
            if self.key_rank[position] >= self.anchor_key_count[anchor] {
                return fail(format!("key_rank[{position}] 超出所属锚点的灯数"));
            }
        }
        if counted.as_slice() != self.anchor_key_count.as_slice() {
            return fail("anchor_key_count 与 key_anchor 统计不一致".into());
        }
        for anchor in 0..ANCHOR_COUNT as usize {
            let mut ranks: Vec<u8> = self
                .key_anchor
                .iter()
                .enumerate()
                .filter(|(_, link)| link.anchor_index as usize == anchor)
                .map(|(position, _)| self.key_rank[position])
                .collect();
            ranks.sort_unstable();
            let expected: Vec<u8> = (0..self.anchor_key_count[anchor]).collect();
            if ranks != expected {
                return fail(format!("锚点 {anchor} 的 key_rank 不是连续排列"));
            }
        }

        Ok(())
    }

    /// 转成 3D / 2D 共用的布局。
    pub fn key_layout(&self) -> Result<KeyLayout> {
        self.validate()?;
        let keys = self
            .keys
            .iter()
            .map(|key| {
                Ok(KeyLayoutItem {
                    key_index: KeyIndex::new(key.key_index)?,
                    matrix_cell: MatrixCellIndex::new(key.matrix_cell)?,
                    logical_led: LogicalLedIndex::new(key.logical_led)?,
                    x: key.x,
                    y: key.y,
                    w: key.w,
                    h: key.h,
                })
            })
            .collect::<Result<Vec<_>>>()?;

        let width = keys.iter().map(|k| k.x + k.w).fold(0.0_f32, f32::max);
        let height = keys.iter().map(|k| k.y + k.h).fold(0.0_f32, f32::max);
        Ok(KeyLayout {
            keys,
            width,
            height,
        })
    }

    /// 按键灯 → 锚点。
    #[must_use]
    pub fn anchor_of_key(&self, key: KeyIndex) -> Option<AnchorIndex> {
        let link = self.key_anchor.get(key.get() as usize)?;
        AnchorIndex::new(link.anchor_index).ok()
    }
}

/// 一颗键帽的布局项。`x/y/w/h` 是键位单位，与 VIA 布局一致。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeyLayoutItem {
    /// 键序。
    pub key_index: KeyIndex,
    /// 矩阵槽位。
    pub matrix_cell: MatrixCellIndex,
    /// 逻辑灯。
    pub logical_led: LogicalLedIndex,
    /// `x`。
    pub x: f32,
    /// `y`。
    pub y: f32,
    /// 宽度。
    pub w: f32,
    /// 高度。
    pub h: f32,
}

/// 3D 与 2D 共用的键位布局。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyLayout {
    /// 109 颗键。
    pub keys: Vec<KeyLayoutItem>,
    /// 包围盒宽。
    pub width: f32,
    /// 包围盒高。
    pub height: f32,
}

impl KeyLayout {
    /// 键数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 按键序取。
    #[must_use]
    pub fn get(&self, key: KeyIndex) -> Option<&KeyLayoutItem> {
        self.keys.get(key.get() as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../fixtures/layout/nut108-layout.json");

    fn fixture() -> Nut108Layout {
        Nut108Layout::from_json(FIXTURE).expect("fixture 可解析")
    }

    #[test]
    fn fixture_parses_and_validates() {
        let layout = fixture();
        layout.validate().expect("不变量全部成立");
        assert_eq!(layout.keys.len(), 109);
        assert_eq!(layout.anchors.len(), 21);
        assert_eq!(layout.key_anchor.len(), 109);
        assert_eq!(layout.anchor_key_count.len(), 21);
        assert_eq!(layout.key_rank.len(), 109);
    }

    #[test]
    fn counts_are_the_expected_constants() {
        let layout = fixture();
        assert_eq!(layout.invariants.matrix_cells, 147);
        assert_eq!(layout.invariants.physical_leds, 230);
        assert_eq!(layout.invariants.logical_leds, 130);
        assert_eq!(layout.invariants.mirrored_cells.get("5,3"), Some(&99));
        assert_eq!(layout.invariants.orphan_physical_led.physical_index, 10);
        assert_eq!(layout.invariants.orphan_physical_led.matrix_cell, 0);
        assert_eq!(layout.invariants.unused_matrix_cells.len(), 17);
        assert_eq!(layout.invariants.anchor_row, vec![6]);
    }

    #[test]
    fn key_layout_matches_keys() {
        let layout = fixture();
        let grid = layout.key_layout().expect("布局可生成");
        assert_eq!(grid.len(), 109);
        assert!(!grid.is_empty());
        assert!(grid.width > 20.0 && grid.width < 24.0);
        assert!(grid.height > 6.0);
        for (position, item) in grid.keys.iter().enumerate() {
            assert_eq!(item.key_index.get() as usize, position);
            assert_eq!(item.logical_led.get(), item.key_index.get());
        }
    }

    #[test]
    fn first_and_last_key_are_stable() {
        let layout = fixture();
        let first = &layout.keys[0];
        assert_eq!((first.row, first.col), (0, 1));
        assert_eq!(first.physical_led, 11);
        let last = &layout.keys[108];
        assert_eq!((last.row, last.col), (5, 18));
    }

    #[test]
    fn anchors_sit_on_row_six_and_increase_in_x() {
        let layout = fixture();
        for anchor in &layout.anchors {
            assert_eq!(anchor.row, 6);
            assert_eq!(anchor.y, 64);
        }
        let xs: Vec<i32> = layout.anchors.iter().map(|a| a.x).collect();
        assert!(xs.windows(2).all(|pair| pair[0] < pair[1]), "{xs:?}");
    }

    #[test]
    fn anchor_of_key_maps_into_range() {
        let layout = fixture();
        for raw in 0..KEY_LED_COUNT {
            let key = KeyIndex::new(raw).unwrap();
            let anchor = layout.anchor_of_key(key).expect("每颗键都有锚点");
            assert!(anchor.get() < ANCHOR_COUNT);
        }
    }

    #[test]
    fn tampered_fixture_is_rejected() {
        let mut layout = fixture();
        let duplicated = layout.keys[1].matrix_cell;
        layout.keys[0].matrix_cell = duplicated;
        assert!(layout.validate().is_err());

        let mut layout = fixture();
        layout.anchors.pop();
        assert!(layout.validate().is_err());

        let mut layout = fixture();
        layout.invariants.unused_matrix_cells.pop();
        assert!(layout.validate().is_err());

        let mut layout = fixture();
        layout.invariants.mirrored_cells.insert("5,3".into(), 98);
        assert!(layout.validate().is_err());

        let mut layout = fixture();
        layout.key_rank[0] = 99;
        assert!(layout.validate().is_err());

        let mut layout = fixture();
        layout.anchor_key_count[0] = 7;
        assert!(layout.validate().is_err());
    }
}
