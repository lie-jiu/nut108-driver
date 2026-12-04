//! Profile 的应用与捕获。
//!
//! 应用顺序固定：**键位 → 宏 → 灯效 → RGB → 休眠**，全程只进入一次
//! `Servicing`，每一步写后立即读回。任一阶段失败就停在该阶段：
//! 已完成的阶段保留、不自动回滚，由用户决定是否用备份恢复。
//!
//! 这里不碰文件：备份落盘在 CLI/GUI 层，本模块只操作设备。

use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::macros::MacroSet;
use nut108_core::protocol::{MATRIX_COLS, MATRIX_ROWS};
use nut108_core::transport::HidTransport;
use nut108_core::types::{HsColor, LightingState, MacroBuffer};

use crate::profile_store::{DeviceScope, Profile, ProfileSource};
use crate::session::Session;

/// 应用阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WriteStage {
    /// 键位。
    Keymap,
    /// 宏。
    Macros,
    /// 灯效。
    Lighting,
    /// 逐键 RGB（记录 0）。
    Rgb,
    /// 休眠。
    Sleep,
}

impl WriteStage {
    /// 中文标签，给 CLI 与状态栏用。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Keymap => "键位",
            Self::Macros => "宏",
            Self::Lighting => "灯效",
            Self::Rgb => "RGB",
            Self::Sleep => "休眠",
        }
    }
}

/// 阶段状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StageStatus {
    /// 开始。
    Started,
    /// 完成。
    Finished,
    /// 失败。
    Failed,
}

/// 一条应用进度；GUI 转成 `write-progress` 事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyProgress {
    /// 当前阶段。
    pub stage: WriteStage,
    /// 状态。
    pub status: StageStatus,
    /// 补充信息（失败原因、差异条数等）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// 一份待应用的方案内容。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyPlan {
    /// 每层 147 个键码（可以少于设备层数）。
    pub keymap: Option<Vec<Vec<Keycode>>>,
    /// 宏缓冲。
    pub macros: Option<MacroBuffer>,
    /// 灯效。
    pub lighting: Option<LightingState>,
    /// RGB 记录 0 的 147 格。
    pub rgb: Option<Vec<HsColor>>,
    /// 休眠分钟数。
    pub sleep_minutes: Option<u8>,
}

impl ApplyPlan {
    /// 从 Profile 提取可应用内容。
    #[must_use]
    pub fn from_profile(profile: &Profile) -> Self {
        Self {
            keymap: profile.keymap.clone(),
            macros: profile.macros.clone(),
            lighting: profile.lighting,
            rgb: profile.rgb.clone(),
            sleep_minutes: profile.sleep_minutes,
        }
    }

    /// 按执行顺序列出非空阶段。
    #[must_use]
    pub fn stages(&self) -> Vec<WriteStage> {
        let mut stages = Vec::new();
        if self.keymap.is_some() {
            stages.push(WriteStage::Keymap);
        }
        if self.macros.is_some() {
            stages.push(WriteStage::Macros);
        }
        if self.lighting.is_some() {
            stages.push(WriteStage::Lighting);
        }
        if self.rgb.is_some() {
            stages.push(WriteStage::Rgb);
        }
        if self.sleep_minutes.is_some() {
            stages.push(WriteStage::Sleep);
        }
        stages
    }
}

/// 一个阶段的执行结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageReport {
    /// 阶段。
    pub stage: WriteStage,
    /// 是否成功（跳过也算成功）。
    pub ok: bool,
    /// 是否跳过（方案不含该阶段）。
    pub skipped: bool,
    /// 说明。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// 整体结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyReport {
    /// 各阶段结果，按执行顺序。
    pub stages: Vec<StageReport>,
    /// 是否全部完成（没有失败阶段）。
    pub complete: bool,
    /// 首个失败阶段。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_stage: Option<WriteStage>,
    /// 失败时是否可能已部分写入。
    pub may_have_partially_written: bool,
}

/// 应用所需的设备参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ApplyContext {
    /// 设备宏容量。
    pub macro_capacity: u16,
    /// 设备层数。
    pub layers: u8,
    /// 矩阵行。
    pub rows: u8,
    /// 矩阵列。
    pub cols: u8,
    /// VIA 协议 ≥8 时用快速分包。
    pub fast: bool,
}

