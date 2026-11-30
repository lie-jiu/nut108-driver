//! RGB record（逐键上色）的寻址模型。
//!
//! 协商自实机（2026-11-29）：
//!
//! * custom channel 0 有 4 个记录，每个记录 7×21 = 147 个矩阵位置；
//! * 每位置 2 字节，EEPROM 顺序 `[S, H]`；
//! * 单格读：`08 00 03 <record> <row> <col>` → `resp[6]=S, resp[7]=H`（**支持 0–3**）；
//! * 批量读：`08 00 04 <offsetHi> <offsetLo> <len>` → `resp[6..]`，
//!   最多 26 字节（13 格），**只对记录 0 生效**；
//! * 写：`07 00 03 <record> <row> <col> <H> <S>`；保存 `07 00 02 00`。
//!
//! 因为批量只覆盖记录 0，读记录 1–3 只能逐格读（147 次往返），
//! UI 必须提示这一点，不要假装「四通道一样快」。

use crate::error::{Error, Result};
use crate::protocol::{MATRIX_COLS, MATRIX_ROWS};

/// 记录数。
pub const RECORD_COUNT: u8 = 4;
/// 每个记录的矩阵位置数。
pub const CELLS_PER_RECORD: u16 = 147;
/// 批量读单包最多字节数（响应 `resp[6..32]`）。
pub const MAX_CHUNK_BYTES: u8 = 26;
/// 单包最多位置数（每位置 2 字节）。
pub const MAX_CHUNK_CELLS: u8 = 13;
/// 固件渲染用的逐键颜色记录（官方 `setKeyColor = 07 00 03 00 ...` 写记录 0）。
/// 早期误定为 3：写 3 读 3 自洽但物理不亮；2026-11-29 真机验证写记录 0 才驱动灯效。
pub const WRITABLE_RECORD: u8 = 0;

/// 校验记录号。
pub fn check_record(record: u8) -> Result<()> {
    if record < RECORD_COUNT {
        Ok(())
    } else {
        Err(Error::Profile("RGB 记录号超出 0..3".into()))
    }
}

/// 校验矩阵位置。
pub fn check_cell(cell: u16) -> Result<()> {
    if cell < CELLS_PER_RECORD {
        Ok(())
    } else {
        Err(Error::Profile("RGB 矩阵位置超出 0..147".into()))
    }
}

/// 只允许写固件渲染用的记录 0。
pub fn check_writable(record: u8) -> Result<()> {
    if record == WRITABLE_RECORD {
        Ok(())
    } else {
        Err(Error::Profile(
            "只允许写入逐键记录 0（固件渲染用）；1/2/3 仅只读".into(),
        ))
    }
}

/// 位置 → 字节偏移（相对该记录起点）。
pub const fn cell_offset(cell: u16) -> u16 {
    cell * 2
}

/// 一段连续位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellChunk {
    /// 起始位置。
    pub cell: u16,
    /// 位置数，≤ 13。
    pub count: u8,
}

/// 把 `[cell, cell+count)` 切成每包 ≤ 13 个位置。
pub fn plan_cell_chunks(cell: u16, count: u16) -> Vec<CellChunk> {
    let mut chunks = Vec::new();
    let mut consumed = 0u16;
    while consumed < count {
        let remain = count - consumed;
        let take = remain.min(u16::from(MAX_CHUNK_CELLS)) as u8;
        chunks.push(CellChunk {
            cell: cell + consumed,
            count: take,
        });
        consumed += u16::from(take);
    }
    chunks
}

/// 行/列 → 矩阵位置。
pub fn row_col_to_cell(row: u8, col: u8) -> Result<u16> {
    if row < MATRIX_ROWS && col < MATRIX_COLS {
        Ok(row as u16 * MATRIX_COLS as u16 + col as u16)
    } else {
        Err(Error::Profile("行/列超出 7×21".into()))
    }
}

/// 矩阵位置 → 行/列。
pub fn cell_to_row_col(cell: u16) -> Result<(u8, u8)> {
    if cell < CELLS_PER_RECORD {
        Ok((
            (cell / MATRIX_COLS as u16) as u8,
            (cell % MATRIX_COLS as u16) as u8,
        ))
    } else {
        Err(Error::Profile("矩阵位置超出 0..147".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_record_matches_official_set_key_color() {
        // 官方 setKeyColor = 07 00 03 00 <row> <col> <S> <H>，第三字节是 record 0。
        // 早期误定为 3：写 3 读 3 自洽但物理灯效不变；真机已验证只有记录 0 驱动灯光。
        assert_eq!(WRITABLE_RECORD, 0);
    }

    #[test]
    fn records_and_cells_are_checked() {
        assert!(check_record(0).is_ok());
        assert!(check_record(3).is_ok());
        assert!(check_record(4).is_err());
        assert!(check_cell(146).is_ok());
        assert!(check_cell(147).is_err());
        // 固件渲染读记录 0（官方 setKeyColor），只有它可写。
        assert!(check_writable(0).is_ok());
        for record in 1..4 {
            assert!(check_writable(record).is_err(), "记录 {record} 不能写");
        }
    }

    #[test]
    fn cell_chunks_cover_147_in_thirteen_cell_packets() {
        let chunks = plan_cell_chunks(0, CELLS_PER_RECORD);
        assert_eq!(chunks.len(), 12, "147 = 11×13 + 4");
        assert_eq!(chunks[0].count, 13);
        assert_eq!(chunks.last().unwrap().count, 4);
        let total: u16 = chunks.iter().map(|chunk| u16::from(chunk.count)).sum();
        assert_eq!(total, CELLS_PER_RECORD);
        for pair in chunks.windows(2) {
            assert_eq!(pair[0].cell + u16::from(pair[0].count), pair[1].cell);
        }
        assert!(chunks.iter().all(|chunk| chunk.count <= MAX_CHUNK_CELLS));
    }

    #[test]
    fn offsets_follow_eeprom_order() {
        assert_eq!(cell_offset(0), 0);
        assert_eq!(cell_offset(1), 2);
        assert_eq!(cell_offset(146), 292);
        // 一个记录 294 字节，整块 4 记录 1176 字节
        assert_eq!(u32::from(cell_offset(146)) + 2, 294);
    }

    #[test]
    fn row_col_round_trips() {
        for cell in 0..CELLS_PER_RECORD {
            let (row, col) = cell_to_row_col(cell).unwrap();
            assert_eq!(row_col_to_cell(row, col).ok(), Some(cell));
        }
        assert!(row_col_to_cell(7, 0).is_err());
        assert!(cell_to_row_col(147).is_err());
    }

    #[test]
    fn chunk_of_partial_range() {
        let chunks = plan_cell_chunks(140, 7);
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].cell == 140 && chunks[0].count == 7);
        let chunks = plan_cell_chunks(140, 20);
        assert_eq!(chunks.len(), 2);
        assert_eq!((chunks[0].cell, chunks[0].count), (140, 13));
        assert_eq!((chunks[1].cell, chunks[1].count), (153, 7));
    }
}
