//! 设备枚举（M0 的 hidapi 编译与调用 spike）。
//!
//! 只做只读枚举：列出 `0x342D:0xE554` 且 usage page 为 `0xFF60` 的接口。
//! 打开、握手、actor 与写事务在 M1a。

use nut108_core::error::{Error, Result};
use nut108_core::protocol::{PRODUCT_ID, USAGE_PAGE, VENDOR_ID};
use serde::Serialize;

/// 一条候选接口。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HidInterface {
    /// 系统路径，用于打开与做设备租约哈希。
    pub path: String,
    /// 产品名（可能为空）。
    pub product_name: Option<String>,
    /// 序列号。
    pub serial: Option<String>,
    /// VID。
    pub vendor_id: u16,
    /// PID。
    pub product_id: u16,
    /// usage page。
    pub usage_page: u16,
    /// usage。
    pub usage: u16,
    /// 接口号。
    pub interface_number: i32,
}

impl HidInterface {
    /// 是否是 NUT108 的 raw HID 接口。
    #[must_use]
    pub fn is_nut108_raw_hid(&self) -> bool {
        self.vendor_id == VENDOR_ID
            && self.product_id == PRODUCT_ID
            && self.usage_page == USAGE_PAGE
    }
}

/// 枚举所有 HID 接口并过滤出 NUT108。
///
/// 空列表分两种，必须分开报（Linux）：
///
/// - **设备真没插** → 返回空 `Vec`，由上层报"未找到 NUT108"；
/// - **设备插着但看不到** → 返回 [`Error::Permission`]，文案指向 udev。
///
/// 判定靠 `/sys/class/hidraw/*/device/uevent` 这个旁证：它世界可读，
/// 而且不依赖 hidapi 有没有权限 `open()`。实测（2026-12-08）Linux 上没权限时
/// hidapi 其实**仍能枚举出** `usage_page=0xff60`（usage 来自世界可读的
/// `report_descriptor`），所以这条路主要是兜住"枚举不到"的边角情形
/// （2.4G 接收器、hidapi 静态链接差异、后端只认特定报告形态）。
pub fn enumerate_nut108() -> Result<Vec<HidInterface>> {
    let api = hidapi::HidApi::new()
        .map_err(|error| Error::Transport(format!("初始化 hidapi 失败: {error}")))?;

    let interfaces: Vec<HidInterface> = api
        .device_list()
        .filter(|device| {
            device.vendor_id() == VENDOR_ID
                && device.product_id() == PRODUCT_ID
                && device.usage_page() == USAGE_PAGE
        })
        .map(|device| HidInterface {
            path: device.path().to_string_lossy().into_owned(),
            product_name: device.product_string().map(str::to_owned),
            serial: device.serial_number().map(str::to_owned),
            vendor_id: device.vendor_id(),
            product_id: device.product_id(),
            usage_page: device.usage_page(),
            usage: device.usage(),
            interface_number: device.interface_number(),
        })
        .collect();

    #[cfg(target_os = "linux")]
    if interfaces.is_empty()
        && let Some(node) = scan_hidraw_sysfs(std::path::Path::new("/sys/class/hidraw"))
    {
        return Err(Error::Permission(format!(
            "设备已插入（{node}）但当前用户看不到它的 HID 接口：\
             装 udev 规则后执行 `sudo udevadm control --reload && sudo udevadm trigger`，\
             并确认是在本机桌面会话里（不是 ssh）"
        )));
    }

    Ok(interfaces)
}

/// 在 sysfs 里找 `342D:E554` 的 hidraw 节点，返回节点名（如 `hidraw5`）。
///
/// `None` = 真的没有这个设备（没插 / 还在 DFU）。
#[cfg(target_os = "linux")]
fn scan_hidraw_sysfs(root: &std::path::Path) -> Option<String> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let uevent = entry.path().join("device/uevent");
        let Ok(text) = std::fs::read_to_string(uevent) else {
            continue;
        };
        if uevent_is_nut108(&text) {
            return Some(entry.file_name().to_string_lossy().into_owned());
        }
    }
    None
}

/// `HID_ID` 是否为本产品的 VID/PID。
///
/// 格式：`HID_ID=0003:0000342D:0000E554`（bus:vid:pid，十六进制大写、各 8 位）。
/// 大小写与位数都不做假设：固件/内核版本变过一次格式，硬匹配会静默失效。
#[cfg(target_os = "linux")]
fn uevent_is_nut108(uevent: &str) -> bool {
    let Some(value) = uevent.lines().find_map(|line| line.strip_prefix("HID_ID=")) else {
        return false;
    };
    let mut parts = value.split(':');
    // bus:vid:pid —— 只看后两段，bus 是 0003 (USB) 还是别的都不影响判断
    let (Some(_bus), Some(vendor), Some(product)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    u16::from_str_radix(vendor.trim(), 16) == Ok(VENDOR_ID)
        && u16::from_str_radix(product.trim(), 16) == Ok(PRODUCT_ID)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 没插键盘时也应当成功返回空列表，而不是报错（或报权限错误）。
    #[test]
    fn enumeration_never_panics() {
        match enumerate_nut108() {
            Ok(devices) => {
                for device in &devices {
                    assert!(device.is_nut108_raw_hid(), "{device:?}");
                }
            }
            // 设备插着但本进程没有权限时，返回 Permission 是**正确**结果
            Err(Error::Permission(message)) => assert!(!message.is_empty()),
            Err(error) => panic!("枚举失败: {error}"),
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn uevent_matching_ignores_bus_and_case() {
        // 2026-12-08 在真机上抓到的原样输出
        let real = "DRIVER=hid-generic\nHID_ID=0003:0000342D:0000E554\nHID_NAME=LEKU NUT108\n";
        assert!(uevent_is_nut108(real));
        assert!(uevent_is_nut108("HID_ID=0003:0000342d:0000e554\n"));
        // 鼠标 / 接收器不能算
        assert!(!uevent_is_nut108("HID_ID=0003:0000046D:0000C547\n"));
        // DFU 模式没有 hidraw 节点，但万一有也不该被当成应用模式
        assert!(!uevent_is_nut108("HID_ID=0003:0000342D:0000DFA0\n"));
        // 半截/畸形行不能 panic
        assert!(!uevent_is_nut108("HID_ID=0003:0000342D\n"));
        assert!(!uevent_is_nut108("HID_NAME=LEKU NUT108\n"));
    }
}
