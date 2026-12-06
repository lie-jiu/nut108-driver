//! `nut108 dfu`：WB32 DFU 刷机、备份与回滚（M8）。
//!
//! 三条铁律：
//! 1. 刷写必须先 `--yes`：它会覆盖应用区，没有 undo。
//! 2. 备份默认整片读，带 SHA-256 元数据；恢复前强制校验。
//! 3. 读保护不自动解锁（写选项字节等于整片擦除），只提示走官方 `-t`。

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::Subcommand;
use serde::{Deserialize, Serialize};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::types::Keymap;
use nut108_dfu::backup;
use nut108_dfu::device::Wb32Dfu;
use nut108_dfu::transport::{app_present, list_dfu_devices};
use nut108_dfu::{FirmwareImage, FlashOptions};

use nut108_runtime::connect::{connect, data_dir};

/// `QK_BOOTLOADER`：按下后固件调用 `bootloader_jump()`。
const QK_BOOTLOADER: u16 = 0x7C00;
/// 默认 Esc 键值。
const KC_ESC: u16 = 0x0029;

/// `dfu` 子命令。
#[derive(Debug, Subcommand)]
pub enum DfuAction {
    /// 查看应用模式 / DFU 模式设备状态
    Status {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 读 bootloader 的芯片信息（需要已在 DFU 模式）
    Info,
    /// 备份应用区 flash（写入 .bin 与同名 .json）
    Backup {
        /// 输出 bin 路径；省略则写到当前目录 `nut108_backup_<时间戳>.bin`
        #[arg(long)]
        out: Option<PathBuf>,
        /// 只备份前 N 字节（默认整片 flash）
        #[arg(long)]
        size: Option<u32>,
    },
    /// 把固件刷进应用区（破坏性操作，必须 --yes）
    Flash {
        /// 固件 .bin
        file: PathBuf,
        /// 预期 SHA-256；不匹配则拒绝刷写
        #[arg(long)]
        sha256: Option<String>,
        /// 跳过逐页读回校验
        #[arg(long)]
        no_verify: bool,
        /// 刷完不复位（设备会停在 DFU）
        #[arg(long)]
        no_reset: bool,
        /// 确认覆盖应用区
        #[arg(long)]
        yes: bool,
    },
    /// 从备份文件恢复（读取同名 .json 校验 SHA-256）
    Restore {
        /// 备份 .bin
        file: PathBuf,
        /// 确认覆盖应用区
        #[arg(long)]
        yes: bool,
    },
    /// 列出内置固件（一键更新 / 一键还原用的那两份）
    Catalog,
    /// 一键刷写内置固件（破坏性操作，必须 --yes）
    Install {
        /// 目标：`update`（自定义固件）或 `stock`（原厂固件）
        target: String,
        /// 确认覆盖应用区
        #[arg(long)]
        yes: bool,
    },
    /// 只让 bootloader 复位回应用模式（不写 flash）
    Reset,
    /// 把 Esc 临时改成 QK_BOOT：按一下 Esc 即进入 DFU
    Keyboot,
    /// 把 Esc 改回进入 DFU 前的键值
    RestoreEsc,
}

/// 执行 `dfu` 子命令。
///
/// # Errors
///
/// 设备不在、驱动未就绪、刷写/校验失败都会原样上抛。
pub fn run(action: DfuAction) -> Result<()> {
    match action {
        DfuAction::Status { json } => status(json),
        DfuAction::Info => info(),
        DfuAction::Backup { out, size } => backup_flash(out, size),
        DfuAction::Flash {
            file,
            sha256,
            no_verify,
            no_reset,
            yes,
        } => flash(&file, sha256.as_deref(), !no_verify, !no_reset, yes),
        DfuAction::Restore { file, yes } => restore(&file, yes),
        DfuAction::Catalog => catalog(),
        DfuAction::Install { target, yes } => install(&target, yes),
        DfuAction::Reset => reset_only(),
        DfuAction::Keyboot => keyboot(),
        DfuAction::RestoreEsc => restore_esc(),
    }
}

fn status(json: bool) -> Result<()> {
    let app = app_present();
    let devices = list_dfu_devices().map_err(dfu_error)?;
    if json {
        let payload = serde_json::json!({
            "app": { "present": app, "vid": 0x342D, "pid": 0xE554 },
            "dfu": {
                "present": !devices.is_empty(),
                "vid": 0x342D,
                "pid": 0xDFA0,
                "devices": devices.iter().map(|device| serde_json::json!({
                    "bus": device.bus,
                    "address": device.address,
                    "serial": device.serial,
                })).collect::<Vec<_>>(),
            }
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }
    println!(
        "应用模式 (342D:E554): {}",
        if app { "在线" } else { "不在" }
    );
    if devices.is_empty() {
        println!("DFU 模式 (342D:DFA0): 不在");
    } else {
        println!("DFU 模式 (342D:DFA0): {} 台", devices.len());
        for device in &devices {
            println!(
                "  bus {} addr {}{}",
                device.bus,
                device.address,
                device
                    .serial
                    .as_deref()
                    .map(|serial| format!(" serial {serial}"))
                    .unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn info() -> Result<()> {
    let mut dfu = open()?;
    let info = dfu.info().map_err(dfu_error)?;
    println!(
        "bootloader: {}.{}",
        info.bootloader_major, info.bootloader_minor
    );
    println!("芯片 ID:    0x{:08X}（WB32FQ95）", info.chip_id);
    println!("flash:      {} KiB", info.flash_size / 1024);
    println!("SRAM:       {} KiB", info.sram_size / 1024);
    println!("应用区:     0x08000000..0x{:08X}", info.app_limit());
    Ok(())
}

fn backup_flash(out: Option<PathBuf>, size: Option<u32>) -> Result<()> {
    let mut dfu = open()?;
    let info = dfu.info().map_err(dfu_error)?;
    println!(
        "芯片 WB32FQ95 / bootloader {}.{} / flash {} KiB",
        info.bootloader_major,
        info.bootloader_minor,
        info.flash_size / 1024
    );
    let total = size.unwrap_or(info.flash_size);
    let mut printer = ProgressPrinter::new("读取");
    let backup = backup::capture(&mut dfu, Some(total), |done| {
        printer.update(done, total as usize)
    })
    .map_err(dfu_error)?;
    printer.finish();

    let bin = out.unwrap_or_else(default_backup_path);
    let meta = backup::save(&backup, &bin).map_err(dfu_error)?;
    println!("已写入 {}（{} 字节）", bin.display(), backup.bytes.len());
    println!("元数据 {}", meta.display());
    println!("SHA-256 {}", backup.meta.sha256);
    Ok(())
}

fn flash(
    file: &Path,
    expected_sha256: Option<&str>,
    verify: bool,
    reset: bool,
    confirmed: bool,
) -> Result<()> {
    let image = FirmwareImage::from_file(file).map_err(dfu_error)?;
    if let Some(expected) = expected_sha256 {
        image.verify_sha256(expected).map_err(dfu_error)?;
        println!("SHA-256 校验通过：{}", image.sha256());
    }
    flash_image(&image, verify, reset, confirmed)
}

fn restore(file: &Path, confirmed: bool) -> Result<()> {
    let backup = backup::load(file).map_err(dfu_error)?;
    println!(
        "备份 {}：{} 字节，base 0x{:08X}，SHA-256 {}",
        file.display(),
        backup.bytes.len(),
        backup.meta.base,
        backup.meta.sha256
    );
    if backup.meta.bootloader.is_empty() {
        println!("提示：没有同名 .json 元数据，只按文件内容恢复");
    }
    let image = FirmwareImage::from_bytes(backup.bytes.clone()).map_err(dfu_error)?;
    flash_image(&image, true, true, confirmed)
}

fn catalog() -> Result<()> {
    let catalog = nut108_dfu::catalog::catalog().map_err(dfu_error)?;
    if let Some(dir) = &catalog.override_dir {
        println!("外部固件目录（NUT108_FIRMWARE_DIR）：{dir}");
    }
    if let Some(problem) = &catalog.problem {
        // 外部目录坏了就不该让人以为「内置那两份还能用」：整份拒绝。
        return Err(Error::Dfu(problem.clone()));
    }
    if catalog.entries.is_empty() {
        return Err(Error::Dfu("固件目录为空".to_string()));
    }
    for entry in &catalog.entries {
        println!(
            "{:<8} {:<14} {:>7} B  {:<10} {}",
            entry.id,
            entry.version,
            entry.size,
            match entry.source {
                nut108_dfu::catalog::Source::Bundled => "已内置",
                nut108_dfu::catalog::Source::External => "外部目录",
            },
            entry.label
        );
        println!("         SHA-256 {}", entry.sha256);
        if let Some(path) = &entry.path {
            println!("         路径 {path}");
        }
        if !entry.available {
            println!(
                "         不可用：{}",
                entry.problem.as_deref().unwrap_or("原因未知")
            );
        }
    }
    Ok(())
}

fn install(target: &str, confirmed: bool) -> Result<()> {
    let firmware = nut108_dfu::catalog::resolve(target).map_err(dfu_error)?;
    println!(
        "目标固件：{} {}（{} 字节）",
        firmware.entry.label, firmware.entry.version, firmware.entry.size
    );
    println!("SHA-256：{}", firmware.entry.sha256);
    // 确认之前不打开 USB 设备：拒绝路径应当是纯本地判断。
    if !confirmed {
        return Err(Error::Dfu(
            "刷写会覆盖整个应用区且不可撤销。确认无误请加 --yes 重跑".to_string(),
        ));
    }
    let image = firmware.image().map_err(dfu_error)?;
    flash_image(&image, true, true, true)
}

fn flash_image(image: &FirmwareImage, verify: bool, reset: bool, confirmed: bool) -> Result<()> {
    let mut dfu = open()?;
    let info = dfu.info().map_err(dfu_error)?;
    println!(
        "目标：WB32FQ95 / flash {} KiB / bootloader {}.{}",
        info.flash_size / 1024,
        info.bootloader_major,
        info.bootloader_minor
    );
    println!(
        "固件：{} 字节 / SHA-256 {}{}",
        image.len(),
        image.sha256(),
        image
            .source()
            .map(|path| format!(" / {}", path.display()))
            .unwrap_or_default()
    );

    if image.len() > info.flash_size as usize {
        return Err(Error::Dfu(format!(
            "固件 {} 字节超过 flash {} 字节",
            image.len(),
            info.flash_size
        )));
    }
    if !confirmed {
        return Err(Error::Dfu(
            "刷写会覆盖整个应用区且不可撤销。确认无误请加 --yes 重跑".to_string(),
        ));
    }

    println!(
        "开始刷写（{}）…",
        if verify {
            "逐页读回校验"
        } else {
            "不校验"
        }
    );
    let mut printer = ProgressPrinter::new("写入");
    let report = nut108_dfu::flash::flash_image(
        &mut dfu,
        image,
        nut108_dfu::protocol::APP_BASE,
        FlashOptions { verify, reset },
        |progress| printer.update(progress.done as usize, progress.total as usize),
    )
    .map_err(dfu_error)?;
    printer.finish();
    println!(
        "完成：{} 页 / {} 字节 / 校验 {}{}",
        report.pages,
        report.bytes,
        if report.verified { "开" } else { "关" },
        if report.reset {
            " / 已复位"
        } else {
            " / 未复位"
        }
    );

    if report.reset {
        print!("等待键盘回到应用模式");
        let _ = std::io::stdout().flush();
        if wait_for_app(Duration::from_secs(20)) {
            println!("：已在线（342D:E554）");
        } else {
            println!("：20 秒内没等到。若灯全灭，单独跑 `nut108 dfu reset` 或拔插一次 USB");
        }
    } else {
        println!("设备仍在 DFU（342D:DFA0），可跑 `nut108 dfu reset` 回应用模式");
    }
    Ok(())
}

fn reset_only() -> Result<()> {
    let mut dfu = open()?;
    dfu.info().map_err(dfu_error)?;
    dfu.reset().map_err(dfu_error)?;
    println!("已发送复位命令");
    print!("等待应用模式");
    let _ = std::io::stdout().flush();
    if wait_for_app(Duration::from_secs(15)) {
        println!("：已在线");
    } else {
        println!("：没等到，试试拔插 USB");
    }
    Ok(())
}

fn keyboot() -> Result<()> {
    let connection = connect()?;
    let map = connection.client.read_keymap()?;
    let mut keys = layer_keys(&map, 0)?;
    let original = keys[0].raw();
    keys[0] = Keycode::new(QK_BOOTLOADER);
    connection.client.write_layer(0, keys)?;
    connection.close();

    save_esc_backup(original)?;
    println!("Esc 已临时改为 QK_BOOT（原值 0x{original:04X}）");
    println!("现在按一下键盘上的 Esc：键盘会断开并进入 DFU（灯全灭属正常）");
    println!("进入后运行 `nut108 dfu info` 确认，再 `nut108 dfu flash <bin> --yes`");
    Ok(())
}

fn restore_esc() -> Result<()> {
    let code = load_esc_backup()?.unwrap_or(KC_ESC);
    let connection = connect()?;
    let map = connection.client.read_keymap()?;
    let mut keys = layer_keys(&map, 0)?;
    keys[0] = Keycode::new(code);
    connection.client.write_layer(0, keys)?;
    connection.close();
    println!("Esc 已恢复为 0x{code:04X}");
    Ok(())
}

fn layer_keys(map: &Keymap, layer: u8) -> Result<Vec<Keycode>> {
    let per_layer = map.rows as usize * map.cols as usize;
    let start = layer as usize * per_layer;
    let end = start + per_layer;
    let slice = map.keycodes.get(start..end).ok_or_else(|| {
        Error::Dfu(format!(
            "键位数组长度 {} 不足以取第 {layer} 层（每层 {per_layer}）",
            map.keycodes.len()
        ))
    })?;
    Ok(slice.iter().map(|raw| Keycode::new(*raw)).collect())
}

#[derive(Debug, Serialize, Deserialize)]
struct EscBackup {
    code: u16,
    created_unix: u64,
}

fn esc_backup_path() -> PathBuf {
    data_dir().join("dfu-esc.json")
}

fn save_esc_backup(code: u16) -> Result<()> {
    let path = esc_backup_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| Error::Io(format!("创建 {} 失败: {error}", parent.display())))?;
    }
    let backup = EscBackup {
        code,
        created_unix: now_unix(),
    };
    let text = serde_json::to_string_pretty(&backup)?;
    fs::write(&path, format!("{text}\n"))
        .map_err(|error| Error::Io(format!("写入 {} 失败: {error}", path.display())))?;
    Ok(())
}

fn load_esc_backup() -> Result<Option<u16>> {
    let path = esc_backup_path();
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)
        .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
    let backup: EscBackup = serde_json::from_str(&text)?;
    Ok(Some(backup.code))
}

fn open() -> Result<Wb32Dfu<nut108_dfu::transport::NusbTransport>> {
    Wb32Dfu::open().map_err(dfu_error)
}

fn wait_for_app(timeout: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if app_present() {
            // 固件初始化 USB/EEPROM 还要一点时间，别急着宣告成功。
            std::thread::sleep(Duration::from_millis(800));
            return true;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    false
}

fn default_backup_path() -> PathBuf {
    PathBuf::from(format!("nut108_backup_{}.bin", now_unix()))
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn dfu_error(error: nut108_dfu::Error) -> Error {
    Error::Dfu(error.to_string())
}

/// 单行进度：只在百分比变化时重绘，避免 512 页刷屏。
struct ProgressPrinter {
    label: &'static str,
    last_percent: u8,
}

impl ProgressPrinter {
    fn new(label: &'static str) -> Self {
        Self {
            label,
            last_percent: u8::MAX,
        }
    }

    fn update(&mut self, done: usize, total: usize) {
        let percent = done
            .saturating_mul(100)
            .checked_div(total)
            .unwrap_or(100)
            .min(100) as u8;
        if percent == self.last_percent {
            return;
        }
        self.last_percent = percent;
        print!(
            "\r{} {:>3}%  {done}/{total} 字节",
            self.label,
            percent.min(100)
        );
        let _ = std::io::stdout().flush();
    }

    fn finish(&mut self) {
        // 进度条一直写在行首，结束时补一个换行，后面的输出才不会粘在一行。
        println!();
        self.last_percent = 100;
    }
}
