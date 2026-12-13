//! Linux S0 探针：证伪「hidraw 接受 33 字节写」这个全案前提。
//!
//! 对应原 Linux 移植计划 §3（计划已清理，实测结论见 `docs/baseline/linux-s0-results.md`）。**只在 Linux 上跑**，不参与任何 crate 的
//! 正常构建（example 不随 `cargo build` 编译）。它刻意不依赖本项目的设备栈，
//! 只用 `hidapi` 裸调：一旦这里失败，就说明不是我们的封装有问题。
//!
//! ```bash
//! cargo run -p nut108-runtime --example linux_probe
//! ```
//!
//! 退出码即 §3.3 的判读结果，方便脚本化留证：
//!
//! | 退出码 | 结果 | 含义 |
//! |---|---|---|
//! | 0 | A | 33 字节写成功 + 读到协议版本回包 → 协议层零改动 |
//! | 2 | B | 33 字节写失败但 32 字节成功 → 内核按 32 字节裁剪报告，改 `WRITE_SIZE` |
//! | 3 | C | hidapi 里没有 0xFF60 接口 → 多半是权限不足（usage_page 退化） |
//! | 4 | D | 32/33 两种帧长都失败 → 真实 output report 长度与假设不符 |
//! | 1 | — | 其它错误（初始化失败、打不开设备等），看输出 |

use std::ffi::CString;
use std::process::ExitCode;

use hidapi::{HidApi, HidDevice};

/// 键盘应用模式的 VID/PID（厂商 Westberry Tech.，固件 pid.c 定义）。
const VID: u16 = 0x342d;
const PID_APP: u16 = 0xe554;
/// DFU 模式：S0 要求先退出该模式，这里只用来给提示。
const PID_DFU: u16 = 0xdfa0;
/// raw HID 接口的 usage page（QMK/VIA 约定：0xFF60 / usage 0x61）。
const USAGE_PAGE_RAW: u16 = 0xff60;

/// 帧长：与 `nut108_core::protocol` 同口径，故意写字面量而不是 use 它——
/// 探针要能独立证明「33 字节对不对」，跟着常量走就成了循环论证。
const REPORT_SIZE: usize = 32;
const WRITE_SIZE: usize = REPORT_SIZE + 1;

/// `GetProtocolVersion`。
const CMD_GET_PROTOCOL_VERSION: u8 = 0x01;

fn main() -> ExitCode {
    // 这个 example 会被 `cargo check --workspace --all-targets` 在 Windows 上也编一遍
    // （CI 的 rust job 就是这么跑的），所以非 Linux 上必须是**能编译的桩**。
    if !cfg!(target_os = "linux") {
        println!("S0 探针只针对 Linux（hidraw / udev），当前平台跳过");
        return ExitCode::SUCCESS;
    }

    println!("== NUT108 Linux S0 探针 ==");
    dump_sysfs();
    println!();

    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            println!("[失败] hidapi 初始化：{error}");
            println!("       Linux 上多为缺少 libudev 或 /dev 不可访问");
            return ExitCode::from(1);
        }
    };

    let path = match dump_hidapi(&api) {
        Ok(path) => path,
        Err(code) => return ExitCode::from(code),
    };

    let device = match api.open_path(&path) {
        Ok(device) => device,
        Err(error) => {
            println!("[失败] 打开 {}：{error}", path.to_string_lossy());
            // 区分三种「打不开」，处置完全不同（2026-12-08 在受限 /dev 的沙箱里实测：
            // 枚举能读到完整 usage，只有 open 失败，且报的是 ENOENT 而不是 EACCES）
            match errno(&error) {
                Some(2) => {
                    println!(
                        "       ENOENT：/dev 里没有这个节点。本进程跑在受限 /dev（容器/沙箱）里，"
                    );
                    println!("       请在**本机普通终端**重跑，不要用 agent 的 Bash");
                }
                Some(13) => {
                    println!("       EACCES：权限不足。装 udev 规则后必须在**本机桌面会话**里重跑");
                    println!("       （ssh 里 uaccess 不生效，TAG+=\"uaccess\" 绑的是活动会话）");
                }
                Some(16) => println!("       EBUSY：设备被别的进程独占（先关掉正在跑的 nut108d）"),
                _ => {}
            }
            println!("RESULT: C");
            return ExitCode::from(3);
        }
    };

    probe_write(&api, &device)
}

