//! 逐键上色预设（主机侧保存）。
//!
//! 预设只保存**用户锁定的格子与颜色**（`paintLocked` + 草稿颜色），不保存
//! 任何从设备回读的 RGB 记录——RGB 记录 0 里可能混着固件灯效渲染出的颜色，
//! 回读会把别的灯效读进预设里。
//!
//! 存储纪律：
//! - 每个预设一个 `<id>.json`，写盘走「临时文件 → flush → 原子替换」；
//! - 写盘时持 [`LeaseKind::Preset`] 独立文件锁，与设备租约分开；
//! - 损坏 JSON 不覆盖、不删除，重命名为 `.broken.<时间戳>.json` 保留诊断，
//!   且后续 `list()` 会跳过已隔离文件（不再反复改名）；
//! - `id` 只允许 `[A-Za-z0-9_-]`，从外部来的 id 一律校验，防止路径穿越。

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use nut108_core::error::{Error, Result};
use nut108_core::protocol::MATRIX_CELLS;

use crate::lease::{FileLease, LeaseKind};

/// 预设文件格式标识。
pub const PAINT_PRESET_FORMAT: &str = "nut108.paint-preset";
/// 当前 schema 版本。
pub const PAINT_PRESET_VERSION: u32 = 1;
/// 上色预设数量上限。
pub const MAX_PRESETS: usize = 20;
/// 单个预设文件大小上限。
pub const MAX_PRESET_BYTES: u64 = 64 * 1024;
/// 预设名最大字符数。
pub const MAX_NAME_CHARS: usize = 32;

/// 一个上色格：矩阵格号 + H/S 颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaintCell {
    /// 矩阵格 0–146。
    pub cell: u8,
    /// 色相 0–255。
    pub h: u8,
    /// 饱和度 0–255。
    pub s: u8,
}

/// 一份逐键上色预设。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaintPreset {
    /// 固定为 [`PAINT_PRESET_FORMAT`]。
    pub format: String,
    /// schema 版本。
    pub version: u32,
    /// 稳定 id（文件名）。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 创建时间（UTC ISO8601）。
    pub created_at: String,
    /// 最后修改时间（UTC ISO8601）。
    pub updated_at: String,
    /// 锁定的格子与颜色（只含锁定格，按 `cell` 升序）。
    pub cells: Vec<PaintCell>,
}

impl PaintPreset {
    /// 新建一个预设骨架（`id` 由存储层生成）。
    #[must_use]
    pub fn new(name: impl Into<String>, cells: Vec<PaintCell>) -> Self {
        let now = now_iso8601();
        Self {
            format: PAINT_PRESET_FORMAT.to_string(),
            version: PAINT_PRESET_VERSION,
            id: String::new(),
            name: name.into(),
            created_at: now.clone(),
            updated_at: now,
            cells,
        }
    }

    /// 浅校验：格式、版本、名字、id、格子范围与去重。
    pub fn validate(&self) -> Result<()> {
        if self.format != PAINT_PRESET_FORMAT {
            return Err(Error::Preset(format!(
                "未知格式 {:?}（期望 {PAINT_PRESET_FORMAT}）",
                self.format
            )));
        }
        if self.version != PAINT_PRESET_VERSION {
            return Err(Error::Preset(format!(
                "不支持的版本 {}（本版只认 {PAINT_PRESET_VERSION}）",
                self.version
            )));
        }
        validate_name(&self.name)?;
        if self.id.is_empty() {
            return Err(Error::Preset("预设 id 为空".into()));
        }
        validate_id(&self.id)?;
        validate_cells(&self.cells)?;
        Ok(())
    }
}

/// 校验格子：非空、不超过矩阵格数、格号在范围内且不重复。
fn validate_cells(cells: &[PaintCell]) -> Result<()> {
    if cells.is_empty() {
        return Err(Error::Preset("预设不含任何上色格".into()));
    }
    if cells.len() > MATRIX_CELLS as usize {
        return Err(Error::Preset(format!(
            "上色格 {} 个，超过矩阵格数 {MATRIX_CELLS}",
            cells.len()
        )));
    }
    let mut seen = BTreeSet::new();
    for cell in cells {
        if usize::from(cell.cell) >= MATRIX_CELLS as usize {
            return Err(Error::Preset(format!(
                "格号 {} 超出 0..{MATRIX_CELLS}",
                cell.cell
            )));
        }
        if !seen.insert(cell.cell) {
            return Err(Error::Preset(format!("格号 {} 重复", cell.cell)));
        }
    }
    Ok(())
}

