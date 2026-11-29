//! 四套索引的强类型封装。
//!
//! | 类型 | 范围 | 含义 |
//! |---|---|---|
//! | [`MatrixCellIndex`] | 0..147 | RGB record 的 EEPROM 槽位 |
//! | [`PhysicalLedIndex`] | 0..230 | `g_led_config` 物理灯序 |
//! | [`LogicalLedIndex`] | 0..130 | 流式协议灯序（109 键 + 21 锚点） |
//! | [`KeyIndex`] | 0..109 | 可渲染键帽 |
//! | [`AnchorIndex`] | 0..21 | 侧灯条锚点 |
//!
//! 用 `TryFrom<u16>` 而不是 `From`：越界必须报错，不能截断。

use crate::error::{Error, Result};

macro_rules! index_type {
    ($name:ident, $len:expr, $doc:expr) => {
        #[doc = $doc]
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(u16);

        impl $name {
            /// 这个索引空间的长度（不含上界）。
            pub const LEN: u16 = $len;

            /// 构造索引；越界返回 [`Error::IndexOutOfRange`]。
            pub const fn new(value: u16) -> Result<Self> {
                if value < $len {
                    Ok(Self(value))
                } else {
                    Err(Error::IndexOutOfRange {
                        index: value,
                        limit: $len,
                    })
                }
            }

            /// 取出原始数值。
            #[must_use]
            pub const fn get(self) -> u16 {
                self.0
            }

            /// 在本索引空间内加偏移；溢出上界返回错误。
            pub const fn checked_add(self, offset: u16) -> Result<Self> {
                match self.0.checked_add(offset) {
                    Some(value) => Self::new(value),
                    None => Err(Error::IndexOutOfRange {
                        index: u16::MAX,
                        limit: $len,
                    }),
                }
            }
        }

        impl TryFrom<u16> for $name {
            type Error = Error;

            fn try_from(value: u16) -> Result<Self> {
                Self::new(value)
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

index_type!(
    MatrixCellIndex,
    147,
    "0..147：RGB record 的 EEPROM 槽位，`row * 21 + col`。"
);
index_type!(
    PhysicalLedIndex,
    230,
    "0..230：`g_led_config` 物理灯序，含 99 颗镜像从灯与 1 颗孤儿灯。"
);
index_type!(
    LogicalLedIndex,
    130,
    "0..130：流式逻辑灯，0–108 按键灯，109–129 侧灯锚点。"
);
index_type!(KeyIndex, 109, "0..109：可渲染键帽。");
index_type!(AnchorIndex, 21, "0..21：侧灯条锚点。");

/// 按键灯的逻辑灯索引区间是 `0..109`。
pub const KEY_LED_RANGE: core::ops::Range<u16> = 0..109;
/// 侧灯锚点的逻辑灯索引从 109 开始。
pub const ANCHOR_LED_START: u16 = 109;

impl LogicalLedIndex {
    /// 逻辑灯是否为按键灯（0..109）。
    #[must_use]
    pub const fn is_key(self) -> bool {
        self.0 < ANCHOR_LED_START
    }

    /// 逻辑灯是否为侧灯锚点（109..130）。
    #[must_use]
    pub const fn is_anchor(self) -> bool {
        self.0 >= ANCHOR_LED_START
    }

    /// 转成按键索引；不是按键灯时返回 `None`。
    #[must_use]
    pub const fn as_key(self) -> Option<KeyIndex> {
        if self.is_key() {
            Some(KeyIndex(self.0))
        } else {
            None
        }
    }

    /// 转成锚点索引；不是锚点灯时返回 `None`。
    #[must_use]
    pub const fn as_anchor(self) -> Option<AnchorIndex> {
        if self.0 >= ANCHOR_LED_START && self.0 < LogicalLedIndex::LEN {
            Some(AnchorIndex(self.0 - ANCHOR_LED_START))
        } else {
            None
        }
    }

    /// 锚点索引 → 逻辑灯索引。
    #[must_use]
    pub const fn from_anchor(anchor: AnchorIndex) -> Self {
        Self(anchor.0 + ANCHOR_LED_START)
    }
}

impl MatrixCellIndex {
    /// 由 `(row, col)` 计算槽位；越界返回错误。
    pub const fn from_row_col(row: u8, col: u8) -> Result<Self> {
        let value = row as u16 * crate::protocol::MATRIX_COLS as u16 + col as u16;
        if row < crate::protocol::MATRIX_ROWS && col < crate::protocol::MATRIX_COLS {
            Self::new(value)
        } else {
            Err(Error::IndexOutOfRange {
                index: value,
                limit: 147,
            })
        }
    }

    /// 拆回 `(row, col)`。
    #[must_use]
    pub const fn row_col(self) -> (u8, u8) {
        (
            (self.0 / crate::protocol::MATRIX_COLS as u16) as u8,
            (self.0 % crate::protocol::MATRIX_COLS as u16) as u8,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_match_protocol() {
        assert_eq!(MatrixCellIndex::LEN, 147);
        assert_eq!(LogicalLedIndex::LEN, 130);
        assert_eq!(KeyIndex::LEN, 109);
        assert_eq!(AnchorIndex::LEN, 21);
        assert_eq!(PhysicalLedIndex::LEN, 230);
    }

    #[test]
    fn out_of_range_is_error() {
        assert!(KeyIndex::new(109).is_err());
        assert!(AnchorIndex::new(21).is_err());
        assert!(LogicalLedIndex::new(130).is_err());
        assert!(MatrixCellIndex::new(147).is_err());
    }

    #[test]
    fn key_and_anchor_partition_the_logical_space() {
        for raw in 0..LogicalLedIndex::LEN {
            let led = LogicalLedIndex::new(raw).unwrap();
            assert_eq!(led.is_key(), led.as_key().is_some());
            assert_eq!(led.is_anchor(), led.as_anchor().is_some());
            assert_ne!(led.is_key(), led.is_anchor());
        }
    }

    #[test]
    fn anchor_conversion_round_trips() {
        for raw in 0..AnchorIndex::LEN {
            let anchor = AnchorIndex::new(raw).unwrap();
            let led = LogicalLedIndex::from_anchor(anchor);
            assert_eq!(led.as_anchor(), Some(anchor));
            assert!(led.is_anchor());
        }
    }

    #[test]
    fn matrix_cell_row_col_round_trips() {
        for raw in 0..MatrixCellIndex::LEN {
            let cell = MatrixCellIndex::new(raw).unwrap();
            let (row, col) = cell.row_col();
            assert_eq!(MatrixCellIndex::from_row_col(row, col).ok(), Some(cell));
            assert!(row < 7 && col < 21);
        }
    }

    #[test]
    fn matrix_cell_rejects_overlong_col() {
        assert!(MatrixCellIndex::from_row_col(0, 21).is_err());
        assert!(MatrixCellIndex::from_row_col(7, 0).is_err());
    }

    #[test]
    fn checked_add_stops_at_limit() {
        assert!(KeyIndex::new(108).unwrap().checked_add(1).is_err());
        assert_eq!(
            KeyIndex::new(100)
                .unwrap()
                .checked_add(8)
                .map(KeyIndex::get)
                .ok(),
            Some(108)
        );
    }
}