/// 不带 hidapi 的旁证：`/sys` 里能看到的接口与 `/dev` 上的权限位。
///
/// 这段是 S2「降级枚举」的数据源预演：没有权限时 hidapi 看不到设备，
/// 但 `/sys/class/hidraw/*/device/uevent` 一定看得到。
fn dump_sysfs() {
    println!("-- /sys/class/hidraw 与 /dev 权限 --");
    let dir = std::path::Path::new("/sys/class/hidraw");
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            println!("读不到 {}：{error}", dir.display());
            return;
        }
    };

    let mut found = false;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy().into_owned();
        // uevent 里的 HID_ID 形如 0003:0000342D:0000E554（大写、8 位）
        let uevent = entry.path().join("device/uevent");
        let text = std::fs::read_to_string(&uevent).unwrap_or_default();
        let hid_id = text
            .lines()
            .find_map(|line| line.strip_prefix("HID_ID="))
            .unwrap_or("-");
        let hid_name = text
            .lines()
            .find_map(|line| line.strip_prefix("HID_NAME="))
            .unwrap_or("-");
        let lower = hid_id.to_ascii_lowercase();
        let is_nut108 = lower.contains("342d") && lower.contains("e554");
        if is_nut108 {
            found = true;
        }

        let dev = std::path::Path::new("/dev").join(&name);
        let mode = node_mode(&dev);

        println!(
            "{}{name}: HID_ID={hid_id} HID_NAME={hid_name} /dev 权限={}",
            if is_nut108 { ">> " } else { "   " },
            mode.unwrap_or_else(|| "不可见".into()),
        );
    }

    if !found {
        println!(
            "   没有 342D:E554 的 hidraw 节点 —— 键盘没插 / 还在 DFU 模式 / \
             刚跑完 `udevadm trigger` 时节点会短暂消失（重跑一次即可）"
        );
    }

    // DFU 是纯 usb 设备、没有 hidraw 节点，从 sysfs 直接确认省一轮白折腾
    if let Ok(entries) = std::fs::read_dir("/sys/bus/usb/devices") {
        for entry in entries.flatten() {
            let vendor = read_hex(entry.path().join("idVendor"));
            let product = read_hex(entry.path().join("idProduct"));
            if vendor == VID && product == PID_DFU {
                println!("   !! 键盘处于 DFU 模式（342d:dfa0）：先按 Fn+右Shift+Esc 退出再重跑");
            }
        }
    }
}

/// `/dev/hidrawN` 的权限位，形如 `0660`；节点不可见时返回 `None`。
///
/// 0600 表示还没有 ACL；uaccess 生效后会看到 0660 且 `ls` 里有 `+`。
/// 用 cfg 而不是 `cfg!(...)`：`std::os::unix` 在 Windows 上根本不存在，
/// 写在一个函数体里也要分平台编译。
#[cfg(target_os = "linux")]
fn node_mode(path: &std::path::Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).ok()?;
    Some(format!("{:04o}", meta.permissions().mode() & 0o777))
}

/// 非 Linux 上没有 `/dev/hidraw*` 这回事。
#[cfg(not(target_os = "linux"))]
fn node_mode(_path: &std::path::Path) -> Option<String> {
    None
}

/// 读 sysfs 里的十六进制 id（带换行）。
fn read_hex(path: std::path::PathBuf) -> u16 {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| u16::from_str_radix(text.trim(), 16).ok())
        .unwrap_or(0)
}

/// hidapi 视角的枚举结果，返回目标接口路径。
///
/// 返回 `Err(退出码)` 表示已经可以判定结论、不必再往下走。
fn dump_hidapi(api: &HidApi) -> Result<CString, u8> {
    println!("-- hidapi device_list --");
    let mut target = None;
    let mut saw_vendor = false;

    for info in api.device_list() {
        let is_ours = info.vendor_id() == VID && info.product_id() == PID_APP;
        if info.vendor_id() == VID {
            saw_vendor = true;
        }
        if is_ours {
            println!(
                ">> {:04x}:{:04x} usage_page={:#06x} usage={:#06x} iface={} path={}",
                info.vendor_id(),
                info.product_id(),
                info.usage_page(),
                info.usage(),
                info.interface_number(),
                info.path().to_string_lossy()
            );
            // usage_page 要读报告描述符才能填，没权限时退化为 0；先按严格条件挑，
            // 挑不到就退而求其次继续走写测试，这样能拿到 B 而不是假的 C。
            if info.usage_page() == USAGE_PAGE_RAW && target.is_none() {
                target = Some(info.path().to_owned());
            }
            if info.usage_page() == 0 {
                println!("   注意：usage_page 为 0 —— 权限不足或描述符读不出（结果 C 的形态）");
            }
        } else {
            println!(
                "   {:04x}:{:04x} usage_page={:#06x} usage={:#06x} iface={} product={}",
                info.vendor_id(),
                info.product_id(),
                info.usage_page(),
                info.usage(),
                info.interface_number(),
                info.product_string().unwrap_or("-")
            );
        }
    }

    if let Some(path) = target {
        return Ok(path);
    }

    if saw_vendor {
        println!("[中断] 找到 342d 设备，但没有 usage_page=0xff60 的接口");
        println!("RESULT: C");
        return Err(3);
    }

    println!("[中断] hidapi 里完全没有 342d:* 设备");
    println!("       若上面 /sys 里有 342D:E554，那是纯权限问题（结果 C）");
    println!("       若 /sys 里也没有，键盘没插或还在 DFU");
    println!("RESULT: C");
    Err(3)
}