/// 一个损坏的预设文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenPreset {
    /// 原路径。
    pub path: PathBuf,
    /// 隔离后的路径；改名失败时为 `None`。
    pub quarantined: Option<PathBuf>,
    /// 解析失败原因。
    pub reason: String,
}

/// 一次列表结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetListing {
    /// 可用预设，按 `updated_at` 降序。
    pub presets: Vec<PaintPreset>,
    /// 被隔离的损坏文件。
    pub broken: Vec<BrokenPreset>,
}

/// 文件式上色预设存储。
#[derive(Debug, Clone)]
pub struct PaintPresetStore {
    root: PathBuf,
    lock_dir: PathBuf,
}

impl PaintPresetStore {
    /// 指定目录构造；`root` 存预设，`lock_dir` 放互斥锁文件。
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, lock_dir: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            lock_dir: lock_dir.into(),
        }
    }

    /// 默认位置：`%LOCALAPPDATA%\nut108\paint-presets`。
    #[must_use]
    pub fn open_default() -> Self {
        let base = crate::connect::data_dir();
        Self::new(base.join("paint-presets"), base)
    }

    /// 便携模式：预设放程序目录下的 `paint-presets`，锁也放程序目录。
    pub fn open_portable(program_dir: &Path) -> Result<Self> {
        let root = program_dir.join("paint-presets");
        ensure_writable(program_dir)?;
        ensure_writable(&root)?;
        Ok(Self::new(root, program_dir.to_path_buf()))
    }

    /// 预设目录。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 列出全部预设。损坏文件会被隔离成 `.broken.<时间>.json` 并跳过。
    pub fn list(&self) -> Result<PresetListing> {
        let mut listing = PresetListing::default();
        if !self.root.exists() {
            return Ok(listing);
        }
        let entries = fs::read_dir(&self.root)
            .map_err(|error| Error::Io(format!("读取预设目录失败: {error}")))?;
        for entry in entries {
            let entry = entry.map_err(|error| Error::Io(format!("遍历预设目录失败: {error}")))?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            // 已隔离的损坏文件不再参与列表，也不能被再次隔离改名。
            if name.contains(".broken.") {
                continue;
            }
            match self.load_path(&path) {
                Ok(preset) => listing.presets.push(preset),
                Err(reason) => {
                    let quarantined = quarantine(&path).ok();
                    listing.broken.push(BrokenPreset {
                        path,
                        quarantined,
                        reason: reason.to_string(),
                    });
                }
            }
        }
        listing.presets.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(listing)
    }

    /// 已保存预设数量。
    pub fn count(&self) -> Result<usize> {
        Ok(self.list()?.presets.len())
    }

    /// 按 id 读取。
    pub fn load(&self, id: &str) -> Result<PaintPreset> {
        validate_id(id)?;
        self.load_path(&self.path_for(id))
    }

    /// 新建或更新一个预设。
    ///
    /// - `id` 为空时生成新 id；
    /// - 新建时在持有文件锁后检查数量上限；
    /// - 写入前规范化格子顺序并原子替换文件。
    pub fn save(&self, preset: &mut PaintPreset) -> Result<()> {
        if preset.id.is_empty() {
            preset.id = self.generate_id();
        }
        preset.format = PAINT_PRESET_FORMAT.to_string();
        preset.version = PAINT_PRESET_VERSION;
        preset.cells.sort_by_key(|cell| cell.cell);
        preset.validate()?;
        self.ensure_root()?;

        let path = self.path_for(&preset.id);
        let _lease = FileLease::acquire(&self.lock_dir, LeaseKind::Preset, "paint-presets")?;
        if !path.exists() && self.count_entries()? >= MAX_PRESETS {
            return Err(Error::Preset(format!(
                "上色预设数量已达上限（{MAX_PRESETS} 个）"
            )));
        }
        let text = serde_json::to_string_pretty(preset)?;
        write_atomic(&path, text.as_bytes())
    }

    /// 删除预设。不存在视为错误，避免 UI 静默成功。
    pub fn delete(&self, id: &str) -> Result<()> {
        validate_id(id)?;
        let path = self.path_for(id);
        if !path.exists() {
            return Err(Error::Preset(format!("预设 {id} 不存在")));
        }
        let _lease = FileLease::acquire(&self.lock_dir, LeaseKind::Preset, "paint-presets")?;
        fs::remove_file(&path).map_err(|error| Error::Io(format!("删除预设失败: {error}")))
    }

    /// 重命名。
    pub fn rename(&self, id: &str, name: &str) -> Result<PaintPreset> {
        validate_name(name)?;
        let mut preset = self.load(id)?;
        preset.name = name.to_string();
        preset.updated_at = now_iso8601();
        self.save(&mut preset)?;
        Ok(preset)
    }

    /// 目录内未隔离的 `.json` 文件数（调用方必须已持有预设锁）。
    fn count_entries(&self) -> Result<usize> {
        let entries = fs::read_dir(&self.root)
            .map_err(|error| Error::Io(format!("读取预设目录失败: {error}")))?;
        Ok(entries
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| !name.contains(".broken."))
            })
            .count())
    }

    fn ensure_root(&self) -> Result<()> {
        fs::create_dir_all(&self.root)
            .map_err(|error| Error::Io(format!("创建预设目录失败: {error}")))
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }

    fn load_path(&self, path: &Path) -> Result<PaintPreset> {
        let metadata = fs::metadata(path)
            .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
        if metadata.len() > MAX_PRESET_BYTES {
            return Err(Error::Preset(format!(
                "预设文件 {} 字节，超过上限 {MAX_PRESET_BYTES}",
                metadata.len()
            )));
        }
        let text = fs::read_to_string(path)
            .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
        let preset: PaintPreset = serde_json::from_str(&text)?;
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        if preset.id != stem {
            return Err(Error::Preset(format!(
                "文件 id {:?} 与文件名 {:?} 不一致",
                preset.id, stem
            )));
        }
        preset.validate()?;
        Ok(preset)
    }

    fn generate_id(&self) -> String {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let base = format!("pp-{millis}");
        if !self.path_for(&base).exists() {
            return base;
        }
        for suffix in 2..1000u16 {
            let candidate = format!("{base}-{suffix}");
            if !self.path_for(&candidate).exists() {
                return candidate;
            }
        }
        format!("{base}-{}", std::process::id())
    }
}

