//! 内置固件目录：界面「一键更新 / 一键还原官方固件」的数据源。
//!
//! 两份固件（[`UPDATE`]、[`STOCK`]）与清单由 `tools/sync-firmware.mjs` 从
//! `nut108-signalrgb` 同步到仓库根的 `firmware/`，编译期 `include_bytes!` 进
//! `nut108d.exe`。这样即使用户机器上没有固件仓库、也没有网络，一键流程照样可用。
//!
//! 覆盖机制只有一个：环境变量 [`DIR_ENV`] 指向另一个目录（含同格式
//! `manifest.json`）。外部目录**要么完全可用、要么整份报错**——固件缺失或
//! 哈希不符时绝不静默回退到内置固件。刷机工具最不能犯的错是「以为刷的是 A，
//! 其实刷的是 B」。
//!
//! 校验只能做到「长度 + SHA-256 对得上清单 + 向量表像不像这颗芯片的固件」：
//! WB32 的裸 bin 没有签名链，清单本身也在本仓库里，所以它防的是拷贝损坏、
//! 版本错配和「下到一张错误页却叫 update.bin」，不是恶意篡改。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// 内置固件的 id：SignalRGB 自定义固件。
pub const UPDATE: &str = "update";
/// 内置固件的 id：厂商原厂固件。
pub const STOCK: &str = "stock";

/// 清单 schema；对不上就拒绝使用（防止新清单被旧代码误读）。
pub const SCHEMA: &str = "nut108.firmware-catalog/1";

/// 指向外部固件目录的环境变量。
pub const DIR_ENV: &str = "NUT108_FIRMWARE_DIR";

const MANIFEST_JSON: &str = include_str!("../../../firmware/manifest.json");
const BUNDLED_UPDATE: &[u8] = include_bytes!("../../../firmware/update.bin");
const BUNDLED_STOCK: &[u8] = include_bytes!("../../../firmware/stock.bin");

/// 固件类别：决定界面上怎么解释后果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// 本项目编译的扩展固件（律动、装饰灯、上色层）。
    SignalRgb,
    /// 厂商原厂固件。
    Stock,
}

/// 固件来源：编译期内置，还是外部目录。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// 嵌在 `nut108d.exe` 里。
    Bundled,
    /// 来自 [`DIR_ENV`] 指向的目录。
    External,
}

/// 清单条目（`firmware/manifest.json` 的一项）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// 稳定 id（`update` / `stock`）。
    pub id: String,
    /// 界面标题。
    pub label: String,
    /// 类别。
    pub kind: Kind,
    /// 版本号；原厂固件没有公开版本，固定为 `stock`。
    pub version: String,
    /// 文件名（相对清单所在目录）。
    pub file: String,
    /// 字节数。
    pub size: u32,
    /// 小写十六进制 SHA-256。
    pub sha256: String,
    /// 一句话说明。
    #[serde(default)]
    pub summary: String,
    /// 在固件仓库里的源路径（溯源用，可选）。
    #[serde(default)]
    pub source_file: Option<String>,
}

/// 清单文件。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// 固定为 [`SCHEMA`]。
    pub schema: String,
    /// 条目。
    pub entries: Vec<ManifestEntry>,
}

/// 界面 / 守护进程看到的目录条目。
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// 稳定 id。
    pub id: String,
    /// 界面标题。
    pub label: String,
    /// 类别。
    pub kind: Kind,
    /// 版本号。
    pub version: String,
    /// 字节数。
    pub size: u32,
    /// SHA-256。
    pub sha256: String,
    /// 一句话说明。
    pub summary: String,
    /// 来源。
    pub source: Source,
    /// 外部目录里的绝对路径；内置固件为 `null`。
    pub path: Option<String>,
    /// 是否可以直接刷。
    pub available: bool,
    /// 不可用的原因（给人看的一句话）。
    pub problem: Option<String>,
}

/// 目录整体。
#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    /// 条目（按清单顺序）。
    pub entries: Vec<Entry>,
    /// 生效的外部固件目录。
    pub override_dir: Option<String>,
    /// 外部目录不可用时的原因；此时所有条目都不可用。
    pub problem: Option<String>,
}

/// 一份已通过校验的固件。
#[derive(Debug, Clone)]
pub struct Firmware {
    /// 目录条目（含来源与哈希）。
    pub entry: Entry,
    /// 镜像字节。
    pub bytes: Vec<u8>,
}

