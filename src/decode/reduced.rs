//! 超出完整解码预算时，用户手动请求的只读概览。永远不作为 Decoded 返回。
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use image::{ImageFormat, RgbaImage, metadata::Orientation};

use super::{Error, Kind, thumbnail};

const SIDE: u32 = 2048;
const SOURCE: u64 = 128 << 20;

/// 直接检查解码线程已经读到的文件头，错误页无需再次读盘。
fn preview_kind(data: &[u8]) -> Option<Kind> {
    if data.len() as u64 > SOURCE {
        return None;
    }
    match super::sniff::sniff(data, "") {
        kind @ Kind::Raster(ImageFormat::Png) if !crate::save::is_apng(data) => Some(kind),
        #[cfg(windows)]
        kind @ Kind::Raster(ImageFormat::Jpeg) if crate::save::baseline_jpeg(data) => Some(kind),
        _ => None,
    }
}

pub(super) fn supports(data: &[u8], w: u32, h: u32) -> bool {
    super::check_size(w, h).is_ok() && preview_kind(data).is_some()
}

pub fn read(path: &Path, cancelled: &AtomicBool) -> Result<RgbaImage, Error> {
    let data = thumbnail::read_source(path, SOURCE)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(Error::Unsupported);
    }
    match preview_kind(&data) {
        Some(Kind::Raster(ImageFormat::Png)) => png_preview(&data, cancelled, SIDE),
        #[cfg(windows)]
        Some(kind @ Kind::Raster(ImageFormat::Jpeg)) => {
            let opts = super::Options::default();
            let image = super::wic::thumbnail(&data, kind, [SIDE; 2], &opts)?;
            let orientation = crate::save::jpeg_orientation(&data).and_then(Orientation::from_exif).unwrap_or(Orientation::NoTransforms);
            let (w, h) = image.dimensions();
            Ok(super::raster::orient(image.into_raw(), w, h, orientation))
        }
        _ => Err(Error::Unsupported),
    }
}

