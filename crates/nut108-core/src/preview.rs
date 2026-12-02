//! 律动帧镜像用的展开规则（主机侧与固件 `signalrgb_expand_compact()` 严格对齐）。
//!
//! 固件 compact 模式只推 21 颗锚点颜色 + 21 段电平，键区按「每列从下往上点亮
//! round(level × 列灯数 / 255) 颗」展开。这里把同一套展开放在 Rust 侧，前端
//! 只需渲染镜像帧，不再回读设备、也不增加任何 HID 流量。
//!
//! 展开表来自 `fixtures/layout/nut108-layout.json` 的固件常量逐字节副本：
//! 不要用 VIA 的 row/col 重新推导 `key_rank`，实测会与固件差两颗键（78/80）。

use crate::error::{Error, Result};
use crate::layout::Nut108Layout;
use crate::protocol::{ANCHOR_COUNT, KEY_LED_COUNT, LOGICAL_LED_COUNT};

/// 21 锚点 + 109 键的展开表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewLayout {
    key_anchor: [u8; KEY_LED_COUNT as usize],
    key_rank: [u8; KEY_LED_COUNT as usize],
    anchor_key_count: [u8; ANCHOR_COUNT as usize],
}

impl PreviewLayout {
    /// 从校验过的 fixture 构造展开表。
    pub fn from_layout(layout: &Nut108Layout) -> Result<Self> {
        layout.validate()?;
        let mut key_anchor = [0u8; KEY_LED_COUNT as usize];
        for (position, link) in layout.key_anchor.iter().enumerate() {
            key_anchor[position] = link.anchor_index as u8;
        }
        let key_rank: [u8; KEY_LED_COUNT as usize] = layout
            .key_rank
            .as_slice()
            .try_into()
            .map_err(|_| Error::Layout("key_rank 长度不是 109".into()))?;
        let anchor_key_count: [u8; ANCHOR_COUNT as usize] = layout
            .anchor_key_count
            .as_slice()
            .try_into()
            .map_err(|_| Error::Layout("anchor_key_count 长度不是 21".into()))?;
        Ok(Self {
            key_anchor,
            key_rank,
            anchor_key_count,
        })
    }

    /// 每锚点吸附的按键数（调试/对拍用）。
    #[must_use]
    pub const fn anchor_key_count(&self) -> &[u8; ANCHOR_COUNT as usize] {
        &self.anchor_key_count
    }

    /// 每键从下往上的序号（调试/对拍用）。
    #[must_use]
    pub const fn key_rank(&self) -> &[u8; KEY_LED_COUNT as usize] {
        &self.key_rank
    }

    /// 把一帧 compact 数据展开成 130 颗逻辑灯的颜色。
    ///
    /// `colors` 是 21 颗锚点（侧灯条）的 RGB，`levels` 是 `0x2B` 的 21 段电平。
    /// 返回值索引 0..109 是键，109..130 是锚点，与 `0x2D` 回读完全一致。
    #[must_use]
    pub fn expand_stream(
        &self,
        levels: &[u8; ANCHOR_COUNT as usize],
        colors: &[[u8; 3]; ANCHOR_COUNT as usize],
    ) -> [[u8; 3]; LOGICAL_LED_COUNT as usize] {
        let mut out = [[0u8, 0, 0]; LOGICAL_LED_COUNT as usize];
        out[KEY_LED_COUNT as usize..].copy_from_slice(colors);
        for (key, &anchor) in self.key_anchor.iter().enumerate() {
            let anchor = anchor as usize;
            // 固件：lit = (level * count + 127) / 255（16 位整数，四舍五入）。
            let lit =
                ((levels[anchor] as u16 * self.anchor_key_count[anchor] as u16 + 127) / 255) as u8;
            if self.key_rank[key] < lit {
                out[key] = colors[anchor];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../fixtures/layout/nut108-layout.json");

    fn preview() -> PreviewLayout {
        let layout = Nut108Layout::from_json(FIXTURE).expect("fixture 可解析");
        PreviewLayout::from_layout(&layout).expect("展开表可构造")
    }

    // 固件 signalrgb.c:94-103（69.1.0 / 69.0.2 起未变），逐字节对拍。
    const FIRMWARE_ANCHOR_KEY_COUNT: [u8; 21] = [
        5, 6, 6, 5, 5, 6, 5, 5, 5, 6, 6, 6, 4, 5, 4, 5, 4, 6, 5, 6, 4,
    ];
    const FIRMWARE_KEY_RANK: [u8; 109] = [
        5, 5, 4, 4, 5, 4, 4, 4, 5, 5, 5, 3, 4, 3, 4, 3, 5, 4, 5, 3, 4, 4, 4, 3, 3, 4, 3, 3, 3, 4,
        4, 4, 2, 3, 2, 3, 2, 4, 3, 4, 2, 3, 3, 3, 2, 2, 3, 2, 2, 2, 3, 3, 3, 1, 2, 1, 2, 1, 3, 2,
        3, 1, 2, 2, 1, 1, 2, 1, 1, 1, 2, 2, 2, 0, 1, 2, 1, 2, 1, 1, 2, 1, 0, 0, 1, 0, 0, 0, 1, 1,
        1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];

    #[test]
    fn tables_match_firmware_constants() {
        let preview = preview();
        assert_eq!(*preview.anchor_key_count(), FIRMWARE_ANCHOR_KEY_COUNT);
        assert_eq!(*preview.key_rank(), FIRMWARE_KEY_RANK);
    }

    #[test]
    fn anchor_colors_are_copied_regardless_of_levels() {
        let preview = preview();
        let colors = [[12u8, 34, 56]; 21];
        let frame = preview.expand_stream(&[0; 21], &colors);
        assert_eq!(&frame[109..], &colors);
        assert!(frame[..109].iter().all(|color| color == &[0, 0, 0]));
    }

    #[test]
    fn level_boundaries_follow_firmware_rounding() {
        // 锚点 0 有 5 颗键，rank 是 5,5,4,4,5（键 0..4 里只有 rank<lit 的亮）。
        // level*5/255 四舍五入：1→0、127→2、128→3、255→5。
        for (level, lit) in [(0u8, 0u8), (1, 0), (127, 2), (128, 3), (255, 5)] {
            let mut levels = [0u8; 21];
            levels[0] = level;
            let mut colors = [[0u8, 0, 0]; 21];
            colors[0] = [200, 100, 50];
            let frame = preview().expand_stream(&levels, &colors);
            let lit_keys = (0..109).filter(|key| frame[*key] == [200, 100, 50]).count();
            assert_eq!(lit_keys, lit as usize, "level {level} 的亮键数");
        }
    }

    #[test]
    fn each_column_never_exceeds_its_key_count() {
        let preview = preview();
        for level in 0..=255u8 {
            let mut levels = [0u8; 21];
            levels.fill(level);
            let frame = preview.expand_stream(&levels, &[[255, 255, 255]; 21]);
            let mut counts = [0usize; 21];
            for (key, color) in frame[..109].iter().enumerate() {
                if color == &[255, 255, 255] {
                    counts[preview.key_anchor[key] as usize] += 1;
                }
            }
            for (anchor, &count) in counts.iter().enumerate() {
                assert!(count <= preview.anchor_key_count()[anchor] as usize);
            }
        }
    }
}