impl Firmware {
    /// 构造 [`crate::FirmwareImage`]，并复核清单里的哈希。
    ///
    /// # Errors
    ///
    /// 镜像为空、向量表不像 WB32 应用区固件，或哈希与清单不一致。
    pub fn image(&self) -> Result<crate::FirmwareImage> {
        // 纯本地判断，先于打开 USB：坏包不该走到「确认刷写」那一步。
        if let Some(problem) = crate::image::vector_table_problem(&self.bytes) {
            return Err(Error::Image(format!("{}：{problem}", self.entry.label)));
        }
        let image = crate::FirmwareImage::from_bytes(self.bytes.clone())?;
        image.verify_sha256(&self.entry.sha256)?;
        Ok(image)
    }
}

/// 当前生效的目录（读取环境变量）。
///
/// # Errors
///
/// 清单损坏、外部目录不可用或哈希不符。
pub fn catalog() -> Result<Catalog> {
    catalog_at(override_dir().as_deref())
}

/// 取一份固件（读取环境变量）。
///
/// # Errors
///
/// 未知 id、条目不可用、文件读取失败或哈希不符。
pub fn resolve(id: &str) -> Result<Firmware> {
    resolve_at(override_dir().as_deref(), id)
}

/// 外部固件目录（`NUT108_FIRMWARE_DIR`），空串按未设置处理。
#[must_use]
pub fn override_dir() -> Option<PathBuf> {
    let raw = std::env::var_os(DIR_ENV)?;
    let text = raw.to_string_lossy().trim().to_owned();
    if text.is_empty() {
        return None;
    }
    Some(PathBuf::from(text))
}

fn bundled(id: &str) -> Option<&'static [u8]> {
    match id {
        UPDATE => Some(BUNDLED_UPDATE),
        STOCK => Some(BUNDLED_STOCK),
        _ => None,
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn parse_manifest(text: &str, origin: &Path) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_str(text).map_err(|error| {
        Error::Image(format!("{} 不是合法的固件清单: {error}", origin.display()))
    })?;
    if manifest.schema != SCHEMA {
        return Err(Error::Image(format!(
            "{} 的清单 schema 是 {}，本版本只认 {SCHEMA}",
            origin.display(),
            manifest.schema
        )));
    }
    Ok(manifest)
}

fn base_manifest() -> Result<Manifest> {
    parse_manifest(MANIFEST_JSON, Path::new("<内置固件清单>"))
}

/// 合并外部清单：同 id 覆盖，新 id 追加。
fn merge(base: &mut Vec<ManifestEntry>, extra: Vec<ManifestEntry>) {
    for entry in extra {
        if let Some(slot) = base.iter_mut().find(|item| item.id == entry.id) {
            *slot = entry;
        } else {
            base.push(entry);
        }
    }
}

fn entry_from_bundled(raw: &ManifestEntry) -> Entry {
    let problem = match bundled(&raw.id) {
        None => Some(format!(
            "本版本没有内置 id 为 {} 的固件；请升级程序或改用外部固件目录",
            raw.id
        )),
        Some(bytes) if bytes.len() as u64 != u64::from(raw.size) => Some(format!(
            "内置固件大小与清单不符：{} 字节，清单写 {} 字节",
            bytes.len(),
            raw.size
        )),
        Some(bytes) if sha256_hex(bytes) != raw.sha256.to_ascii_lowercase() => Some(
            "内置固件哈希与清单不符（仓库资产被改动过）；请重跑 tools/sync-firmware.mjs".into(),
        ),
        // 哈希自洽不等于「这是一份固件」：同步脚本曾把 HTTP 错误页存成 update.bin，
        // 那种文件长度和哈希都能对上清单，只有向量表能识破。
        Some(bytes) => crate::image::vector_table_problem(bytes),
    };
    Entry {
        id: raw.id.clone(),
        label: raw.label.clone(),
        kind: raw.kind,
        version: raw.version.clone(),
        size: raw.size,
        sha256: raw.sha256.clone(),
        summary: raw.summary.clone(),
        source: Source::Bundled,
        path: None,
        available: problem.is_none(),
        problem,
    }
}

