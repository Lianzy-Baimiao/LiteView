//! 拉直预览以原图中心旋转。确认时只计算裁剪框内的像素，避免分配整张中间图。
use super::IRect;
use image::{Rgba, RgbaImage};
use rayon::prelude::*;

/// 在旋转后的图像内找一个居中的有效矩形。其四角逆旋转后的投影必须落在原图内。
pub(crate) fn bounds(w: u32, h: u32, angle: f32, ratio: Option<f32>) -> IRect {
    if angle == 0.0 || w == 0 || h == 0 {
        return IRect::full(w, h);
    }
    let (sin, cos) = f64::from(angle.abs()).to_radians().sin_cos();
    let (width, height) = (f64::from(w), f64::from(h));
    let aspect = ratio.map(f64::from).unwrap_or(width / height);
    let max_height = (width / (aspect * cos + sin)).min(height / (aspect * sin + cos));
    // 从两边对称向内取整，奇数尺寸或极细图至少保留一个像素。
    let inset = |total: u32, span: f64| {
        (((f64::from(total) - span) * 0.5).ceil() as u32).min((total - 1) / 2)
    };
    // 偶数边长对称裁剪后至少剩两列（行），像素中心距中线 0.5 像素。
    // 极窄比例下，另一边也要给这半个像素的投影留出空间。
    let limit = |other: u32| {
        if other.is_multiple_of(2) { (f64::from(other) - cos) / sin } else { f64::INFINITY }
    };
    let x = inset(w, (max_height * aspect).min(limit(h)));
    let y = inset(h, max_height.min(limit(w)));
    IRect::new(x, y, w - x, h - y)
}

/// Catmull-Rom 三次卷积，预乘透明度后插值，避免透明边缘出现杂色。
fn weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [-0.5 * t + t2 - 0.5 * t3, 1.0 - 2.5 * t2 + 1.5 * t3, 0.5 * t + 2.0 * t2 - 1.5 * t3, 0.5 * (t3 - t2)]
}

fn sample(img: &RgbaImage, x: f64, y: f64) -> Rgba<u8> {
    if x < -0.5 || y < -0.5 || x >= f64::from(img.width()) - 0.5 || y >= f64::from(img.height()) - 0.5 {
        return Rgba([0; 4]);
    }
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let wx = weights((x - f64::from(ix)) as f32);
    let wy = weights((y - f64::from(iy)) as f32);
    let mut rgb = [0.0; 3];
    let mut alpha = 0.0;
    for (row, dy) in wy.into_iter().enumerate() {
        let sy = (iy + row as i32 - 1).clamp(0, img.height() as i32 - 1) as u32;
        for (col, dx) in wx.into_iter().enumerate() {
            let sx = (ix + col as i32 - 1).clamp(0, img.width() as i32 - 1) as u32;
            let pixel = img.get_pixel(sx, sy);
            let weight = dx * dy * f32::from(pixel[3]);
            alpha += weight;
            for i in 0..3 {
                rgb[i] += weight * f32::from(pixel[i]);
            }
        }
    }
    if alpha < 0.5 {
        return Rgba([0; 4]);
    }
    let [r, g, b] = rgb.map(|v| (v / alpha).round() as u8);
    Rgba([r, g, b, alpha.round() as u8])
}

pub(crate) fn render(img: &RgbaImage, rect: IRect, angle: f32) -> RgbaImage {
    if angle == 0.0 {
        return super::ops::extract(img, rect);
    }
    let (sin, cos) = f64::from(angle).to_radians().sin_cos();
    let cx = (f64::from(img.width()) - 1.0) * 0.5;
    let cy = (f64::from(img.height()) - 1.0) * 0.5;
    let mut out = RgbaImage::new(rect.width(), rect.height());
    out.par_enumerate_pixels_mut().for_each(|(x, y, dst)| {
        let dx = f64::from(rect.x0 + x) - cx;
        let dy = f64::from(rect.y0 + y) - cy;
        *dst = sample(img, cx + dx * cos + dy * sin, cy - dx * sin + dy * cos);
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_rotation_covers_odd_and_even_sizes_and_preserves_alpha() {
        for (w, h) in [(161, 119), (80, 150), (3, 50), (1, 1)] {
            let img = RgbaImage::from_pixel(w, h, Rgba([11, 77, 143, 137]));
            for angle in [-45.0, -30.0, -15.0, -1.2, 0.1, 2.0, 15.0, 44.9, 45.0] {
                for ratio in [None, Some(1.0), Some(2.0 / 3.0), Some(2.4)] {
                    let r = bounds(w, h, angle, ratio);
                    assert!(!r.is_empty());
                    assert!(render(&img, r, angle).pixels().all(|p| *p == img[(0, 0)]), "{w} {h} {angle} {r:?}");
                }
            }
        }
    }

    #[test]
    fn thin_even_images_keep_opaque_corners_after_auto_trim() {
        for (w, h, ratio) in [(2, 5, 0.01), (5, 2, 100.0), (2, 300, 2.0 / 300.0), (300, 2, 150.0)] {
            let img = RgbaImage::from_pixel(w, h, Rgba([11, 77, 143, 255]));
            for angle in [-45.0, -15.0, -1.0, 1.0, 15.0, 30.0, 45.0] {
                for ratio in [None, Some(ratio)] {
                    let r = bounds(w, h, angle, ratio);
                    assert!(!r.is_empty());
                    assert!(render(&img, r, angle).pixels().all(|p| p[3] == 255), "{w} {h} {angle} {r:?}");
                }
            }
        }
    }

    #[test]
    fn clockwise_preview_and_sampling_use_the_same_pixel_center() {
        let img = RgbaImage::from_fn(101, 81, |x, y| Rgba([x as u8, y as u8, 88, 255]));
        let full = IRect::full(101, 81);
        assert_eq!(render(&img, full, 0.0), img);
        let tilted = render(&img, full, 10.0);
        assert_eq!(tilted[(0, 0)][3], 0);
        assert_eq!(tilted[(50, 40)], img[(50, 40)]);
        assert_eq!(tilted[(80, 40)], Rgba([80, 35, 88, 255]));
        let r = IRect::new(15, 25, 78, 64);
        assert_eq!(render(&img, r, 10.0), super::super::ops::extract(&tilted, r));
    }
}