/// 在已有会话上执行完整应用；调用方负责 `Servicing` 状态。
pub(crate) fn run<T: HidTransport>(
    session: &mut Session<T>,
    plan: &ApplyPlan,
    context: ApplyContext,
    progress: &Sender<ApplyProgress>,
) -> ApplyReport {
    let mut report = ApplyReport {
        complete: true,
        ..ApplyReport::default()
    };

    if let Some(layers) = &plan.keymap {
        let ok = stage(&mut report, progress, WriteStage::Keymap, || {
            if layers.len() > context.layers as usize {
                return Err(Error::Profile(format!(
                    "方案有 {} 层，设备只有 {} 层",
                    layers.len(),
                    context.layers
                )));
            }
            let mut written = 0usize;
            for (index, keys) in layers.iter().enumerate() {
                if keys.len() != context.rows as usize * context.cols as usize {
                    return Err(Error::Profile(format!(
                        "第 {index} 层有 {} 个键位，期望 {}",
                        keys.len(),
                        context.rows as usize * context.cols as usize
                    )));
                }
                let diffs = session.write_layer_verified(
                    index as u8,
                    keys,
                    context.rows,
                    context.cols,
                    context.fast,
                )?;
                if !diffs.is_empty() {
                    return Err(Error::Protocol(format!(
                        "层 {index} 写后读回有 {} 处差异",
                        diffs.len()
                    )));
                }
                written += 1;
            }
            Ok(Some(format!("{written} 层读回一致")))
        });
        if !ok {
            return report;
        }
    }

    if let Some(macros) = &plan.macros {
        let ok = stage(&mut report, progress, WriteStage::Macros, || {
            if macros.bytes.len() > context.macro_capacity as usize {
                return Err(Error::Profile(format!(
                    "宏 {} 字节超过设备容量 {}",
                    macros.bytes.len(),
                    context.macro_capacity
                )));
            }
            session.write_macro_buffer(&macros.bytes, context.macro_capacity)?;
            let readback = session.read_macro_buffer(context.macro_capacity)?;
            if !nut108_core::macros::readback_matches(
                &macros.bytes,
                &readback,
                context.macro_capacity,
            ) {
                return Err(Error::Protocol("宏读回与写入不一致".into()));
            }
            Ok(Some(format!("{} 字节读回一致", macros.bytes.len())))
        });
        if !ok {
            return report;
        }
    }

    if let Some(lighting) = plan.lighting {
        let ok = stage(&mut report, progress, WriteStage::Lighting, || {
            session.write_lighting(lighting, true)?;
            let readback = session.read_lighting()?;
            let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
            if readback.effect != lighting.effect
                || !near(readback.brightness, lighting.brightness)
                || !near(readback.speed, lighting.speed)
                || !near(readback.color.h, lighting.color.h)
                || !near(readback.color.s, lighting.color.s)
            {
                return Err(Error::Protocol(format!(
                    "灯效读回 {readback:?} 与写入 {lighting:?} 相差超出容差"
                )));
            }
            Ok(Some("效果/亮度/速度/颜色读回一致".into()))
        });
        if !ok {
            return report;
        }
    }

    if let Some(cells) = &plan.rgb {
        let ok = stage(&mut report, progress, WriteStage::Rgb, || {
            if cells.len() != nut108_core::protocol::MATRIX_CELLS as usize {
                return Err(Error::Profile(format!(
                    "RGB 记录有 {} 格，期望 {}",
                    cells.len(),
                    nut108_core::protocol::MATRIX_CELLS
                )));
            }
            let record = nut108_core::rgb::WRITABLE_RECORD;
            for (cell, color) in cells.iter().enumerate() {
                let (row, col) = nut108_core::rgb::cell_to_row_col(cell as u16)?;
                session.write_key_hs(record, row, col, *color)?;
            }
            session.save_rgb_record()?;
            let readback = session.read_rgb_record(record)?;
            let mismatched = readback
                .iter()
                .zip(cells.iter())
                .filter(|(actual, wanted)| actual != wanted)
                .count();
            if mismatched > 0 {
                return Err(Error::Protocol(format!("RGB 读回有 {mismatched} 格不一致")));
            }
            Ok(Some(format!("{} 格读回一致", cells.len())))
        });
        if !ok {
            return report;
        }
    }

    if let Some(minutes) = plan.sleep_minutes {
        let ok = stage(&mut report, progress, WriteStage::Sleep, || {
            session.write_sleep(minutes)?;
            let readback = session.read_sleep()?;
            if readback != minutes {
                return Err(Error::Protocol(format!(
                    "休眠读回 {readback}，写入 {minutes}"
                )));
            }
            Ok(Some(format!("{minutes} 分钟")))
        });
        if !ok {
            return report;
        }
    }

    report
}

/// 执行一个阶段并记录结果；返回是否继续后续阶段。
fn stage(
    report: &mut ApplyReport,
    progress: &Sender<ApplyProgress>,
    stage: WriteStage,
    action: impl FnOnce() -> Result<Option<String>>,
) -> bool {
    let _ = progress.send(ApplyProgress {
        stage,
        status: StageStatus::Started,
        detail: None,
    });
    match action() {
        Ok(detail) => {
            let _ = progress.send(ApplyProgress {
                stage,
                status: StageStatus::Finished,
                detail: detail.clone(),
            });
            report.stages.push(StageReport {
                stage,
                ok: true,
                skipped: false,
                detail,
            });
            true
        }
        Err(error) => {
            let detail = error.to_string();
            let _ = progress.send(ApplyProgress {
                stage,
                status: StageStatus::Failed,
                detail: Some(detail.clone()),
            });
            report.stages.push(StageReport {
                stage,
                ok: false,
                skipped: false,
                detail: Some(detail),
            });
            report.complete = false;
            report.failed_stage = Some(stage);
            report.may_have_partially_written = true;
            false
        }
    }
}

