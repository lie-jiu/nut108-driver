//! 原始帧旁路记录：设置 `NUT108_TRACE=<path>` 后，每次收发都追加一行 JSONL。
//!
//! 格式与 `docs/baseline/trace-format.md` 一致；用于 M1b 与官方 WebHID 抓包逐字节对拍。
//! 默认关闭，开启后每条帧都会落盘（写入量很小，但不要长期开着）。

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const META: &str = "{\"type\":\"meta\",\"schema_version\":1,\"source\":\"hidapi-capture\",\"device\":{\"vendor_id\":13357,\"product_id\":58708,\"usage_page\":65376,\"usage\":97,\"interface\":1,\"report_size\":32,\"no_report_id\":true},\"notes\":\"NUT108_TRACE 旁路记录，tx 为 33 字节整帧\"}\n";

/// 追踪文件路径；未设置环境变量时为 `None`。
fn path() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("NUT108_TRACE").map(PathBuf::from))
        .as_ref()
}

fn open(path: &PathBuf) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// 常驻追加句柄：避免每帧 open/close 两次文件。
///
/// `meta_written` 与原实现的 `DONE` 同义：无论首次打开是否成功都只尝试补一次 meta。
struct Sink {
    file: Option<File>,
    meta_written: bool,
}

fn sink(path: &PathBuf) -> &'static Mutex<Sink> {
    static SINK: OnceLock<Mutex<Sink>> = OnceLock::new();
    SINK.get_or_init(|| {
        Mutex::new(Sink {
            file: open(path),
            meta_written: false,
        })
    })
}

/// 记录一帧。
pub fn record(dir: &str, bytes: &[u8], note: &str) {
    let Some(path) = path() else {
        return;
    };
    // 每个字节 2 位 hex + 1 个空格，32 字节正好 96；留些余量避免扩容。
    let mut hex = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            hex.push(' ');
        }
        // 写 String 不会失败；忽略返回值只为不引入 unwrap。
        let _ = write!(hex, "{byte:02x}");
    }
    // tx 帧首字节是 report id（0），命令号在 [1]；rx 帧命令号就在 [0]
    let cmd = if dir == "tx" {
        bytes.get(1).copied().unwrap_or(0)
    } else {
        bytes.first().copied().unwrap_or(0)
    };
    let line = format!(
        "{{\"type\":\"frame\",\"dir\":\"{dir}\",\"cmd\":{cmd},\"hex\":\"{hex}\",\"note\":\"{note}\",\"source\":\"hidapi-capture\"}}\n"
    );

    let Ok(mut sink) = sink(path).lock() else {
        return;
    };
    // 打开失败时按原语义每帧重试，成功一次后就常驻句柄。
    if sink.file.is_none() {
        sink.file = open(path);
    }
    if !sink.meta_written {
        if let Some(file) = sink.file.as_mut() {
            let _ = file.write_all(META.as_bytes());
        }
        sink.meta_written = true;
    }
    if let Some(file) = sink.file.as_mut() {
        let _ = file.write_all(line.as_bytes());
    }
}
