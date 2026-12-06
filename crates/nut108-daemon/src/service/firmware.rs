//! 内置固件目录：界面「一键更新 / 一键还原官方固件」的数据源。
//!
//! 目录本身是纯本地数据（编译期嵌入 + 可选的外部目录），**不碰设备**，
//! 所以读它不需要键盘在 DFU 模式，也不会有超时问题。
//!
//! 真正写 flash 的入口是 [`super::dfu::install`]：它按 id 取固件、复核
//! SHA-256，再走与自定义刷写完全相同的页擦写流程。

use nut108_dfu::catalog::Catalog;

/// 读固件目录（不打开 USB 设备）。
///
/// 外部固件目录不可用时不报错，而是返回 `problem` 与空条目，让界面能把
/// 「为什么一键按钮是灰的」直接写在按钮旁边。
pub fn catalog() -> Catalog {
    match nut108_dfu::catalog::catalog() {
        Ok(catalog) => catalog,
        Err(error) => Catalog {
            entries: Vec::new(),
            override_dir: None,
            problem: Some(error.to_string()),
        },
    }
}