fn entry_from_external(raw: &ManifestEntry, dir: &Path) -> Entry {
    let path = dir.join(&raw.file);
    let mut problem = None;
    match std::fs::read(&path) {
        Err(error) => {
            problem = Some(format!("读取 {} 失败：{error}", path.display()));
        }
        Ok(bytes) => {
            if bytes.len() as u64 != u64::from(raw.size) {
                problem = Some(format!(
                    "{} 大小与清单不符：{} 字节，清单写 {} 字节",
                    path.display(),
                    bytes.len(),
                    raw.size
                ));
            } else {
                let actual = sha256_hex(&bytes);
                if actual != raw.sha256.to_ascii_lowercase() {
                    problem = Some(format!(
                        "{} 的 SHA-256 与清单不符：实际 {}…，清单 {}…",
                        path.display(),
                        &actual[..12],
                        &raw.sha256[..12.min(raw.sha256.len())]
                    ));
                } else {
                    // 哈希对得上只证明「文件没被换过」，还要看它像不像固件。
                    problem = crate::image::vector_table_problem(&bytes)
                        .map(|reason| format!("{}：{reason}", path.display()));
                }
            }
        }
    }
    Entry {
        id: raw.id.clone(),
        label: raw.label.clone(),
        kind: raw.kind,
        version: raw.version.clone(),
        size: raw.size,
        sha256: raw.sha256.clone(),
        summary: raw.summary.clone(),
        source: Source::External,
        path: Some(path.display().to_string()),
        available: problem.is_none(),
        problem,
    }
}

fn catalog_at(dir: Option<&Path>) -> Result<Catalog> {
    let mut raw = base_manifest()?.entries;
    let mut override_dir = None;
    let mut problem = None;

    if let Some(dir) = dir {
        override_dir = Some(dir.display().to_string());
        let manifest_path = dir.join("manifest.json");
        match std::fs::read_to_string(&manifest_path) {
            Err(error) => {
                problem = Some(format!(
                    "外部固件目录 {} 不可用（{}）：{error}。修好它，或清空 {DIR_ENV}",
                    dir.display(),
                    manifest_path.display()
                ));
            }
            Ok(text) => match parse_manifest(&text, &manifest_path) {
                Err(error) => problem = Some(error.to_string()),
                Ok(external) => merge(&mut raw, external.entries),
            },
        }
    }

    let entries = if problem.is_some() {
        Vec::new()
    } else if let Some(dir) = dir {
        raw.iter()
            .map(|item| entry_from_external(item, dir))
            .collect()
    } else {
        raw.iter().map(entry_from_bundled).collect()
    };

    Ok(Catalog {
        entries,
        override_dir,
        problem,
    })
}

