//! 原始帧旁路记录：设置 `NUT108_TRACE=<path>` 后，每次收发都追加一行 JSONL。
//!
//! 格式与 `docs/baseline/trace-format.md` 一致；用于 M1b 与官方 WebHID 抓包逐字节对拍。
//! 默认关闭，开启后每条帧都会落盘（写入量很小，但不要长期开着）。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

/// 追踪文件路径；未设置环境变量时为 `None`。
fn path() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("NUT108_TRACE").map(PathBuf::from))
        .as_ref()
}

/// 首次写入时补一行 meta，保持与 `trace-format.md` 同构。
fn write_meta(path: &PathBuf) {
    static DONE: OnceLock<bool> = OnceLock::new();
    if DONE.get().is_some() {
        return;
    }
    let meta = "{\"type\":\"meta\",\"schema_version\":1,\"source\":\"hidapi-capture\",\"device\":{\"vendor_id\":13357,\"product_id\":58708,\"usage_page\":65376,\"usage\":97,\"interface\":1,\"report_size\":32,\"no_report_id\":true},\"notes\":\"NUT108_TRACE 旁路记录，tx 为 33 字节整帧\"}\n";
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(meta.as_bytes());
    }
    let _ = DONE.set(true);
}

/// 记录一帧。
pub fn record(dir: &str, bytes: &[u8], note: &str) {
    let Some(path) = path() else {
        return;
    };
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    // tx 帧首字节是 report id（0），命令号在 [1]；rx 帧命令号就在 [0]
    let cmd = if dir == "tx" {
        bytes.get(1).copied().unwrap_or(0)
    } else {
        bytes.first().copied().unwrap_or(0)
    };
    let line = format!(
        "{{\"type\":\"frame\",\"dir\":\"{dir}\",\"cmd\":{cmd},\"hex\":\"{hex}\",\"note\":\"{note}\",\"source\":\"hidapi-capture\"}}\n"
    );
    write_meta(path);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}
