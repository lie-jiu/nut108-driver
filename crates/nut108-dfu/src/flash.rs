//! 刷写流程：按 256 字节页擦→写→读回校验，最后复位回应用区。
//!
//! 与官方 `wb32-dfu-updater` 的差异（**有意**）：
//! 1. 官方工具 `-t -R -D` 里的 `-R` 实际不生效（`main.c` 只有一个 `mode` 变量，
//!    `-D` 会覆盖 `-R`），所以刷完常停在 DFU；这里把复位做成独立步骤。
//! 2. 官方对每页都先读再擦再合并；这里整页直接用镜像覆盖，只有最后一页
//!    不足 256 字节时读回保留尾部，减少一半命令量。
//! 3. 读保护（`0x1A`）不自动写选项字节；只报错并指向官方 `-t`。

use crate::device::{Wb32Dfu, ensure_in_range};
use crate::error::{Error, Result};
use crate::image::FirmwareImage;
use crate::protocol::FLASH_PAGE_SIZE;
use crate::transport::Transport;

/// 刷写选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashOptions {
    /// 每页写完后读回比对。
    pub verify: bool,
    /// 刷完发 `RESET` 让键盘回到应用模式。
    pub reset: bool,
}

impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            verify: true,
            reset: true,
        }
    }
}

/// 进度回调载荷。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashProgress {
    /// 已处理字节。
    pub done: u32,
    /// 总字节。
    pub total: u32,
}

/// 刷写结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashReport {
    /// 写入字节数。
    pub bytes: u32,
    /// 写入页数（含最后一页补齐）。
    pub pages: u32,
    /// 是否逐页读回校验。
    pub verified: bool,
    /// 是否发过复位。
    pub reset: bool,
    /// 固件 SHA-256。
    pub sha256: String,
}