fn validate_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(Error::Preset("预设名不能为空".into()));
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Preset(format!("预设名超过 {MAX_NAME_CHARS} 个字符")));
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 80 {
        return Err(Error::Preset(format!("预设 id 非法: {id:?}")));
    }
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(Error::Preset(format!("预设 id 含非法字符: {id:?}")));
    }
    Ok(())
}

/// 损坏文件改名保留，绝不覆盖原内容。
fn quarantine(path: &Path) -> Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("preset.json");
    let target = path.with_file_name(format!("{name}.broken.{stamp}.json"));
    fs::rename(path, &target).map_err(|error| Error::Io(format!("隔离损坏预设失败: {error}")))?;
    Ok(target)
}

/// 原子替换：临时文件 → flush → rename。
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::Io("目标路径没有父目录".into()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("preset.json");
    let tmp = parent.join(format!(".{name}.tmp-{}", std::process::id()));

    let result = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&tmp);
        return Err(Error::Io(format!("写入预设失败: {error}")));
    }
    Ok(())
}

/// 便携模式的前置检查：目录可写，否则明确报错。
fn ensure_writable(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)
        .map_err(|error| Error::Io(format!("创建目录 {} 失败: {error}", dir.display())))?;
    let probe = dir.join(format!(".nut108-write-probe-{}", std::process::id()));
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(error) => Err(Error::Io(format!(
            "目录 {} 不可写（便携模式需要程序目录可写）: {error}",
            dir.display()
        ))),
    }
}

/// 当前 UTC 时间，`YYYY-MM-DDTHH:MM:SSZ`。
#[must_use]
pub fn now_iso8601() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    format_iso8601(seconds)
}

