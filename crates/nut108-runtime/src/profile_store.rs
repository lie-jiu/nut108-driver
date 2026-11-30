//! 主机侧配置方案（Profile）存储。
//!
//! 一个 Profile 是「键位 + 宏 + 灯效 + RGB 记录 0 + 休眠」的快照，**不是固件槽位**。
//! 官方 Web Driver 的方案只含键位（扁平 `{key}` 数组），导入时走降级路径
//! （[`ProfileSource::OfficialImport`]），只还原键位，不覆盖宏/灯效/休眠。
//!
//! 存储纪律：
//! - 每个方案一个 `<id>.json`，写盘走「临时文件 → flush → 原子替换」；
//! - 写盘时持 [`LeaseKind::Profile`] 独立文件锁，与设备租约**分开**，互不兼用；
//! - 损坏 JSON 不覆盖、不删除，重命名为 `.broken.<时间戳>.json` 保留诊断；
//! - `id` 只允许 `[a-z0-9-]`，从外部来的 id 一律校验，防止路径穿越。

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::protocol::{MATRIX_CELLS, MATRIX_COLS, MATRIX_ROWS, PRODUCT_ID, VENDOR_ID};
use nut108_core::types::{
    DeviceCapabilities, DeviceInfo, FirmwareKind, HsColor, LightingState, MacroBuffer,
};

use crate::lease::{FileLease, LeaseKind};

/// Profile 文件格式标识。
pub const PROFILE_FORMAT: &str = "nut108.profile";
/// 当前 schema 版本。
pub const PROFILE_VERSION: u32 = 1;
/// 自定义方案数量上限（官方为 3 默认 + 10 自定义；原生版不伪造空的默认槽位）。
pub const MAX_PROFILES: usize = 10;
/// 单个方案文件大小上限，防止导入超大文件拖死 UI。
pub const MAX_PROFILE_BYTES: u64 = 2 * 1024 * 1024;
/// 方案名最大字符数。
pub const MAX_NAME_CHARS: usize = 64;

/// 方案适用的设备作用域。导入时不跨型号静默套用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceScope {
    /// VID。
    pub vendor_id: u16,
    /// PID。
    pub product_id: u16,
    /// 矩阵行数。
    pub rows: u8,
    /// 矩阵列数。
    pub cols: u8,
    /// 层数。
    pub layers: u8,
    /// 保存时的固件分支。
    pub firmware_kind: FirmwareKind,
}

impl DeviceScope {
    /// NUT108 的固定几何；不连接设备时用于导入校验。
    #[must_use]
    pub fn nut108() -> Self {
        Self {
            vendor_id: VENDOR_ID,
            product_id: PRODUCT_ID,
            rows: MATRIX_ROWS,
            cols: MATRIX_COLS,
            layers: 5,
            firmware_kind: FirmwareKind::Unknown,
        }
    }

    /// 从一次握手构造。
    #[must_use]
    pub fn from_device(info: &DeviceInfo, capabilities: &DeviceCapabilities) -> Self {
        Self {
            vendor_id: info.vendor_id,
            product_id: info.product_id,
            rows: MATRIX_ROWS,
            cols: MATRIX_COLS,
            layers: capabilities.layers,
            firmware_kind: capabilities.firmware_kind,
        }
    }

    /// 是否与另一台设备几何兼容：VID/PID/矩阵/列数必须一致，层数不得更少。
    ///
    /// 固件分支不参与硬校验：同一台键盘刷 SignalRGB 固件后仍应能应用同一份方案。
    #[must_use]
    pub fn is_compatible_with(&self, other: &Self) -> bool {
        self.vendor_id == other.vendor_id
            && self.product_id == other.product_id
            && self.rows == other.rows
            && self.cols == other.cols
            && self.layers <= other.layers
    }
}

/// 方案来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileSource {
    /// 从设备保存（完整快照）。
    Capture,
    /// 自有格式导入。
    Import,
    /// 官方 `keycode-profile.json` 降级导入：只有键位，且只有若干层。
    OfficialImport,
    /// 复制自另一个方案。
    Duplicate,
}

impl ProfileSource {
    /// 是否只含部分字段（UI 需要标注）。
    #[must_use]
    pub const fn is_partial(self) -> bool {
        matches!(self, Self::OfficialImport)
    }
}