fn resolve_at(dir: Option<&Path>, id: &str) -> Result<Firmware> {
    let catalog = catalog_at(dir)?;
    if let Some(problem) = &catalog.problem {
        return Err(Error::Image(problem.clone()));
    }
    let entry = catalog
        .entries
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| Error::Image(format!("没有 id 为 {id} 的固件")))?;
    if !entry.available {
        return Err(Error::Image(
            entry
                .problem
                .clone()
                .unwrap_or_else(|| format!("固件 {} 不可用", entry.id)),
        ));
    }
    let bytes = match entry.source {
        Source::Bundled => bundled(&entry.id)
            .ok_or_else(|| Error::Image(format!("本版本没有内置固件 {}", entry.id)))?
            .to_vec(),
        Source::External => {
            let path = entry
                .path
                .as_deref()
                .ok_or_else(|| Error::Image("外部固件缺少路径".into()))?;
            std::fs::read(path).map_err(|error| Error::Io(format!("读取 {path} 失败：{error}")))?
        }
    };
    let firmware = Firmware { entry, bytes };
    // 目录阶段已校验过；这里再走一遍 `image()` 的校验，防止两步之间文件被换掉。
    firmware.image()?;
    Ok(firmware)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fixture(dir: &Path) {
        let mut manifest = base_manifest().expect("内置清单可解析");
        for entry in &mut manifest.entries {
            let bytes = bundled(&entry.id).expect("内置 bin").to_vec();
            std::fs::write(dir.join(&entry.file), &bytes).expect("写 bin");
            entry.size = u32::try_from(bytes.len()).expect("长度");
            entry.sha256 = sha256_hex(&bytes);
        }
        write_manifest(&dir.join("manifest.json"), manifest);
    }

    fn write_manifest(path: &Path, manifest: Manifest) {
        std::fs::write(path, serde_json::to_string(&manifest).expect("序列化")).expect("写清单");
    }

    #[test]
    fn bundled_catalog_has_both_targets_and_matches_the_manifest() {
        let catalog = catalog_at(None).expect("内置目录可读");
        assert!(catalog.problem.is_none());
        assert_eq!(catalog.entries.len(), 2);
        for entry in &catalog.entries {
            assert!(entry.available, "{} 不可用：{:?}", entry.id, entry.problem);
            assert_eq!(entry.source, Source::Bundled);
            assert!(entry.size > 64 * 1024, "固件不该这么小");
        }
        let update = resolve_at(None, UPDATE).expect("取更新包");
        assert_eq!(update.entry.kind, Kind::SignalRgb);
        assert!(update.entry.version.contains("rc") || update.entry.version.contains('.'));
        let stock = resolve_at(None, STOCK).expect("取原厂包");
        assert_eq!(stock.entry.kind, Kind::Stock);
        assert_eq!(stock.bytes.len(), stock.entry.size as usize);
    }

    #[test]
    fn unknown_id_is_rejected() {
        let error = resolve_at(None, "nope").expect_err("未知 id 必须拒绝");
        assert!(error.to_string().contains("nope"), "{error}");
    }

    #[test]
    fn external_dir_replaces_bundled_entries() {
        let dir = tempfile::tempdir().expect("临时目录");
        write_fixture(dir.path());
        let catalog = catalog_at(Some(dir.path())).expect("外部目录");
        assert!(catalog.problem.is_none());
        for entry in &catalog.entries {
            assert_eq!(entry.source, Source::External);
            assert!(entry.available, "{}: {:?}", entry.id, entry.problem);
            assert!(entry.path.as_deref().is_some_and(|p| p.ends_with(".bin")));
        }
        let firmware = resolve_at(Some(dir.path()), UPDATE).expect("外部更新包");
        assert_eq!(firmware.bytes, BUNDLED_UPDATE);
    }

    #[test]
    fn external_hash_mismatch_is_loud_not_silent() {
        let dir = tempfile::tempdir().expect("临时目录");
        write_fixture(dir.path());
        // 清单写对、bin 被换掉：必须报错，不能回退到内置固件。
        let mut bytes = std::fs::read(dir.path().join("update.bin")).expect("读 bin");
        bytes[0] ^= 0xFF;
        std::fs::write(dir.path().join("update.bin"), bytes).expect("写回");

        let catalog = catalog_at(Some(dir.path())).expect("目录仍可读");
        let update = catalog
            .entries
            .iter()
            .find(|entry| entry.id == UPDATE)
            .expect("有更新条目");
        assert!(!update.available);
        assert!(
            update.problem.as_deref().unwrap_or("").contains("SHA-256"),
            "{:?}",
            update.problem
        );
        assert!(resolve_at(Some(dir.path()), UPDATE).is_err());
        // 未受影响的条目仍可用。
        assert!(resolve_at(Some(dir.path()), STOCK).is_ok());
    }

    #[test]
    fn external_non_firmware_bin_is_rejected_even_when_hash_matches() {
        let dir = tempfile::tempdir().expect("临时目录");
        write_fixture(dir.path());
        // 清单与文件同步改成一份 HTML：长度、哈希、清单三者自洽，
        // 只有向量表能识破「这不是固件」。
        let html = b"<!DOCTYPE html><html><body>404</body></html>".to_vec();
        std::fs::write(dir.path().join("update.bin"), &html).expect("写坏包");
        let mut manifest = base_manifest().expect("内置清单");
        for entry in &mut manifest.entries {
            if entry.id == UPDATE {
                entry.size = u32::try_from(html.len()).expect("长度");
                entry.sha256 = sha256_hex(&html);
            }
        }
        write_manifest(&dir.path().join("manifest.json"), manifest);

        let catalog = catalog_at(Some(dir.path())).expect("目录仍可读");
        let update = catalog
            .entries
            .iter()
            .find(|entry| entry.id == UPDATE)
            .expect("有更新条目");
        assert!(!update.available, "哈希自洽的非固件必须标记不可用");
        assert!(
            update.problem.as_deref().unwrap_or("").contains("SRAM"),
            "{:?}",
            update.problem
        );
        assert!(resolve_at(Some(dir.path()), UPDATE).is_err());
        // 未受影响的条目仍可用。
        assert!(resolve_at(Some(dir.path()), STOCK).is_ok());
    }

    #[test]
    fn missing_external_dir_disables_everything() {
        let dir = tempfile::tempdir().expect("临时目录");
        let missing = dir.path().join("not-there");
        let catalog = catalog_at(Some(&missing)).expect("目录对象仍要返回");
        assert!(catalog.problem.is_some(), "缺目录必须报问题");
        assert!(catalog.entries.is_empty());
        assert!(resolve_at(Some(&missing), STOCK).is_err());
    }

    #[test]
    fn old_schema_is_rejected() {
        let dir = tempfile::tempdir().expect("临时目录");
        let mut manifest = base_manifest().expect("内置清单");
        manifest.schema = "nut108.firmware-catalog/0".into();
        // 只要清单存在且 schema 不对，就必须整份拒绝。
        write_manifest(&dir.path().join("manifest.json"), manifest);
        let catalog = catalog_at(Some(dir.path())).expect("目录对象");
        assert!(catalog.problem.as_deref().unwrap_or("").contains("schema"));
        assert!(catalog.entries.is_empty());
    }
}
