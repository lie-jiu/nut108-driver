//! 托盘图标的唯一来源：两套托盘（Windows 的 `tray-icon`、Linux 的
//! StatusNotifierItem）都从这里取像素。
//!
//! 不引 `image` crate 解 PNG——图标是纯几何图形，代码画出来比带一个解码器便宜。
//! 两个平台的像素格式不同：
//!
//! - Windows（`tray_icon::Icon::from_rgba`）要 **RGBA**；
//! - Linux（StatusNotifierItem 的 `IconPixmap`）要 **ARGB32、网络字节序**，
//!   即每个像素按 `A R G B` 排列。

/// 生成 `size × size` 的 RGBA 像素：圆角方块 + 三根键位横条。
///
/// 图形按 32×32 设计，其余尺寸只是等比缩放同一套像素规则（横条位置按比例取整），
/// 所以传 32 之外的值不会画歪，但也不会有额外细节。
#[must_use]
pub fn rgba(size: u32) -> Vec<u8> {
    let side = i32::try_from(size).unwrap_or(32);
    let mut buffer = vec![0u8; (size * size * 4) as usize];
    let accent = [58u8, 217, 239, 255];
    let ink = [255u8, 255, 255, 235];
    let radius = side.saturating_mul(6) / 32;

    for y in 0..side {
        for x in 0..side {
            // 圆角：四角按到圆心的距离裁掉，其余铺满。
            let dx = if x < radius {
                radius - x
            } else if x > side - radius - 1 {
                x - (side - radius - 1)
            } else {
                0
            };
            let dy = if y < radius {
                radius - y
            } else if y > side - radius - 1 {
                y - (side - radius - 1)
            } else {
                0
            };
            if dx * dx + dy * dy > radius * radius {
                continue;
            }

            let bar = (side * 9 / 32..=side * 12 / 32).contains(&y)
                || (side * 15 / 32..=side * 18 / 32).contains(&y)
                || (side * 21 / 32..=side * 24 / 32).contains(&y);
            let color = if bar && (side * 8 / 32..=side * 23 / 32).contains(&x) {
                ink
            } else {
                accent
            };
            let index = ((y * side + x) * 4) as usize;
            buffer[index..index + 4].copy_from_slice(&color);
        }
    }
    buffer
}

/// 把 [`rgba`] 的像素重排成 ARGB32（网络字节序），供 Linux 托盘使用。
///
/// 只有 Linux 用得到；Windows 侧直接吃 RGBA，所以这个函数按平台裁剪，
/// 免得 `-D warnings` 把「未使用」当成错误。
#[cfg(target_os = "linux")]
#[must_use]
pub fn argb(size: u32) -> Vec<u8> {
    let rgba = rgba(size);
    let mut out = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_rgba_sized() {
        assert_eq!(rgba(32).len(), 32 * 32 * 4);
    }

    #[test]
    fn icon_corners_are_transparent() {
        let pixels = rgba(32);
        assert_eq!(pixels[3], 0, "左上角应透明");
        let center = ((16 * 32 + 4) * 4) as usize;
        assert_eq!(pixels[center + 3], 255, "左侧中部应不透明");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn argb_reorders_each_pixel() {
        let converted = argb(32);
        let rgba = rgba(32);
        assert_eq!(converted.len(), rgba.len());
        // 取一个不透明、非纯白的像素：A R G B 的顺序必须与 RGBA 的 A 对得上。
        let accent = ((16 * 32 + 4) * 4) as usize;
        assert_eq!(converted[accent], 255, "alpha 应在第一个字节");
        assert_eq!(converted[accent + 1], rgba[accent], "R 应跟在 alpha 后");
        assert_eq!(converted[accent + 2], rgba[accent + 1], "G");
        assert_eq!(converted[accent + 3], rgba[accent + 2], "B");
        assert_eq!(converted[0], 0, "左上角仍透明");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn other_sizes_scale_without_panicking() {
        for size in [16, 22, 24, 48, 64] {
            let pixels = rgba(size);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            assert_eq!(argb(size).len(), pixels.len());
        }
    }
}