/// 一个配置方案。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// 固定为 [`PROFILE_FORMAT`]。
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
    /// 来源。
    pub source: ProfileSource,
    /// 设备作用域。
    pub device: DeviceScope,
    /// 每层 147 个键码；`None` 表示这份方案不含键位。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keymap: Option<Vec<Vec<Keycode>>>,
    /// 原始宏缓冲；`None` 表示不含宏。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macros: Option<MacroBuffer>,
    /// 灯效状态。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting: Option<LightingState>,
    /// RGB 记录 0 的 147 格颜色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rgb: Option<Vec<HsColor>>,
    /// 休眠时间（分钟）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_minutes: Option<u8>,
}

impl Profile {
    /// 新建一个空方案骨架。
    #[must_use]
    pub fn new(name: impl Into<String>, source: ProfileSource, device: DeviceScope) -> Self {
        let now = now_iso8601();
        Self {
            format: PROFILE_FORMAT.to_string(),
            version: PROFILE_VERSION,
            id: String::new(),
            name: name.into(),
            created_at: now.clone(),
            updated_at: now,
            source,
            device,
            keymap: None,
            macros: None,
            lighting: None,
            rgb: None,
            sleep_minutes: None,
        }
    }

    /// 是否含任何可应用的内容。
    #[must_use]
    pub const fn has_payload(&self) -> bool {
        self.keymap.is_some()
            || self.macros.is_some()
            || self.lighting.is_some()
            || self.rgb.is_some()
            || self.sleep_minutes.is_some()
    }

    /// 自校验（不依赖设备）：格式、版本、名字、矩阵、层数、上限。
    pub fn validate(&self) -> Result<()> {
        if self.format != PROFILE_FORMAT {
            return Err(Error::Profile(format!(
                "未知格式 {:?}（期望 {PROFILE_FORMAT}）",
                self.format
            )));
        }
        if self.version != PROFILE_VERSION {
            return Err(Error::Profile(format!(
                "不支持的版本 {}（本版只认 {PROFILE_VERSION}）",
                self.version
            )));
        }
        validate_name(&self.name)?;
        if self.id.is_empty() {
            return Err(Error::Profile("方案 id 为空".into()));
        }
        validate_id(&self.id)?;
        if self.device.rows == 0 || self.device.cols == 0 || self.device.layers == 0 {
            return Err(Error::Profile("设备作用域的几何为 0".into()));
        }
        if let Some(layers) = &self.keymap {
            if layers.is_empty() {
                return Err(Error::Profile("键位层数为 0".into()));
            }
            if layers.len() > self.device.layers as usize {
                return Err(Error::Profile(format!(
                    "键位有 {} 层，超过设备作用域的 {} 层",
                    layers.len(),
                    self.device.layers
                )));
            }
            let expected = self.device.rows as usize * self.device.cols as usize;
            for (index, layer) in layers.iter().enumerate() {
                if layer.len() != expected {
                    return Err(Error::Profile(format!(
                        "第 {index} 层有 {} 个键位，期望 {expected}",
                        layer.len()
                    )));
                }
            }
        }
        if let Some(macros) = &self.macros
            && macros.bytes.len() > macros.capacity as usize
        {
            return Err(Error::Profile(format!(
                "宏字节 {} 超过容量 {}",
                macros.bytes.len(),
                macros.capacity
            )));
        }
        if let Some(rgb) = &self.rgb
            && rgb.len() != MATRIX_CELLS as usize
        {
            return Err(Error::Profile(format!(
                "RGB 记录有 {} 格，期望 {MATRIX_CELLS}",
                rgb.len()
            )));
        }
        if !self.has_payload() {
            return Err(Error::Profile("方案不含任何可应用的内容".into()));
        }
        Ok(())
    }

    /// 与目标设备比对作用域；不兼容时返回可读原因。
    pub fn ensure_compatible(&self, target: &DeviceScope) -> Result<()> {
        if !self.device.is_compatible_with(target) {
            return Err(Error::Profile(format!(
                "方案作用域 {:04X}:{:04X} {}×{} ({} 层) 与设备 {:04X}:{:04X} {}×{} ({} 层) 不兼容",
                self.device.vendor_id,
                self.device.product_id,
                self.device.rows,
                self.device.cols,
                self.device.layers,
                target.vendor_id,
                target.product_id,
                target.rows,
                target.cols,
                target.layers
            )));
        }
        Ok(())
    }
}

