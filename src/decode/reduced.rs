//! 超出完整解码预算时，用户手动请求的只读概览。永远不作为 Decoded 返回。
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use image::{ImageFormat, RgbaImage, metadata::Orientation};

use super::{Error, Kind, thumbnail};

const SIDE: u32 = 2048;
const SOURCE: u64 = 128 << 20;

pub fn supports(path: &Path, w: u32, h: u32) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    super::check_size(w, h).is_ok() && (ext == "png" || cfg!(windows) && matches!(ext.as_str(), "jpeg" | "jpg" | "jpe"))
}

pub fn read(path: &Path, cancelled: &AtomicBool) -> Result<RgbaImage, Error> {
    let data = thumbnail::read_source(path, SOURCE)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(Error::Unsupported);
    }
    match super::sniff::sniff(&data, "") {
        Kind::Raster(ImageFormat::Png) => png_preview(&data, cancelled, SIDE),
        #[cfg(windows)]
        kind @ Kind::Raster(ImageFormat::Jpeg) if crate::save::baseline_jpeg(&data) => {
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
    if info.interlaced || info.animation_control.is_some() {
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
    let mut next = 0;
    for y in 0..h {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Unsupported);
        }
        let row = reader.next_row().map_err(corrupt)?.ok_or_else(|| Error::Corrupt("missing PNG row".into()))?;
        if next >= th || y != sample(next, h, th) {
            continue;
        }
        for x in 0..tw {
            let start = sample(x, w, tw) as usize * channels;
            let pixel = match row.data()[start..start + channels] {
                [l] => [l, l, l, 255],
                [l, a] => [l, l, l, a],
                [r, g, b] => [r, g, b, 255],
                [r, g, b, a] => [r, g, b, a],
                _ => return Err(Error::Unsupported),
            };
            result.put_pixel(x, next, image::Rgba(pixel));
        }
        next += 1;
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
        assert!(!supports(Path::new("a.png"), 65536, 10));
        assert!(!supports(Path::new("a.png"), 50000, 50000));
        assert!(supports(Path::new("a.PNG"), 24192, 32256));
    }

    #[cfg(windows)]
    #[test]
    fn jpeg_preview_excludes_progressive_and_separate_scans() {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbImage::new(16, 16).write_to(&mut bytes, ImageFormat::Jpeg).unwrap();
        let mut data = bytes.into_inner();
        assert!(crate::save::baseline_jpeg(&data));
        let frame = data.windows(2).position(|m| m == [0xff, 0xc0]).unwrap();
        data[frame + 1] = 0xc2;
        assert!(!crate::save::baseline_jpeg(&data));
        data[frame + 1] = 0xc0;
        let scan = data.windows(2).position(|m| m == [0xff, 0xda]).unwrap();
        data[scan + 4] = 1;
        assert!(!crate::save::baseline_jpeg(&data));
        assert!(!crate::save::baseline_jpeg(&data[..scan]));
    }
}
