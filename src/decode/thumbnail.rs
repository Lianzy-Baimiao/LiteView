//! Folder-strip thumbnails: bounded, first-frame-only decoding, without a viewing cache or pyramid.

use std::io::{Cursor, Read};
use std::path::Path;

use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, RgbaImage};

use super::{Error, Kind, Options, img_error};

const MAX_SOURCE: u64 = 64 << 20;
const MAX_WORKING: u64 = 256 << 20;
const MAX_SIDE: u32 = 512;

fn options() -> Options {
    Options { max_source: MAX_SOURCE, max_alloc: MAX_WORKING, anim_cache: 0, pyramid: false }
}

/// Decode a static thumbnail. Bounds are physical pixels; neither side may exceed 512.
/// These are source/known-buffer budgets, not a hard process-memory limit for system codecs.
pub fn decode_file(path: &Path, bounds: [u32; 2]) -> Result<RgbaImage, Error> {
    validate_bounds(bounds)?;
    let opts = options();
    let data = read_source(path, opts.max_source)?;
    let ext = path.extension().map(|s| s.to_string_lossy()).unwrap_or_default();
    decode_bytes(&data, &ext, bounds, &opts)
}

pub(super) fn read_source(path: &Path, limit: u64) -> Result<Vec<u8>, Error> {
    let file = std::fs::File::open(path).map_err(super::io_error)?;
    let size = file.metadata().map_err(super::io_error)?.len();
    if size > limit {
        return Err(Error::TooLarge { width: 0, height: 0 });
    }
    let mut data = Vec::new();
    data.try_reserve_exact(size as usize).map_err(|_| Error::TooLarge { width: 0, height: 0 })?;
    file.take(limit + 1).read_to_end(&mut data).map_err(super::io_error)?;
    if data.len() as u64 > limit {
        return Err(Error::TooLarge { width: 0, height: 0 });
    }
    Ok(data)
}

fn validate_bounds(bounds: [u32; 2]) -> Result<(), Error> {
    if bounds.contains(&0) || bounds.iter().any(|&v| v > MAX_SIDE) {
        return Err(Error::TooLarge { width: bounds[0], height: bounds[1] });
    }
    Ok(())
}

/// Fits without upscaling; use swapped bounds before a quarter-turn orientation.
pub(super) fn fit_size(w: u32, h: u32, bounds: [u32; 2]) -> (u32, u32) {
    let scale = (f64::from(bounds[0]) / f64::from(w)).min(f64::from(bounds[1]) / f64::from(h)).min(1.0);
    ((f64::from(w) * scale).round().max(1.0) as u32, (f64::from(h) * scale).round().max(1.0) as u32)
}

fn raw_bounds(bounds: [u32; 2], orientation: Orientation) -> [u32; 2] {
    if orientation.to_exif() >= 5 { [bounds[1], bounds[0]] } else { bounds }
}

fn orient(image: RgbaImage, orientation: Orientation) -> RgbaImage {
    let mut image = DynamicImage::ImageRgba8(image);
    image.apply_orientation(orientation);
    image.into_rgba8()
}

fn decoder_orientation(decoder: &mut impl ImageDecoder) -> Orientation {
    match decoder.orientation() {
        Ok(Orientation::NoTransforms) | Err(_) => decoder.exif_metadata().ok().flatten()
            .as_deref().and_then(Orientation::from_exif_chunk).unwrap_or(Orientation::NoTransforms),
        Ok(orientation) => orientation,
    }
}

fn shrink(image: RgbaImage, bounds: [u32; 2], orientation: Orientation) -> RgbaImage {
    let (w, h) = fit_size(image.width(), image.height(), raw_bounds(bounds, orientation));
    let image = if image.dimensions() == (w, h) {
        image
    } else {
        // Existing resampler filters premultiplied colors and returns straight RGBA here.
        // It processes bands, avoiding a second full-size image for the resize.
        let pixels = crate::editor::resample::resize(&image, w, h, crate::editor::resample::Filter::CatmullRom, false);
        RgbaImage::from_raw(w, h, pixels).expect("thumbnail dimensions")
    };
    orient(image, orientation)
}

fn decode_bytes(data: &[u8], ext: &str, bounds: [u32; 2], opts: &Options) -> Result<RgbaImage, Error> {
    validate_bounds(bounds)?;
    if data.len() as u64 > opts.max_source {
        return Err(Error::TooLarge { width: 0, height: 0 });
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode_kind(data, super::sniff::sniff(data, ext), bounds, opts)))
        .unwrap_or_else(|_| Err(Error::Corrupt("thumbnail decoder panicked".into())))
}

