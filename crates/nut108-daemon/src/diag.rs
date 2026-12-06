//! 日志。
//!
//! 守护进程是 GUI 子系统程序，没有控制台：所有排障信息只能落文件。
//! 日志在启动时滚动一次（超过 2 MB 就改名成 `.1`），不做运行中轮转——
//! 单个守护进程的生命周期通常就是一次登录会话。
//!
//! 数据目录不在这里：统一用 `nut108_runtime::connect::data_dir()`，
//! 保证守护进程、CLI 与界面指向同一个目录（方案、备份、设置、租约都在那里）。

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// 单个日志文件的上限。超过就在下次启动时滚动。
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// 打开日志。失败就静默降级为「不记日志」——日志不该挡住守护进程启动。
pub fn init(dir: &Path) {
    let logs = dir.join("logs");
    if fs::create_dir_all(&logs).is_err() {
        return;
    }
    let path = logs.join("nut108d.log");
    roll(&path);
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = LOG.set(Mutex::new(file));
}

/// 启动时滚动：超限就把当前文件改名成 `.1`（覆盖旧的 `.1`）。
fn roll(path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < MAX_LOG_BYTES {
        return;
    }
    let backup = path.with_extension("log.1");
    let _ = fs::remove_file(&backup);
    let _ = fs::rename(path, backup);
}

/// 普通信息。
pub fn info(message: impl AsRef<str>) {
    write("INFO", message.as_ref());
}

/// 警告：可恢复的异常。
pub fn warn(message: impl AsRef<str>) {
    write("WARN", message.as_ref());
}

/// 错误：需要人看一眼。
pub fn error(message: impl AsRef<str>) {
    write("ERROR", message.as_ref());
}

fn write(level: &str, message: &str) {
    let Some(log) = LOG.get() else {
        return;
    };
    let Ok(mut file) = log.lock() else {
        return;
    };
    let _ = writeln!(file, "{} {level:<5} {message}", timestamp());
    let _ = file.flush();
}

/// UTC 时间戳 `YYYY-MM-DD HH:MM:SS`。不引 chrono：只需要一个可读的排序键。
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Howard Hinnant 的 civil_from_days：把「1970 起的天数」还原成年月日。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = u64::try_from(z - era * 146_097).unwrap_or(0);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = i64::try_from(year_of_era).unwrap_or(0) + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_1970_01_01() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn known_date_roundtrips() {
        // 2026-12-06 距 1970-01-01 是 20793 天。
        assert_eq!(civil_from_days(20_793), (2026, 12, 6));
    }

    #[test]
    fn leap_day_is_handled() {
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }
}
