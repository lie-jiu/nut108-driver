//! 设备枚举（M0 的 hidapi 编译与调用 spike）。
//!
//! 只做只读枚举：列出 `0x342D:0xE554` 且 usage page 为 `0xFF60` 的接口。
//! 打开、握手、actor 与写事务在 M1a。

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
/// 失败时返回字符串错误：M1a 会换成 `nut108_core::Error`，这里保持 spike 轻量。
pub fn enumerate_nut108() -> Result<Vec<HidInterface>, String> {
    let api = hidapi::HidApi::new().map_err(|error| format!("初始化 hidapi 失败: {error}"))?;

    Ok(api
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
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 没插键盘时也应当成功返回空列表，而不是报错。
    #[test]
    fn enumeration_never_panics() {
        match enumerate_nut108() {
            Ok(devices) => {
                for device in &devices {
                    assert!(device.is_nut108_raw_hid(), "{device:?}");
                }
            }
            Err(message) => panic!("枚举失败: {message}"),
        }
    }
}