fn decode_kind(data: &[u8], kind: Kind, bounds: [u32; 2], opts: &Options) -> Result<RgbaImage, Error> {
    match kind {
        #[cfg(windows)]
        Kind::Raster(ImageFormat::Jpeg) => {
            // Read only orientation metadata, never the embedded (possibly stale) thumbnail.
            let orientation = exif::Reader::new().read_from_container(&mut Cursor::new(data)).ok()
                .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
                .and_then(|v| u8::try_from(v).ok()).and_then(Orientation::from_exif).unwrap_or(Orientation::NoTransforms);
            match super::wic::thumbnail(data, kind, raw_bounds(bounds, orientation), opts) {
                Ok(image) => Ok(orient(image, orientation)),
                // A budget rejection must not be bypassed through a different decoder.
                Err(e @ Error::TooLarge { .. }) => Err(e),
                Err(_) => raster(data, ImageFormat::Jpeg, bounds, opts),
            }
        }
        Kind::Raster(format) => raster(data, format, bounds, opts),
        Kind::Svg => svg(data, bounds, opts),
        #[cfg(windows)]
        Kind::Heif | Kind::Avif => {
            // The system HEIF codec applies container irot/imir. Do not apply EXIF again.
            super::wic::thumbnail(data, kind, bounds, opts)
        }
        // The main viewer still opens these. Thumbnails never start its expensive animation,
        // full RAW/PSD/JXL or video decode as a fallback.
        _ => Err(Error::Unsupported),
    }
}

fn first_frame(mut frames: image::Frames<'_>, bounds: [u32; 2], orientation: Orientation) -> Result<RgbaImage, Error> {
    let image = frames.next().ok_or_else(|| Error::Corrupt("no frames".into()))?.map_err(img_error)?.into_buffer();
    Ok(shrink(image, bounds, orientation))
}

fn raster(data: &[u8], format: ImageFormat, bounds: [u32; 2], opts: &Options) -> Result<RgbaImage, Error> {
    match format {
        ImageFormat::Gif => {
            let (_, _, frames) = super::anim::gif_frames(data, opts)?;
            return first_frame(frames, bounds, Orientation::NoTransforms);
        }
        ImageFormat::Png => {
            let mut d = image::codecs::png::PngDecoder::with_limits(Cursor::new(data), opts.image_limits()).map_err(img_error)?;
            if d.is_apng().map_err(img_error)? {
                let (w, h) = d.dimensions();
                opts.check_working(w, h, 20)?;
                let orientation = decoder_orientation(&mut d);
                return first_frame(d.apng().map_err(img_error)?.into_frames(), bounds, orientation);
            }
        }
        ImageFormat::WebP => {
            let mut d = image::codecs::webp::WebPDecoder::new(Cursor::new(data)).map_err(img_error)?;
            if d.has_animation() {
                let (w, h) = d.dimensions();
                opts.check_working(w, h, 20)?;
                d.set_limits(opts.image_limits()).map_err(img_error)?;
                let orientation = decoder_orientation(&mut d);
                return first_frame(d.into_frames(), bounds, orientation);
            }
        }
        // These need the viewer's tone-mapping/specialized conversion, not a generic RGBA cast.
        ImageFormat::Hdr | ImageFormat::OpenExr | ImageFormat::Avif => return Err(Error::Unsupported),
        _ => {}
    }
    let mut decoder = super::raster::reader(data, format, opts).into_decoder().map_err(img_error)?;
    let (w, h) = decoder.dimensions();
    // Source pixels and RGBA conversion can coexist. Rotate only the small output.
    opts.check_working(w, h, u64::from(decoder.color_type().bytes_per_pixel()) + 4)?;
    let orientation = decoder_orientation(&mut decoder);
    let image = DynamicImage::from_decoder(decoder).map_err(img_error)?.into_rgba8();
    Ok(shrink(image, bounds, orientation))
}