/// 列表里的一项摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSummary {
    /// id。
    pub id: String,
    /// 名字。
    pub name: String,
    /// 修改时间。
    pub updated_at: String,
    /// 来源。
    pub source: ProfileSource,
    /// 是否只含部分字段。
    pub partial: bool,
    /// 设备作用域。
    pub device: DeviceScope,
}

/// 一次列表结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// 可用方案，按 `updated_at` 降序。
    pub profiles: Vec<ProfileSummary>,
    /// 被隔离的损坏文件（原路径 → 原因）。
    pub broken: Vec<BrokenProfile>,
}

/// 一个损坏的方案文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenProfile {
    /// 原路径。
    pub path: PathBuf,
    /// 隔离后的路径；改名失败时为 `None`。
    pub quarantined: Option<PathBuf>,
    /// 解析失败原因。
    pub reason: String,
}

/// 导入结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportOutcome {
    /// 已入库的方案。
    pub profile: Profile,
    /// 是否走了官方降级路径（只还原键位）。
    pub degraded: bool,
    /// 给人看的补充说明。
    pub warnings: Vec<String>,
}

/// 文件式 ProfileStore。
#[derive(Debug, Clone)]
pub struct ProfileStore {
    root: PathBuf,
    lock_dir: PathBuf,
}