/// Unix 秒 → `YYYY-MM-DDTHH:MM:SSZ`。
#[must_use]
pub fn format_iso8601(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        (rest % 3_600) / 60,
        rest % 60
    )
}

/// Howard Hinnant 的 `civil_from_days`：天序 → 公历年月日。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(tag: &str) -> PaintPresetStore {
        let base = std::env::temp_dir().join(format!("nut108-preset-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        PaintPresetStore::new(base.join("paint-presets"), base)
    }

    fn sample(name: &str) -> PaintPreset {
        PaintPreset::new(
            name,
            vec![
                PaintCell {
                    cell: 40,
                    h: 0,
                    s: 235,
                },
                PaintCell {
                    cell: 12,
                    h: 90,
                    s: 230,
                },
            ],
        )
    }

    #[test]
    fn save_list_and_load_round_trip() {
        let store = temp_store("round-trip");
        let mut preset = sample("红色 WASD");
        store.save(&mut preset).unwrap();

        let listing = store.list().unwrap();
        assert_eq!(listing.presets.len(), 1);
        assert_eq!(listing.presets[0].id, preset.id);
        assert!(listing.broken.is_empty());
        // 保存时按格号排序，读回稳定。
        assert_eq!(listing.presets[0].cells[0].cell, 12);

        let loaded = store.load(&preset.id).unwrap();
        assert_eq!(loaded, preset);
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn twenty_presets_is_the_limit() {
        let store = temp_store("limit");
        for index in 0..MAX_PRESETS {
            let mut preset = sample(&format!("预设 {index}"));
            store.save(&mut preset).unwrap();
        }
        let mut overflow = sample("超限");
        let error = store.save(&mut overflow).unwrap_err();
        assert_eq!(error.code(), "preset");
        assert!(error.to_string().contains("上限"));
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn rename_and_delete() {
        let store = temp_store("crud");
        let mut preset = sample("原预设");
        store.save(&mut preset).unwrap();

        let renamed = store.rename(&preset.id, "改名后").unwrap();
        assert_eq!(renamed.name, "改名后");
        assert_eq!(store.load(&preset.id).unwrap().name, "改名后");

        store.delete(&preset.id).unwrap();
        assert_eq!(store.count().unwrap(), 0);
        assert!(store.delete(&preset.id).is_err());
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn rejects_invalid_cells_and_ids() {
        let store = temp_store("invalid");
        let mut out_of_range = PaintPreset::new(
            "越界",
            vec![PaintCell {
                cell: 147,
                h: 0,
                s: 0,
            }],
        );
        assert_eq!(store.save(&mut out_of_range).unwrap_err().code(), "preset");

        let mut duplicate = PaintPreset::new(
            "重复",
            vec![
                PaintCell {
                    cell: 3,
                    h: 0,
                    s: 0,
                },
                PaintCell {
                    cell: 3,
                    h: 1,
                    s: 1,
                },
            ],
        );
        assert_eq!(store.save(&mut duplicate).unwrap_err().code(), "preset");

        let mut empty = PaintPreset::new("空", Vec::new());
        assert_eq!(store.save(&mut empty).unwrap_err().code(), "preset");

        assert!(store.load("../escape").is_err());
        assert!(store.load("a/b").is_err());
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn broken_file_is_quarantined_once_not_every_list() {
        let store = temp_store("broken");
        store.ensure_root().unwrap();
        let path = store.root().join("pp-broken.json");
        fs::write(&path, b"{not json").unwrap();

        let first = store.list().unwrap();
        assert!(first.presets.is_empty());
        assert_eq!(first.broken.len(), 1);
        let quarantined = first.broken[0].quarantined.clone().expect("应已隔离");
        assert!(!path.exists());
        assert!(quarantined.exists());

        // 第二次列表：隔离文件被跳过，不再被改名，也不再报 broken。
        let second = store.list().unwrap();
        assert!(second.presets.is_empty());
        assert!(second.broken.is_empty(), "二次列表不应再次计为损坏");
        let entries: Vec<_> = fs::read_dir(store.root())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(entries, vec![quarantined]);
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }
}