fn svg(data: &[u8], bounds: [u32; 2], opts: &Options) -> Result<RgbaImage, Error> {
    use std::sync::atomic::{AtomicBool, Ordering};
    // Embedded raster images can expand far beyond the target; external images can read other
    // files. Reject those SVGs for the strip instead of invoking unbudgeted image resolvers.
    if data.len() > 2 << 20 {
        return Err(Error::TooLarge { width: 0, height: 0 });
    }
    let has_image = AtomicBool::new(false);
    let mut opt = resvg::usvg::Options {
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| { has_image.store(true, Ordering::Relaxed); None }),
            resolve_string: Box::new(|_, _| { has_image.store(true, Ordering::Relaxed); None }),
        },
        ..Default::default()
    };
    if data.windows(5).any(|w| w == b"<text") {
        opt.fontdb = super::extra::fontdb();
    }
    let tree = resvg::usvg::Tree::from_data(data, &opt).map_err(|e| Error::Corrupt(e.to_string()))?;
    if has_image.load(Ordering::Relaxed) {
        return Err(Error::Unsupported);
    }
    let size = tree.size();
    let scale = (bounds[0] as f32 / size.width()).min(bounds[1] as f32 / size.height());
    let (w, h) = ((size.width() * scale).round().max(1.0) as u32, (size.height() * scale).round().max(1.0) as u32);
    opts.check_working(w, h, 16)?;
    let mut pix = resvg::tiny_skia::Pixmap::new(w, h).ok_or(Error::TooLarge { width: w, height: h })?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    let mut image = RgbaImage::new(w, h);
    for (out, pixel) in image.pixels_mut().zip(pix.pixels()) {
        let p = pixel.demultiply();
        out.0 = [p.red(), p.green(), p.blue(), p.alpha()];
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, Rgba};

    fn png(image: &RgbaImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8).unwrap();
        bytes
    }

    #[test]
    fn rgb_png_icons_use_the_same_largest_entry_in_the_viewer_and_strip() {
        let mut ico = vec![0, 0, 1, 0, 2, 0];
        let mut payload = Vec::new();
        for (size, rgb) in [(16, [13, 77, 35]), (256, [39, 55, 192])] {
            let image = image::RgbImage::from_pixel(size, size, image::Rgb(rgb));
            let start = payload.len();
            image::codecs::png::PngEncoder::new(&mut payload).write_image(image.as_raw(), size, size, image::ExtendedColorType::Rgb8).unwrap();
            ico.extend_from_slice(&[size as u8, size as u8, 0, 0, 1, 0, 24, 0]);
            ico.extend_from_slice(&((payload.len() - start) as u32).to_le_bytes());
            ico.extend_from_slice(&(38 + start as u32).to_le_bytes());
        }
        ico.extend(payload);
        let decoded = crate::decode::decode_bytes(&ico, "ico", &options()).unwrap();
        assert_eq!(decoded.info.format, "ICO");
        assert_eq!(decoded.first_image().dimensions(), (256, 256));
        let thumb = decode_bytes(&ico, "ico", [48, 48], &options()).unwrap();
        for img in [decoded.first_image().as_ref(), &thumb] {
            assert!(img.pixels().all(|p| p.0 == [39, 55, 192, 255]));
        }
        let tiny = Options { max_alloc: 1024, ..options() };
        assert!(matches!(decode_bytes(&ico, "ico", [48, 48], &tiny), Err(Error::TooLarge { .. })));
        ico[22] = 128;
        assert!(decode_bytes(&ico, "ico", [48, 48], &options()).is_err());
    }

    #[test]
    fn fits_bounds_and_filters_transparency_without_color_bleeding() {
        let image = RgbaImage::from_fn(40, 20, |x, _| if x < 20 { Rgba([255, 0, 0, 0]) } else { Rgba([0, 0, 255, 255]) });
        let small = decode_bytes(&png(&image), "jpg", [1, 1], &options()).unwrap();
        assert_eq!(small.dimensions(), (1, 1));
        let p = small.get_pixel(0, 0).0;
        assert!(p[0] < 5 && p[2] > 250 && (120..=135).contains(&p[3]), "{p:?}");
        assert_eq!(decode_bytes(&png(&image), "", [17, 17], &options()).unwrap().dimensions(), (17, 9));
        assert_eq!(decode_bytes(&png(&image), "", [100, 100], &options()).unwrap(), image);
    }

    #[test]
    fn jpeg_all_exif_orientations_apply_once_and_fit_the_display_bounds() {
        let source = image::RgbImage::from_fn(40, 24, |x, y| image::Rgb([(x * 6) as u8, (y * 10) as u8, ((x * y) % 256) as u8]));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&source).unwrap();
        let base = decode_bytes(&jpeg, "jpg", [100, 100], &options()).unwrap();
        for value in 1..=8 {
            let data = crate::save::jpeg_set_orientation(&jpeg, value).unwrap();
            let expected = orient(base.clone(), Orientation::from_exif(value).unwrap());
            assert_eq!(decode_bytes(&data, "jpg", [100, 100], &options()).unwrap(), expected, "orientation {value}");
            let small = decode_bytes(&data, "jpg", [13, 7], &options()).unwrap();
            assert!(small.width() <= 13 && small.height() <= 7);
        }
    }

    #[test]
    fn png_exif_orientation_is_applied_after_thumbnail_sizing() {
        let source = RgbaImage::from_fn(12, 8, |x, y| Rgba([(x * 20) as u8, (y * 30) as u8, 40, 255]));
        let mut data = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut data);
        encoder.set_exif_metadata(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec()).unwrap();
        encoder.write_image(source.as_raw(), 12, 8, image::ExtendedColorType::Rgba8).unwrap();
        assert_eq!(decode_bytes(&data, "png", [20, 20], &options()).unwrap(), orient(source, Orientation::Rotate90));
        assert_eq!(decode_bytes(&data, "png", [8, 6], &options()).unwrap().dimensions(), (4, 6));
    }

    #[test]
    fn animations_return_the_composited_first_frame_only() {
        for (data, ext) in [
            (&include_bytes!("../../tests/fixtures/animation.png")[..], "png"),
            (&include_bytes!("../../tests/fixtures/animation.webp")[..], "webp"),
        ] {
            let full = super::super::decode_bytes(data, ext, &Options { pyramid: false, ..options() }).unwrap();
            let expected = shrink(full.first_image().as_ref().clone(), [64, 64], Orientation::NoTransforms);
            assert_eq!(decode_bytes(data, ext, [64, 64], &options()).unwrap(), expected);
        }
        let mut gif = Vec::new();
        {
            let mut encoder = gif::Encoder::new(&mut gif, 2, 1, &[255, 0, 0, 0, 0, 255]).unwrap();
            encoder.write_frame(&gif::Frame { width: 2, height: 1, buffer: vec![0, 0].into(), ..Default::default() }).unwrap();
        }
        // Replace the trailer with a malformed second frame: the first image is still usable.
        gif.pop();
        gif.extend_from_slice(&[0x2c, 0, 0]);
        let first = decode_bytes(&gif, "gif", [10, 10], &options()).unwrap();
        assert_eq!(first, RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255])));
    }

    #[test]
    fn svg_renders_at_thumbnail_size_and_rejects_unbounded_embedded_images() {
        let data = br#"<svg xmlns="http://www.w3.org/2000/svg" width="6000" height="4000"><rect width="6000" height="4000" fill="red" fill-opacity="0.5"/></svg>"#;
        let image = decode_bytes(data, "svg", [90, 60], &options()).unwrap();
        assert_eq!(image.dimensions(), (90, 60));
        assert_eq!(image.get_pixel(45, 30).0, [255, 0, 0, 128]);
        let embedded = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image width="10" height="10" href="file-that-must-not-be-read.png"/></svg>"#;
        assert!(matches!(decode_bytes(embedded, "svg", [10, 10], &options()), Err(Error::Unsupported)));
    }

    #[test]
    fn budgets_apply_to_source_pixels_and_output_without_a_full_decode_fallback() {
        let data = png(&RgbaImage::from_pixel(8, 6, Rgba([1, 2, 3, 255])));
        for opts in [Options { max_source: 8, ..options() }, Options { max_alloc: 16, ..options() }] {
            assert!(matches!(decode_bytes(&data, "png", [8, 6], &opts), Err(Error::TooLarge { .. })));
        }
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&image::RgbImage::new(8, 6)).unwrap();
        assert!(matches!(decode_bytes(&jpeg, "jpeg", [8, 6], &Options { max_alloc: 16, ..options() }), Err(Error::TooLarge { .. })));
        for bounds in [[0, 10], [10, 0], [513, 10], [10, u32::MAX]] {
            assert!(matches!(decode_bytes(&data, "png", bounds, &options()), Err(Error::TooLarge { .. })));
        }
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/poster.png");
        assert!(matches!(read_source(&path, 8), Err(Error::TooLarge { .. })));
        assert!(decode_file(&path, [64, 64]).is_ok());
        assert!(matches!(decode_bytes(include_bytes!("../../tests/fixtures/animation.jxl"), "jxl", [64, 64], &options()), Err(Error::Unsupported)));
    }

    #[cfg(windows)]
    #[test]
    fn heic_container_rotation_is_not_applied_twice() {
        let data = include_bytes!("../../tests/fixtures/rotated.heic");
        // HEIF/HEVC is an optional system dependency. Probe it through the existing full-image
        // decoder: once that succeeds, every thumbnail error must fail this regression.
        if let Err(error) = super::super::decode_bytes(data, "heic", &Options { pyramid: false, ..options() }) {
            eprintln!("skipped: system HEIC baseline decode unavailable: {error:?}");
            return;
        }
        let image = decode_bytes(data, "heic", [100, 150], &options()).expect("HEIC thumbnail after successful system decode");
        assert_eq!(image.dimensions(), (100, 150));
        let red = image.get_pixel(85, 15).0;
        let blue = image.get_pixel(85, 135).0;
        assert!(red[0] > 180 && red[2] < 40, "{red:?}");
        assert!(blue[2] > 180 && blue[0] < 40, "{blue:?}");
    }
}