fn png_preview(data: &[u8], cancelled: &AtomicBool, side: u32) -> Result<RgbaImage, Error> {
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(data), png::Limits { bytes: 32 << 20 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let corrupt = |e: png::DecodingError| Error::Corrupt(e.to_string());
    let mut reader = decoder.read_info().map_err(corrupt)?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    super::check_size(w, h)?;
    if info.animation_control.is_some() {
        return Err(Error::Unsupported);
    }
    let orientation = info.exif_metadata.as_deref().and_then(Orientation::from_exif_chunk).unwrap_or(Orientation::NoTransforms);
    let (tw, th) = thumbnail::fit_size(w, h, [side; 2]);
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight || color == png::ColorType::Indexed {
        return Err(Error::Unsupported);
    }
    let channels = color.samples();
    let mut result = RgbaImage::new(tw, th);
    // 逐行解压，只取各目标像素中心的样本。保留解码器行缓冲和最多 2048² 的输出。
    let sample = |index: u32, source: u32, dest: u32| (2 * index + 1) * source / (2 * dest);
    // Adam7 七轮扫描各自的起点和步长 (x0, y0, dx, dy)。每轮只取落在该网格上的目标像素。
    const ADAM7: &[(u32, u32, u32, u32)] = &[(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
    let passes = if info.interlaced { ADAM7 } else { &[(0, 0, 1, 1)] };
    for &(x0, y0, dx, dy) in passes {
        if x0 >= w {
            continue;
        }
        let columns: Vec<_> = (0..tw).filter_map(|x| {
            let offset = sample(x, w, tw).checked_sub(x0)?;
            offset.is_multiple_of(dx).then_some((x, (offset / dx) as usize * channels))
        }).collect();
        let mut next = 0;
        for y in (y0..h).step_by(dy as usize) {
            if cancelled.load(Ordering::Relaxed) {
                return Err(Error::Unsupported);
            }
            let row = reader.next_row().map_err(corrupt)?.ok_or_else(|| Error::Corrupt("missing PNG row".into()))?;
            while next < th && sample(next, h, th) < y {
                next += 1;
            }
            if next >= th || sample(next, h, th) != y {
                continue;
            }
            for &(x, start) in &columns {
                let pixel = match row.data().get(start..start + channels) {
                    Some(&[l]) => [l, l, l, 255],
                    Some(&[l, a]) => [l, l, l, a],
                    Some(&[r, g, b]) => [r, g, b, 255],
                    Some(&[r, g, b, a]) => [r, g, b, a],
                    _ => return Err(Error::Corrupt("short PNG row".into())),
                };
                result.put_pixel(x, next, image::Rgba(pixel));
            }
        }
    }
    reader.finish().map_err(corrupt)?;
    Ok(super::raster::orient(result.into_raw(), tw, th, orientation))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_preview_reads_centers_and_preserves_alpha_without_full_decode() {
        let image = RgbaImage::from_fn(9, 6, |x, y| image::Rgba([x as u8, y as u8, 3, (x * y) as u8]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let data = bytes.into_inner();
        let cancelled = AtomicBool::new(false);
        let preview = png_preview(&data, &cancelled, 3).unwrap();
        assert_eq!(preview.dimensions(), (3, 2));
        for (x, y, pixel) in preview.enumerate_pixels() {
            assert_eq!(pixel, image.get_pixel(x * 3 + 1, y * 3 + 1));
        }
        assert!(png_preview(&data[..data.len() / 2], &cancelled, 3).is_err());
        cancelled.store(true, Ordering::Relaxed);
        assert!(png_preview(&data, &cancelled, 3).is_err());
        assert!(!supports(&data, 65536, 10));
        assert!(!supports(&data, 50000, 50000));
        assert!(supports(&data, 24192, 32256));
        assert!(!supports(include_bytes!("../../tests/fixtures/animation.png"), 24192, 32256));
        assert!(!supports(b"BM", 24192, 32256));
    }

    #[test]
    fn adam7_preview_samples_the_same_centers_as_noninterlaced_png() {
        // 9 × 7 灰度，像素值依次为 0..63，覆盖全部七轮和不完整的末行末列。
        let data = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 9,
            0, 0, 0, 7, 8, 0, 0, 0, 1, 136, 247, 8, 42, 0, 0, 0, 84, 73, 68, 65,
            84, 120, 156, 5, 193, 135, 2, 66, 0, 0, 5, 192, 103, 203, 74, 86, 217, 81, 89, 89,
            69, 217, 254, 255, 179, 220, 1, 60, 104, 60, 179, 18, 36, 139, 164, 128, 102, 88, 55, 7,
            255, 113, 94, 119, 16, 20, 195, 65, 55, 175, 54, 94, 105, 254, 198, 48, 45, 27, 78, 130,
            40, 201, 202, 89, 189, 192, 245, 252, 32, 188, 71, 241, 3, 85, 221, 180, 159, 111, 215, 255,
            14, 249, 180, 7, 162, 144, 50, 42, 142, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
            130,
        ];
        let image = image::load_from_memory(&data).unwrap().to_rgba8();
        let mut plain = Cursor::new(Vec::new());
        image.write_to(&mut plain, ImageFormat::Png).unwrap();
        let stop = AtomicBool::new(false);
        for side in 1..=9 {
            assert_eq!(png_preview(&data, &stop, side).unwrap(), png_preview(plain.get_ref(), &stop, side).unwrap());
        }
        assert!(png_preview(&data[..100], &stop, 5).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn jpeg_preview_excludes_progressive_and_separate_scans() {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbImage::new(16, 16).write_to(&mut bytes, ImageFormat::Jpeg).unwrap();
        let mut data = bytes.into_inner();
        assert!(supports(&data, 24192, 32256));
        let frame = data.windows(2).position(|m| m == [0xff, 0xc0]).unwrap();
        data[frame + 1] = 0xc2;
        assert!(!supports(&data, 24192, 32256));
        data[frame + 1] = 0xc0;
        let scan = data.windows(2).position(|m| m == [0xff, 0xda]).unwrap();
        data[scan + 4] = 1;
        assert!(!supports(&data, 24192, 32256));
        assert!(!crate::save::baseline_jpeg(&data[..scan]));
    }
}