impl ProfileStore {
    /// 指定目录构造；`root` 存方案，`lock_dir` 放互斥锁文件。
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, lock_dir: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            lock_dir: lock_dir.into(),
        }
    }

    /// 默认位置：`%LOCALAPPDATA%\nut108\profiles`。
    #[must_use]
    pub fn open_default() -> Self {
        let base = crate::connect::data_dir();
        Self::new(base.join("profiles"), base)
    }

    /// 便携模式：方案放程序目录下的 `profiles`，锁也放程序目录。
    ///
    /// 写盘前会验证目录可写（安装在 `Program Files` 等只读位置时明确报错，
    /// 不静默回退到用户目录）。
    pub fn open_portable(program_dir: &Path) -> Result<Self> {
        let root = program_dir.join("profiles");
        ensure_writable(program_dir)?;
        ensure_writable(&root)?;
        Ok(Self::new(root, program_dir.to_path_buf()))
    }

    /// 方案目录。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 列出全部方案。损坏文件会被隔离成 `.broken.<时间>.json` 并跳过。
    pub fn list(&self) -> Result<Listing> {
        let mut listing = Listing::default();
        if !self.root.exists() {
            return Ok(listing);
        }
        let entries = fs::read_dir(&self.root)
            .map_err(|error| Error::Io(format!("读取方案目录失败: {error}")))?;
        for entry in entries {
            let entry = entry.map_err(|error| Error::Io(format!("遍历方案目录失败: {error}")))?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            match self.load_path(&path) {
                Ok(profile) => listing.profiles.push(ProfileSummary {
                    id: profile.id,
                    name: profile.name,
                    updated_at: profile.updated_at,
                    source: profile.source,
                    partial: profile.source.is_partial(),
                    device: profile.device,
                }),
                Err(reason) => {
                    let quarantined = quarantine(&path).ok();
                    listing.broken.push(BrokenProfile {
                        path,
                        quarantined,
                        reason: reason.to_string(),
                    });
                }
            }
        }
        // 新→旧；同一时刻按 id 兜底，保证输出稳定
        listing.profiles.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(listing)
    }

    /// 已保存方案数量。
    pub fn count(&self) -> Result<usize> {
        Ok(self.list()?.profiles.len())
    }

    /// 按 id 读取。
    pub fn load(&self, id: &str) -> Result<Profile> {
        validate_id(id)?;
        self.load_path(&self.path_for(id))
    }

    /// 新建或更新一个方案。
    ///
    /// - `id` 为空时生成新 id；
    /// - 新建时检查数量上限；
    /// - 写入前持 `Profile` 独立锁，原子替换文件。
    pub fn save(&self, profile: &mut Profile) -> Result<()> {
        if profile.id.is_empty() {
            profile.id = self.generate_id();
        }
        profile.format = PROFILE_FORMAT.to_string();
        profile.version = PROFILE_VERSION;
        profile.validate()?;
        self.ensure_root()?;

        let path = self.path_for(&profile.id);
        if !path.exists() && self.count()? >= MAX_PROFILES {
            return Err(Error::Profile(format!(
                "方案数量已达上限（{MAX_PROFILES} 个自定义方案）"
            )));
        }

        let _lease = FileLease::acquire(&self.lock_dir, LeaseKind::Profile, "profiles")?;
        let text = serde_json::to_string_pretty(profile)?;
        write_atomic(&path, text.as_bytes())
    }

    /// 删除方案。不存在视为错误，避免 UI 静默成功。
    pub fn delete(&self, id: &str) -> Result<()> {
        validate_id(id)?;
        let path = self.path_for(id);
        if !path.exists() {
            return Err(Error::Profile(format!("方案 {id} 不存在")));
        }
        let _lease = FileLease::acquire(&self.lock_dir, LeaseKind::Profile, "profiles")?;
        fs::remove_file(&path).map_err(|error| Error::Io(format!("删除方案失败: {error}")))
    }

    /// 重命名。
    pub fn rename(&self, id: &str, name: &str) -> Result<Profile> {
        validate_name(name)?;
        let mut profile = self.load(id)?;
        profile.name = name.to_string();
        profile.updated_at = now_iso8601();
        self.save(&mut profile)?;
        Ok(profile)
    }

    /// 复制为新方案。
    pub fn duplicate(&self, id: &str, name: &str) -> Result<Profile> {
        validate_name(name)?;
        let source = self.load(id)?;
        let mut copy = source;
        copy.id = self.generate_id();
        copy.name = name.to_string();
        copy.source = ProfileSource::Duplicate;
        copy.created_at = now_iso8601();
        copy.updated_at = copy.created_at.clone();
        self.save(&mut copy)?;
        Ok(copy)
    }

    /// 导出：原样复制 JSON（不重新序列化，保住用户手改的排版）。
    pub fn export_to(&self, id: &str, target: &Path) -> Result<()> {
        validate_id(id)?;
        let bytes = fs::read(self.path_for(id))
            .map_err(|error| Error::Io(format!("读取方案失败: {error}")))?;
        if let Some(parent) = target.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|error| Error::Io(format!("创建导出目录失败: {error}")))?;
        }
        if bytes.len() as u64 > MAX_PROFILE_BYTES {
            return Err(Error::Profile("方案文件超过导出上限".into()));
        }
        fs::write(target, bytes).map_err(|error| Error::Io(format!("写入导出文件失败: {error}")))
    }

    /// 导入文件：自动识别自有格式与官方扁平键位数组。
    pub fn import_file(&self, path: &Path) -> Result<ImportOutcome> {
        let metadata =
            fs::metadata(path).map_err(|error| Error::Io(format!("读取导入文件失败: {error}")))?;
        if metadata.len() > MAX_PROFILE_BYTES {
            return Err(Error::Profile(format!(
                "文件 {} 字节，超过上限 {MAX_PROFILE_BYTES}",
                metadata.len()
            )));
        }
        let text = fs::read_to_string(path)
            .map_err(|error| Error::Io(format!("读取导入文件失败: {error}")))?;
        self.import_text(&text)
    }

    /// 从文本导入（测试与 Tauri 命令共用）。
    pub fn import_text(&self, text: &str) -> Result<ImportOutcome> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        if value.get("format").and_then(|v| v.as_str()) == Some(PROFILE_FORMAT) {
            let mut profile: Profile = serde_json::from_value(value)?;
            profile.source = ProfileSource::Import;
            // 导入不覆盖同 id：生成新 id，保留原文件
            profile.id = self.generate_id();
            profile.updated_at = now_iso8601();
            profile.validate()?;
            self.save(&mut profile)?;
            return Ok(ImportOutcome {
                profile,
                degraded: false,
                warnings: Vec::new(),
            });
        }
        if value.is_array() {
            let mut profile = official_profile(&value, &DeviceScope::nut108())?;
            profile.id = self.generate_id();
            self.save(&mut profile)?;
            return Ok(ImportOutcome {
                profile,
                degraded: true,
                warnings: vec![
                    "官方方案只含键位，已按「仅键位」降级导入：不覆盖宏、灯效与休眠".to_string(),
                ],
            });
        }
        Err(Error::Profile(
            "无法识别：既不是 nut108.profile，也不是官方扁平键位数组".into(),
        ))
    }

    fn ensure_root(&self) -> Result<()> {
        fs::create_dir_all(&self.root)
            .map_err(|error| Error::Io(format!("创建方案目录失败: {error}")))
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }

    fn load_path(&self, path: &Path) -> Result<Profile> {
        let text = fs::read_to_string(path)
            .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
        let profile: Profile = serde_json::from_str(&text)?;
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        if profile.id != stem {
            return Err(Error::Profile(format!(
                "文件 id {:?} 与文件名 {:?} 不一致",
                profile.id, stem
            )));
        }
        profile.validate()?;
        Ok(profile)
    }

    fn generate_id(&self) -> String {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let base = format!("p-{millis}");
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

/// 官方 `keycode-profile.json`：扁平 `{key}` 数组 → 仅键位方案。
fn official_profile(value: &serde_json::Value, scope: &DeviceScope) -> Result<Profile> {
    let items = value
        .as_array()
        .ok_or_else(|| Error::Profile("官方方案应为数组".into()))?;
    if items.is_empty() {
        return Err(Error::Profile("官方方案为空".into()));
    }
    let mut keys = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let raw = item
            .get("key")
            .ok_or_else(|| Error::Profile(format!("第 {index} 项缺少 key 字段")))?;
        let keycode =
            match raw {
                serde_json::Value::String(name) => Keycode::parse(name)
                    .map_err(|error| Error::Profile(format!("第 {index} 项键码非法: {error}")))?,
                serde_json::Value::Number(number) => {
                    let raw = number
                        .as_u64()
                        .ok_or_else(|| Error::Profile(format!("第 {index} 项键码非法")))?;
                    Keycode::new(u16::try_from(raw).map_err(|_| {
                        Error::Profile(format!("第 {index} 项键码 {raw} 超出 16 位"))
                    })?)
                }
                _ => return Err(Error::Profile(format!("第 {index} 项 key 类型非法"))),
            };
        keys.push(keycode);
    }

    let cells = scope.rows as usize * scope.cols as usize;
    if !keys.len().is_multiple_of(cells) {
        return Err(Error::Profile(format!(
            "官方方案 {} 个键位不是 {}×{}={cells} 的整数倍",
            keys.len(),
            scope.rows,
            scope.cols
        )));
    }
    let layer_count = keys.len() / cells;
    if layer_count > scope.layers as usize {
        return Err(Error::Profile(format!(
            "官方方案 {layer_count} 层，超过设备 {} 层",
            scope.layers
        )));
    }

    let mut profile = Profile::new("官方导入", ProfileSource::OfficialImport, scope.clone());
    profile.keymap = Some(
        keys.chunks(cells)
            .map(<[Keycode]>::to_vec)
            .collect::<Vec<_>>(),
    );
    Ok(profile)
}