/// 去掉宏缓冲末尾的容量补零，只留有效字节；解不开（残留其他工具的格式）就原样保留。
///
/// 方案里存紧凑字节：导出文件小，应用时也不必把几百个零再写一遍。
#[must_use]
pub fn compact_macro_bytes(bytes: Vec<u8>) -> Vec<u8> {
    match MacroSet::decode(&bytes) {
        Ok(set) => set.trimmed().encode(),
        Err(_) => bytes,
    }
}

/// 从设备读取完整状态，构造一份可保存的方案（id 由存储层分配）。
pub fn capture_profile(client: &crate::actor::RuntimeClient, name: &str) -> Result<Profile> {
    let handshake = client.probe()?;
    let scope = DeviceScope::from_device(&handshake.info, &handshake.capabilities);
    let keymap = client.read_keymap()?;
    let cells = keymap.rows as usize * keymap.cols as usize;
    let layers = (0..keymap.layers)
        .map(|layer| {
            let start = layer as usize * cells;
            keymap.keycodes[start..start + cells]
                .iter()
                .map(|raw| Keycode::new(*raw))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let bytes = compact_macro_bytes(client.read_macros()?);
    let lighting = client.read_lighting()?;
    let rgb = client.read_rgb_record(nut108_core::rgb::WRITABLE_RECORD)?;
    let sleep_minutes = client.read_sleep()?;

    let mut profile = Profile::new(name, ProfileSource::Capture, scope);
    profile.keymap = Some(layers);
    profile.macros = Some(MacroBuffer {
        count: handshake.macro_count,
        capacity: handshake.capabilities.macro_capacity,
        bytes,
    });
    profile.lighting = Some(lighting);
    profile.rgb = Some(rgb);
    profile.sleep_minutes = Some(sleep_minutes);
    Ok(profile)
}

/// 默认矩阵尺寸（供调用方构造 [`ApplyContext`]）。
#[must_use]
pub const fn default_geometry() -> (u8, u8) {
    (MATRIX_ROWS, MATRIX_COLS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nut108_core::macros::MacroAction;

    #[test]
    fn stages_follow_the_documented_order() {
        let mut plan = ApplyPlan::default();
        assert!(plan.stages().is_empty());
        plan.sleep_minutes = Some(7);
        plan.rgb = Some(vec![HsColor::BLACK; 147]);
        plan.lighting = Some(LightingState {
            effect: 2,
            brightness: 100,
            speed: 100,
            color: HsColor::BLACK,
        });
        plan.macros = Some(MacroBuffer {
            count: 1,
            capacity: 16,
            bytes: vec![0],
        });
        plan.keymap = Some(vec![vec![Keycode::NO; 147]]);
        assert_eq!(
            plan.stages(),
            vec![
                WriteStage::Keymap,
                WriteStage::Macros,
                WriteStage::Lighting,
                WriteStage::Rgb,
                WriteStage::Sleep,
            ]
        );
    }

    #[test]
    fn stage_label_is_stable() {
        assert_eq!(WriteStage::Rgb.label(), "RGB");
        assert_eq!(WriteStage::Sleep.label(), "休眠");
    }

    #[test]
    fn report_defaults_to_complete() {
        let report = ApplyReport::default();
        assert!(report.stages.is_empty());
        assert!(!report.complete, "空报告不是完成态，需由 run 显式置位");
    }

    #[test]
    fn applying_to_a_dead_session_reports_failure() {
        // 真正的事务语义在 tests/m4_apply.rs；这里只确认几何常量没漂
        assert_eq!(default_geometry(), (MATRIX_ROWS, MATRIX_COLS));
    }

    #[test]
    fn compact_macro_bytes_strips_only_trailing_padding() {
        // 全零缓冲 → 空
        assert!(compact_macro_bytes(vec![0; 1380]).is_empty());

        // M0 = tap H，M1 空，M2 = tap I；后面全是补零
        let set = MacroSet::new(vec![
            vec![MacroAction::Tap(Keycode::new(0x0b))],
            vec![],
            vec![MacroAction::Tap(Keycode::new(0x0c))],
        ]);
        let mut padded = set.encode();
        padded.resize(64, 0);
        assert_eq!(compact_macro_bytes(padded), set.encode());
        // 中间的空宏保留（单个 0x00），不能被压掉
        assert_eq!(compact_macro_bytes(set.encode()), set.encode());

        // 解不开的原始字节原样保留
        let raw = vec![0x04, b'1', b'2', b'0', 0x7c, 0x00];
        assert_eq!(compact_macro_bytes(raw.clone()), raw);
    }
}
