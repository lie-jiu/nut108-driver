//! keymap 字节流编解码：层偏移、28 字节分块、写回比对。
//!
//! 键码在缓冲里是**大端 16 位**，一个矩阵单元 2 字节；
//! 一层占 `rows * cols * 2` 字节（NUT108 为 7×21×2 = 294）。
//! 单包最多 28 字节（14 个键码），这是固件侧 `0x12`/`0x13` 的上限。

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::keycode::Keycode;
use crate::protocol::{MATRIX_COLS, MATRIX_ROWS};

/// 一个键码占的字节数。
pub const KEYCODE_BYTES: usize = 2;
/// 单包可传的最大字节数。
pub const MAX_CHUNK_BYTES: usize = 28;
/// 单包可传的最大键码数。
pub const MAX_CHUNK_KEYCODES: usize = MAX_CHUNK_BYTES / KEYCODE_BYTES;

/// 一层有多少个矩阵单元。
#[must_use]
pub const fn cells_per_layer(rows: u8, cols: u8) -> usize {
    rows as usize * cols as usize
}

/// 一层占多少字节。
#[must_use]
pub const fn bytes_per_layer(rows: u8, cols: u8) -> usize {
    cells_per_layer(rows, cols) * KEYCODE_BYTES
}

/// NUT108 固定几何下的单元数。
#[must_use]
pub const fn nut108_cells_per_layer() -> usize {
    cells_per_layer(MATRIX_ROWS, MATRIX_COLS)
}

/// 一个分块。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    /// 字节偏移（相对整个 keymap 缓冲）。
    pub offset: u32,
    /// 本块字节数，≤ 28。
    pub len: u8,
}

/// 把一段字节按 28 字节切块，`base_offset` 是这段在整个缓冲里的起点。
#[must_use]
pub fn plan_chunks(base_offset: u32, total_bytes: usize) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut consumed = 0usize;
    while consumed < total_bytes {
        let len = (total_bytes - consumed).min(MAX_CHUNK_BYTES);
        chunks.push(Chunk {
            offset: base_offset + consumed as u32,
            len: len as u8,
        });
        consumed += len;
    }
    chunks
}

/// 某一层第一个单元的字节偏移。
#[must_use]
pub fn layer_offset(layer: u8, rows: u8, cols: u8) -> u32 {
    layer as u32 * bytes_per_layer(rows, cols) as u32
}

/// 编码：键码 → 大端字节。
#[must_use]
pub fn encode(keycodes: &[Keycode]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(keycodes.len() * KEYCODE_BYTES);
    for keycode in keycodes {
        bytes.extend_from_slice(&keycode.raw().to_be_bytes());
    }
    bytes
}

/// 解码：大端字节 → 键码。长度必须为偶数。
pub fn decode(bytes: &[u8]) -> Result<Vec<Keycode>> {
    if !bytes.len().is_multiple_of(KEYCODE_BYTES) {
        return Err(Error::Protocol(format!(
            "keymap 字节数 {} 不是 2 的倍数",
            bytes.len()
        )));
    }
    Ok(bytes
        .chunks(KEYCODE_BYTES)
        .map(|pair| Keycode::new(u16::from_be_bytes([pair[0], pair[1]])))
        .collect())
}

/// 一处差异。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyDiff {
    /// 在一层内的单元序号（0..147）。
    pub cell: u16,
    /// 预期值。
    pub expected: Keycode,
    /// 设备上的实际值。
    pub actual: Keycode,
}

/// 逐单元比对；长度不一致视为错误。
pub fn diff(expected: &[Keycode], actual: &[Keycode]) -> Result<Vec<KeyDiff>> {
    if expected.len() != actual.len() {
        return Err(Error::Protocol(format!(
            "比对长度不一致：预期 {}，实际 {}",
            expected.len(),
            actual.len()
        )));
    }
    Ok(expected
        .iter()
        .zip(actual.iter())
        .enumerate()
        .filter(|(_, (left, right))| left != right)
        .map(|(index, (left, right))| KeyDiff {
            cell: index as u16,
            expected: *left,
            actual: *right,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_geometry_is_294_bytes() {
        assert_eq!(nut108_cells_per_layer(), 147);
        assert_eq!(bytes_per_layer(7, 21), 294);
        assert_eq!(layer_offset(0, 7, 21), 0);
        assert_eq!(layer_offset(1, 7, 21), 294);
        assert_eq!(layer_offset(4, 7, 21), 1176);
    }

    #[test]
    fn chunk_plan_covers_layer_exactly() {
        let chunks = plan_chunks(layer_offset(1, 7, 21), bytes_per_layer(7, 21));
        assert_eq!(chunks.len(), 11, "294 = 10×28 + 14");
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.len as usize <= MAX_CHUNK_BYTES)
        );
        let total: usize = chunks.iter().map(|chunk| chunk.len as usize).sum();
        assert_eq!(total, 294);
        assert_eq!(chunks[0].offset, 294);
        assert_eq!(chunks.last().unwrap().len, 14);
        // 偏移连续
        for pair in chunks.windows(2) {
            assert_eq!(pair[0].offset + u32::from(pair[0].len), pair[1].offset);
        }
    }

    #[test]
    fn encode_decode_round_trip_keeps_zero_keycodes() {
        let keys = vec![
            Keycode::NO,
            Keycode::TRANSPARENT,
            Keycode::parse("KC_A").unwrap(),
            Keycode::parse("MO(1)").unwrap(),
            Keycode::new(0xFFFF),
        ];
        let bytes = encode(&keys);
        assert_eq!(bytes.len(), 10);
        assert_eq!(&bytes[..4], &[0x00, 0x00, 0x00, 0x01]);
        assert_eq!(decode(&bytes).unwrap(), keys);
    }

    #[test]
    fn big_endian_order_matches_firmware() {
        // 0x5220 = MO(0) → [0x52, 0x20]
        let bytes = encode(&[Keycode::new(0x5220)]);
        assert_eq!(bytes, vec![0x52, 0x20]);
    }

    #[test]
    fn odd_length_is_rejected() {
        assert!(decode(&[0x00]).is_err());
        assert!(decode(&[]).unwrap().is_empty());
    }

    #[test]
    fn diff_reports_changed_cells_only() {
        let before = vec![Keycode::new(4), Keycode::new(5), Keycode::new(6)];
        let after = vec![Keycode::new(4), Keycode::new(9), Keycode::new(6)];
        let diffs = diff(&before, &after).unwrap();
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].cell, 1);
        assert_eq!(diffs[0].expected.raw(), 5);
        assert_eq!(diffs[0].actual.raw(), 9);
        assert!(diff(&before, &before).unwrap().is_empty());
        assert!(diff(&before, &after[..2]).is_err());
    }
}