fn validate_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(Error::Profile("方案名不能为空".into()));
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Profile(format!(
            "方案名超过 {MAX_NAME_CHARS} 个字符"
        )));
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 80 {
        return Err(Error::Profile(format!("方案 id 非法: {id:?}")));
    }
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(Error::Profile(format!("方案 id 含非法字符: {id:?}")));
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
        .unwrap_or("profile.json");
    let target = path.with_file_name(format!("{name}.broken.{stamp}.json"));
    fs::rename(path, &target).map_err(|error| Error::Io(format!("隔离损坏方案失败: {error}")))?;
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
        .unwrap_or("profile.json");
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
        return Err(Error::Io(format!("写入方案失败: {error}")));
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

    fn temp_store(tag: &str) -> ProfileStore {
        let base =
            std::env::temp_dir().join(format!("nut108-profile-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        ProfileStore::new(base.join("profiles"), base)
    }

    fn sample(name: &str) -> Profile {
        let mut profile = Profile::new(name, ProfileSource::Capture, DeviceScope::nut108());
        profile.keymap = Some(vec![
            vec![Keycode::parse("KC_A").unwrap(); MATRIX_CELLS as usize],
            vec![Keycode::TRANSPARENT; MATRIX_CELLS as usize],
        ]);
        profile.sleep_minutes = Some(7);
        profile.lighting = Some(LightingState {
            effect: 45,
            brightness: 127,
            speed: 175,
            color: HsColor::new(4, 0),
        });
        profile.rgb = Some(vec![HsColor::new(128, 200); MATRIX_CELLS as usize]);
        profile
    }

    #[test]
    fn save_list_and_load_round_trip() {
        let store = temp_store("round-trip");
        let mut profile = sample("日常");
        store.save(&mut profile).unwrap();

        let listing = store.list().unwrap();
        assert_eq!(listing.profiles.len(), 1);
        assert_eq!(listing.profiles[0].name, "日常");
        assert!(listing.broken.is_empty());

        let loaded = store.load(&profile.id).unwrap();
        assert_eq!(loaded, profile);
        assert!(loaded.validate().is_ok());
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn listing_is_newest_first() {
        let store = temp_store("order");
        let mut older = sample("旧");
        older.updated_at = "2026-01-01T00:00:00Z".into();
        store.save(&mut older).unwrap();
        let mut newer = sample("新");
        newer.updated_at = "2026-06-01T00:00:00Z".into();
        store.save(&mut newer).unwrap();

        let names: Vec<String> = store
            .list()
            .unwrap()
            .profiles
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(names, vec!["新", "旧"]);
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn ten_profiles_is_the_limit() {
        let store = temp_store("limit");
        for index in 0..MAX_PROFILES {
            let mut profile = sample(&format!("方案 {index}"));
            store.save(&mut profile).unwrap();
        }
        let mut overflow = sample("超限");
        let error = store.save(&mut overflow).unwrap_err();
        assert_eq!(error.code(), "profile");
        assert!(error.to_string().contains("上限"));
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn rename_duplicate_and_delete() {
        let store = temp_store("crud");
        let mut profile = sample("原方案");
        store.save(&mut profile).unwrap();

        let renamed = store.rename(&profile.id, "改名后").unwrap();
        assert_eq!(renamed.name, "改名后");
        assert_eq!(store.load(&profile.id).unwrap().name, "改名后");

        let copy = store.duplicate(&profile.id, "副本").unwrap();
        assert_ne!(copy.id, profile.id);
        assert_eq!(copy.source, ProfileSource::Duplicate);
        assert_eq!(store.count().unwrap(), 2);

        store.delete(&profile.id).unwrap();
        assert_eq!(store.count().unwrap(), 1);
        assert!(store.delete(&profile.id).is_err());
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn broken_json_is_quarantined_not_deleted() {
        let store = temp_store("broken");
        store.ensure_root().unwrap();
        let path = store.root().join("p-broken.json");
        fs::write(&path, b"{not json").unwrap();

        let listing = store.list().unwrap();
        assert!(listing.profiles.is_empty());
        assert_eq!(listing.broken.len(), 1);
        assert!(listing.broken[0].quarantined.is_some());
        assert!(!path.exists(), "原文件应被改名");

        let kept: Vec<PathBuf> = fs::read_dir(store.root())
            .unwrap()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.to_string_lossy().contains(".broken."))
            .collect();
        assert_eq!(kept.len(), 1, "损坏内容必须保留");
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn official_flat_array_becomes_partial_profile() {
        let store = temp_store("official");
        let keys: Vec<String> = (0..MATRIX_CELLS)
            .map(|index| {
                let name = if index == 0 { "KC_A" } else { "KC_B" };
                format!("{{\"key\":\"{name}\"}}")
            })
            .collect();
        let text = format!("[{}]", keys.join(","));
        let outcome = store.import_text(&text).unwrap();
        assert!(outcome.degraded);
        assert_eq!(outcome.profile.source, ProfileSource::OfficialImport);
        assert_eq!(outcome.profile.keymap.as_ref().unwrap().len(), 1);
        assert!(outcome.profile.macros.is_none());
        assert!(!outcome.warnings.is_empty());
        assert_eq!(store.count().unwrap(), 1);
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn official_array_with_wrong_length_is_rejected() {
        let store = temp_store("official-bad");
        let error = store
            .import_text("[{\"key\":\"KC_A\"},{\"key\":\"KC_B\"}]")
            .unwrap_err();
        assert!(error.to_string().contains("整数倍"));
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn official_sample_fixture_imports_as_keymap_only() {
        // fixtures/profiles 里的结构样例：147 项扁平 {key} 数组（单层）
        let store = temp_store("official-fixture");
        let outcome = store
            .import_text(include_str!(
                "../../../fixtures/profiles/official-keycode-profile.sample.json"
            ))
            .expect("样例应可导入");
        assert!(outcome.degraded);
        assert_eq!(outcome.profile.source, ProfileSource::OfficialImport);
        assert_eq!(outcome.profile.name, "官方导入");
        let layers = outcome.profile.keymap.as_ref().expect("仅键位方案");
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].len(), MATRIX_CELLS as usize);
        assert_eq!(layers[0][0], Keycode::parse("KC_A").unwrap());
        assert_eq!(layers[0][146], Keycode::NO);
        // 降级导入不得夹带宏 / 灯效 / 休眠
        assert!(outcome.profile.macros.is_none());
        assert!(outcome.profile.lighting.is_none());
        assert!(outcome.profile.sleep_minutes.is_none());
        assert!(outcome.profile.device.layers == DeviceScope::nut108().layers);
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn native_import_keeps_content_but_changes_id() {
        let store = temp_store("native-import");
        let mut profile = sample("导出源");
        store.save(&mut profile).unwrap();
        let json = serde_json::to_string(&profile).unwrap();

        let outcome = store.import_text(&json).unwrap();
        assert!(!outcome.degraded);
        assert_ne!(outcome.profile.id, profile.id);
        assert_eq!(store.count().unwrap(), 2);
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn id_with_path_separator_is_rejected() {
        let store = temp_store("traversal");
        let error = store.load("../../evil").unwrap_err();
        assert_eq!(error.code(), "profile");
        let error = store.load("a/b").unwrap_err();
        assert_eq!(error.code(), "profile");
    }

    #[test]
    fn keymap_shape_is_validated() {
        let mut profile = sample("坏层");
        profile.keymap = Some(vec![vec![Keycode::NO; 3]]);
        let error = store_validate(&mut profile).unwrap_err();
        assert!(error.to_string().contains("147") || error.to_string().contains("期望"));

        let mut too_many = sample("层太多");
        too_many.keymap = Some(vec![vec![Keycode::NO; MATRIX_CELLS as usize]; 6]);
        assert!(store_validate(&mut too_many).is_err());

        let mut rgb = sample("RGB 坏");
        rgb.rgb = Some(vec![HsColor::BLACK; 2]);
        assert!(store_validate(&mut rgb).is_err());
    }

    fn store_validate(profile: &mut Profile) -> Result<()> {
        // validate 不依赖存储，但 id 需要先分配
        profile.id = "p-test".into();
        profile.validate()
    }

    #[test]
    fn expired_scope_is_reported() {
        let profile = sample("范围");
        let target = DeviceScope {
            product_id: 0x1234,
            ..DeviceScope::nut108()
        };
        let error = profile.ensure_compatible(&target).unwrap_err();
        assert!(error.to_string().contains("不兼容"));

        let fewer_layers = DeviceScope {
            layers: 3,
            ..DeviceScope::nut108()
        };
        assert!(profile.ensure_compatible(&fewer_layers).is_err());
        assert!(profile.ensure_compatible(&DeviceScope::nut108()).is_ok());
    }

    #[test]
    fn atomic_write_leaves_no_temp_files() {
        let store = temp_store("atomic");
        let mut profile = sample("原子");
        store.save(&mut profile).unwrap();
        let leftovers: Vec<String> = fs::read_dir(store.root())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = fs::remove_dir_all(store.root.parent().unwrap());
    }

    #[test]
    fn iso8601_formats_known_dates() {
        assert_eq!(format_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_iso8601(1_000_000_000), "2001-09-09T01:46:40Z");
        assert_eq!(format_iso8601(1_767_225_600), "2026-01-01T00:00:00Z");
        assert!(now_iso8601().ends_with('Z'));
    }

    #[test]
    fn portable_mode_needs_a_writable_directory() {
        let base = std::env::temp_dir().join(format!("nut108-portable-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let store = ProfileStore::open_portable(&base).unwrap();
        assert!(store.root().ends_with("profiles"));
        assert!(store.root().is_dir());
        let _ = fs::remove_dir_all(&base);
    }
}