/// 把镜像刷到 `base` 起的位置。
///
/// # Errors
///
/// - 镜像超出 flash 范围：`OutOfRange`
/// - 芯片读保护：`ReadProtected`
/// - 设备报错或读回不一致：`Command` / `Protocol`
pub fn flash_image<T: Transport>(
    dfu: &mut Wb32Dfu<T>,
    image: &FirmwareImage,
    base: u32,
    options: FlashOptions,
    mut progress: impl FnMut(FlashProgress),
) -> Result<FlashReport> {
    let info = dfu.info()?;
    ensure_in_range(base, image.len(), &info)?;
    // 越界已经排除了「写不进去」，这里再排除「写得进去但不是固件」：
    // 哈希只能证明文件没被改过，证明不了它是一份 WB32 应用区镜像。
    image.validate_vector_table(&info)?;

    let total =
        u32::try_from(image.len()).map_err(|_| Error::Image("镜像超过 4 GiB".to_string()))?;
    let pages = image.len().div_ceil(FLASH_PAGE_SIZE);
    let mut done = 0u32;

    for page in 0..pages {
        let offset = page * FLASH_PAGE_SIZE;
        let page_addr = base + offset as u32;
        let chunk = &image.bytes()[offset..(offset + FLASH_PAGE_SIZE).min(image.len())];

        if chunk.len() == FLASH_PAGE_SIZE {
            dfu.erase_pages(page_addr, 1)?;
            dfu.write_page(page_addr, chunk)?;
            if options.verify {
                let back = dfu.read_flash(page_addr, FLASH_PAGE_SIZE, |_| {})?;
                if back != chunk {
                    return Err(Error::Protocol(format!(
                        "读回校验失败 @0x{page_addr:08X}：第 {page} 页内容不一致"
                    )));
                }
            }
        } else {
            // 最后一页不满：先读回原内容，只覆盖镜像片段，尾部保持原样。
            let mut buffer = dfu.read_flash(page_addr, FLASH_PAGE_SIZE, |_| {})?;
            buffer[..chunk.len()].copy_from_slice(chunk);
            dfu.erase_pages(page_addr, 1)?;
            dfu.write_page(page_addr, &buffer)?;
            if options.verify {
                let back = dfu.read_flash(page_addr, FLASH_PAGE_SIZE, |_| {})?;
                if back != buffer {
                    return Err(Error::Protocol(format!(
                        "读回校验失败 @0x{page_addr:08X}：末页内容不一致"
                    )));
                }
            }
        }

        done += chunk.len() as u32;
        progress(FlashProgress { done, total });
    }

    if options.reset {
        dfu.reset()?;
    }

    Ok(FlashReport {
        bytes: total,
        pages: u32::try_from(pages).unwrap_or(u32::MAX),
        verified: options.verify,
        reset: options.reset,
        sha256: image.sha256().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::APP_BASE;
    use crate::transport::fake::FakeDevice;

    fn image(len: usize, seed: u8) -> FirmwareImage {
        let mut bytes = (0..len)
            .map(|index| seed.wrapping_add(index as u8))
            .collect::<Vec<_>>();
        // 合法向量表：初始 SP 落 SRAM、Reset 落应用区且带 Thumb 位。
        // `flash_image` 刷写前会校验它，测试镜像也得像一份真固件。
        if bytes.len() >= 8 {
            bytes[0..4].copy_from_slice(&0x2000_0400u32.to_le_bytes());
            bytes[4..8].copy_from_slice(&0x0800_01B9u32.to_le_bytes());
        }
        FirmwareImage::from_bytes(bytes).expect("构造镜像")
    }

    #[test]
    fn flash_writes_every_page_and_resets() {
        let mut dfu = Wb32Dfu::new(FakeDevice::new());
        let image = image(700, 0x10);
        let report =
            flash_image(&mut dfu, &image, APP_BASE, FlashOptions::default(), |_| {}).expect("刷写");

        assert_eq!(report.pages, 3);
        assert!(
            report.verified && report.reset,
            "默认应校验并复位：{report:?}"
        );
        let last = dfu.io().commands.last().copied();
        assert_eq!(last, Some("RESET"), "最后一条命令必须是复位");
        assert_eq!(
            dfu.read_flash(APP_BASE, 700, |_| {}).expect("读回"),
            image.bytes()
        );
    }

    #[test]
    fn last_page_keeps_trailing_bytes() {
        let mut device = FakeDevice::new();
        device.flash[..FLASH_PAGE_SIZE].fill(0xA5);
        let mut dfu = Wb32Dfu::new(device);
        let image = image(100, 0x00);
        flash_image(&mut dfu, &image, APP_BASE, FlashOptions::default(), |_| {}).expect("刷写");

        let page = dfu
            .read_flash(APP_BASE, FLASH_PAGE_SIZE, |_| {})
            .expect("读页");
        assert_eq!(&page[..100], image.bytes());
        assert!(
            page[100..].iter().all(|byte| *byte == 0xA5),
            "末页尾部必须保留原内容"
        );
    }

    #[test]
    fn reset_can_be_skipped() {
        let mut dfu = Wb32Dfu::new(FakeDevice::new());
        let image = image(64, 0x00);
        let report = flash_image(
            &mut dfu,
            &image,
            APP_BASE,
            FlashOptions {
                verify: false,
                reset: false,
            },
            |_| {},
        )
        .expect("刷写");
        assert!(!report.reset && !report.verified);
        assert!(!dfu.io().commands.contains(&"RESET"));
    }

    #[test]
    fn progress_reaches_total() {
        let mut dfu = Wb32Dfu::new(FakeDevice::new());
        let image = image(600, 0x00);
        let mut last = 0;
        flash_image(
            &mut dfu,
            &image,
            APP_BASE,
            FlashOptions::default(),
            |progress| {
                assert!(progress.done <= progress.total);
                last = progress.done;
            },
        )
        .expect("刷写");
        assert_eq!(last, 600);
    }

    #[test]
    fn oversize_image_is_rejected_before_erasing() {
        let mut device = FakeDevice::with_flash(1024);
        device.flash.fill(0x11);
        let mut dfu = Wb32Dfu::new(device);
        let image = image(2048, 0x00);
        let error = flash_image(&mut dfu, &image, APP_BASE, FlashOptions::default(), |_| {})
            .expect_err("必须拒绝");
        assert!(matches!(error, Error::OutOfRange { .. }));
        assert!(!dfu.io().commands.contains(&"ERASE"), "拒绝前不能擦任何页");
        assert!(dfu.io().flash.iter().all(|byte| *byte == 0x11));
    }

    #[test]
    fn write_failure_stops_and_reports() {
        let mut device = FakeDevice::new();
        device.fail_after_pages = Some(2);
        let mut dfu = Wb32Dfu::new(device);
        let image = image(1024, 0x00);
        let error = flash_image(&mut dfu, &image, APP_BASE, FlashOptions::default(), |_| {})
            .expect_err("第三页应失败");
        assert!(matches!(
            error,
            Error::Command {
                command: "WRITE_PAGE",
                status: crate::protocol::Status::WriteFail
            }
        ));
    }

    #[test]
    fn non_firmware_payload_is_rejected_before_erasing() {
        let mut device = FakeDevice::new();
        device.flash.fill(0x11);
        let mut dfu = Wb32Dfu::new(device);
        // 典型坏包：HTTP 错误页被存成 .bin（大小和哈希都可能自洽）。
        let html = b"<!DOCTYPE html><html><body>404</body></html>".to_vec();
        let image = FirmwareImage::from_bytes(html).expect("构造");
        let error = flash_image(&mut dfu, &image, APP_BASE, FlashOptions::default(), |_| {})
            .expect_err("必须拒绝");
        assert!(matches!(error, Error::Image(_)), "{error:?}");
        assert!(!dfu.io().commands.contains(&"ERASE"), "拒绝前不能擦任何页");
        assert!(dfu.io().flash.iter().all(|byte| *byte == 0x11));
    }

    #[test]
    fn read_protection_is_reported_without_writing() {
        let mut device = FakeDevice::new();
        device.read_protected = true;
        let mut dfu = Wb32Dfu::new(device);
        let image = image(256, 0x00);
        let error = flash_image(&mut dfu, &image, APP_BASE, FlashOptions::default(), |_| {})
            .expect_err("读保护必须报错");
        assert!(matches!(error, Error::ReadProtected));
    }
}