/// 真正的判据：写 `00 + 32 字节`、读回、逐字节解释。
fn probe_write(api: &HidApi, device: &HidDevice) -> ExitCode {
    let mut frame = [0u8; WRITE_SIZE];
    frame[0] = 0x00; // report id：无编号报告也要写，Windows 与 Linux 同口径
    frame[1] = CMD_GET_PROTOCOL_VERSION;

    println!();
    println!("-- 写 {WRITE_SIZE} 字节（0x00 + 32 负载），命令 0x01 --");
    if let Err(error) = device.write(&frame) {
        println!("[失败] write -> {error}");
        return write_failed(api, device, &error);
    }
    println!("write -> {WRITE_SIZE} 字节");

    let mut buf = [0u8; WRITE_SIZE];
    let read = match device.read_timeout(&mut buf, 1000) {
        Ok(read) => read,
        Err(error) => {
            println!("[失败] read -> {error}");
            println!("RESULT: D");
            return ExitCode::from(4);
        }
    };

    if read == 0 {
        // 写成功却没回包：固件对未知命令会回 0xFF，不该完全静默
        println!("[失败] read -> 超时，没有回包");
        println!("RESULT: D");
        return ExitCode::from(4);
    }

    println!("read -> {read} 字节: {:02x?}", &buf[..read]);
    // 有的后端带 report id 前缀（33），有的不带（32）
    let payload = if read == WRITE_SIZE {
        &buf[1..]
    } else {
        &buf[..read]
    };
    if payload.first() == Some(&CMD_GET_PROTOCOL_VERSION) {
        // 与 `session.rs` 的 handshake 同口径：payload[1..3] 是一个 **u16 大端**，
        // 不是 major/minor 两个字节。真机回 `00 0c` = 协议版本 12。
        let version = u16::from_be_bytes([
            payload.get(1).copied().unwrap_or(0),
            payload.get(2).copied().unwrap_or(0),
        ]);
        println!("[通过] 协议版本 {version}（u16 BE，命令回显 0x01 正确）");
        println!("RESULT: A");
        ExitCode::SUCCESS
    } else {
        println!(
            "[可疑] 回包首字节 {:#04x}，不是 0x01（0xff = 固件不认这个命令）",
            payload.first().copied().unwrap_or(0)
        );
        println!("RESULT: D");
        ExitCode::from(4)
    }
}

/// 把 hidapi 包着的 errno 取出来，用来区分 ENOENT / EACCES / EBUSY / EINVAL。
fn errno(error: &hidapi::HidError) -> Option<i32> {
    match error {
        hidapi::HidError::IoError { error } => error.raw_os_error(),
        _ => None,
    }
}

/// 33 字节写失败时补一次 32 字节实验，把 B（内核裁剪）与 D（帧长真不对）分开。
fn write_failed(api: &HidApi, device: &HidDevice, error: &hidapi::HidError) -> ExitCode {
    println!(
        "       errno={:?}（22=EINVAL、5=EIO：内核拒绝这个帧长）",
        errno(error)
    );

    println!();
    println!("-- 回退实验：写 {REPORT_SIZE} 字节（去掉 report id 前缀）--");
    let mut frame = [0u8; REPORT_SIZE];
    frame[0] = CMD_GET_PROTOCOL_VERSION;
    match device.write(&frame) {
        Ok(written) => {
            println!("write -> {written} 字节（成功）");
            println!(
                "[结论] 内核按 {REPORT_SIZE} 字节裁剪报告：把 WRITE_SIZE 改成 {REPORT_SIZE} 即可"
            );
            println!("RESULT: B");
            ExitCode::from(2)
        }
        Err(error) => {
            println!("[失败] write -> {error}");
            println!("[结论] 两种帧长都被拒 → 真实 output report 长度与假设不符，需量描述符");
            println!("       旁证：{}", describe_raw(api));
            println!("RESULT: D");
            ExitCode::from(4)
        }
    }
}

/// 给结果 D 的补充信息：把 raw 接口的路径再列一遍，方便比对 `HIDIOCGRAWINFO`。
fn describe_raw(api: &HidApi) -> String {
    let mut list = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() == VID && info.product_id() == PID_APP {
            list.push(format!(
                "iface={} usage_page={:#06x} path={}",
                info.interface_number(),
                info.usage_page(),
                info.path().to_string_lossy()
            ));
        }
    }
    if list.is_empty() {
        "（hidapi 已看不到 342d:e554）".into()
    } else {
        list.join("; ")
    }
}
