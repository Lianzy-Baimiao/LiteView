//! 动图：GIF、APNG、动态 WebP。交给播放器的每一帧已经合成好（处置方式、局部帧、透明色）。
//! 帧延时 ≤ 10 ms 按 100 ms（与主流浏览器一致）；超出缓存的帧保留时间线与源数据，按需解码。

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::LoopCount;
use image::{AnimationDecoder, ImageDecoder, ImageFormat};

use super::{Content, Decoded, Error, Frame, Info, Options, img_error};

/// 不是动图时返回 None（交给静态图解码）
pub fn decode(data: &[u8], format: ImageFormat, opts: &Options) -> Option<Result<Decoded, Error>> {
    let cur = || Cursor::new(data);
    match format {
        ImageFormat::Gif => Some(gif(data, opts)),
        ImageFormat::Png => {
            let d = match PngDecoder::with_limits(cur(), opts.image_limits()) {
                Ok(d) => d,
                Err(e) => return Some(Err(img_error(e))),
            };
            if !d.is_apng().unwrap_or(false) {
                return None;
            }
            let (w, h) = d.dimensions();
            if let Err(e) = opts.check_working(w, h, 20) {
                return Some(Err(e));
            }
            let apng = d.apng().ok()?;
            let plays = plays_of(apng.loop_count());
            Some(collect(apng.into_frames(), w, h, ImageFormat::Png, plays, opts, data))
        }
        ImageFormat::WebP => {
            let mut d = WebPDecoder::new(cur()).ok()?;
            if !d.has_animation() {
                return None;
            }
            let (w, h) = d.dimensions();
            if let Err(e) = opts.check_working(w, h, 20).and_then(|_| d.set_limits(opts.image_limits()).map_err(img_error)) {
                return Some(Err(e));
            }
            let plays = plays_of(d.loop_count());
            Some(collect(d.into_frames(), w, h, ImageFormat::WebP, plays, opts, data))
        }
        _ => None,
    }
}

fn gif(data: &[u8], opts: &Options) -> Result<Decoded, Error> {
    let (w, h, frames) = gif_frames(data, opts)?;
    collect(frames, w, h, ImageFormat::Gif, gif_plays(data), opts, data)
}

/// gif 0.14.2 的逐行解码会把部分合法交错帧误报为截断。一次读完整帧的调色板索引，
/// 再按 GIF 的四遍扫描顺序写入画布。查看、按需播放和缩略图共用同一条路径。
pub(super) fn gif_frames<'a>(data: &'a [u8], opts: &Options) -> Result<(u32, u32, image::Frames<'a>), Error> {
    let mut reader = gif::Decoder::new(data).map_err(|e| Error::Corrupt(e.to_string()))?;
    let (w, h) = (u32::from(reader.width()), u32::from(reader.height()));
    let working = opts.check_working(w, h, 20)?;
    // 部分 GIF 的帧比逻辑画布稍大。按画布裁切显示；从工作预算扣除两张 RGBA 画布后再限制索引缓冲。
    let max_indices = working - u64::from(w) * u64::from(h) * 8;
    let mut canvas = image::RgbaImage::new(w, h);
    let mut indices = Vec::new();
    let frames = std::iter::from_fn(move || {
        let frame = match reader.next_frame_info() {
            Ok(Some(frame)) => frame,
            Ok(None) => return None,
            Err(e) => return Some(Err(gif_error(e))),
        };
        let (left, top) = (u32::from(frame.left), u32::from(frame.top));
        let (width, height) = (u32::from(frame.width), u32::from(frame.height));
        let (interlaced, transparent, dispose) = (frame.interlaced, frame.transparent, frame.dispose);
        let delay = image::Delay::from_numer_denom_ms(u32::from(frame.delay) * 10, 1);
        let pixels = u64::from(width) * u64::from(height);
        if pixels == 0 || pixels > max_indices {
            return Some(Err(gif_error("invalid GIF frame dimensions")));
        }
        if pixels as usize > indices.len() {
            indices.reserve_exact(pixels as usize - indices.len());
        }
        indices.resize(pixels as usize, 0);
        match reader.fill_buffer(&mut indices) {
            Ok(true) => {}
            Ok(false) => return Some(Err(gif_error("truncated GIF frame"))),
            Err(e) => return Some(Err(gif_error(e))),
        }
        let palette = match reader.palette() {
            Ok(palette) => palette,
            Err(e) => return Some(Err(gif_error(e))),
        };
        let mut image = canvas.clone();
        let passes: &[(u32, usize)] = if interlaced { &[(0, 8), (4, 8), (2, 4), (1, 2)] } else { &[(0, 1)] };
        let rows = passes.iter().flat_map(|&(start, step)| (start..height).step_by(step));
        for (row, y) in indices.chunks_exact(width as usize).zip(rows) {
            let y = top + y;
            if y >= h { continue; }
            for (x, &index) in (left..w).zip(row) {
                if Some(index) != transparent {
                    let offset = usize::from(index) * 3;
                    if let Some(rgb) = palette.get(offset..offset + 3) {
                        image.put_pixel(x, y, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
                    }
                }
                match dispose {
                    gif::DisposalMethod::Any | gif::DisposalMethod::Keep => canvas.put_pixel(x, y, *image.get_pixel(x, y)),
                    gif::DisposalMethod::Background => canvas.put_pixel(x, y, image::Rgba([0; 4])),
                    gif::DisposalMethod::Previous => {}
                }
            }
        }
        Some(Ok(image::Frame::from_parts(image, 0, 0, delay)))
    });
    Ok((w, h, image::Frames::new(Box::new(frames))))
}

fn gif_error(error: impl ToString) -> image::ImageError {
    image::ImageError::Decoding(image::error::DecodingError::new(ImageFormat::Gif.into(), error.to_string()))
}

/// 从头逐帧解码（每帧已经合成好）；f 返回 false 时停下
pub fn each_frame(data: &[u8], format: ImageFormat, opts: &Options, mut f: impl FnMut(usize, image::RgbaImage) -> bool) -> Result<(), Error> {
    let cur = || Cursor::new(data);
    let frames = match format {
        ImageFormat::Gif => gif_frames(data, opts)?.2,
        ImageFormat::Png => {
            let d = PngDecoder::with_limits(cur(), opts.image_limits()).map_err(img_error)?;
            let (w, h) = d.dimensions();
            opts.check_working(w, h, 20)?;
            d.apng().map_err(img_error)?.into_frames()
        }
        ImageFormat::WebP => {
            let mut d = WebPDecoder::new(cur()).map_err(img_error)?;
            let (w, h) = d.dimensions();
            opts.check_working(w, h, 20)?;
            d.set_limits(opts.image_limits()).map_err(img_error)?;
            d.into_frames()
        }
        _ => return Err(Error::Unsupported),
    };
    for (i, fr) in frames.enumerate() {
        if !f(i, fr.map_err(img_error)?.into_buffer()) {
            break;
        }
    }
    Ok(())
}

fn collect(frames: image::Frames<'_>, w: u32, h: u32, format: ImageFormat, plays: Option<u32>, opts: &Options, data: &[u8]) -> Result<Decoded, Error> {
    let working = opts.check_working(w, h, 20)?;
    let cache = opts.anim_cache.min((opts.max_alloc - working) as usize);
    let mut out: Vec<Frame> = Vec::new();
    // 帧已合成为完整画布。达到预算就停，避免先解出一整帧再丢弃。
    let size = w as usize * h as usize * 4;
    let limit = (cache / size).max(1);
    for f in frames.take(limit) {
        let f = match f {
            Ok(f) => f,
            Err(e) if out.is_empty() => return Err(img_error(e)),
            // 后面的帧坏了：显示前面能解出来的
            Err(_) => break,
        };
        let delay = delay_of(f.delay());
        out.push(Frame { image: Arc::new(f.into_buffer()), delay });
    }
    let timeline = if out.len() == limit {
        super::timing::frame_delays(data, format).filter(|all| all.len() > out.len())
    } else {
        None
    };
    if out.is_empty() {
        return Err(Error::Corrupt("no frames".into()));
    }
    let name = match format {
        ImageFormat::Gif => "GIF",
        ImageFormat::Png => "APNG",
        _ => "WebP",
    };
    let info = Info { format: name, width: w, height: h, bits: 8, channels: 4, has_alpha: true, translucent: true, file_size: 0, jpeg_quality: None, exif: None, icc: None };
    let content = if out.len() == 1 && timeline.is_none() {
        let image = out.pop().expect("one frame").image;
        Content::Still { image, levels: Vec::new() }
    } else {
        let mut delays: Vec<_> = out.iter().map(|f| f.delay).collect();
        let source = timeline.map(|all| {
            delays.extend_from_slice(&all[out.len()..]);
            Arc::new(super::AnimSource { data: data.into(), format: super::AnimFormat::Raster(format), options: *opts })
        });
        Content::Animation { frames: out, delays, plays, source }
    };
    Ok(Decoded { info, content })
}

fn delay_of(d: image::Delay) -> Duration {
    let (n, den) = d.numer_denom_ms();
    let ms = if den == 0 { 0.0 } else { f64::from(n) / f64::from(den) };
    Duration::from_secs_f64(if ms <= 10.0 { 100.0 } else { ms } / 1000.0)
}

/// APNG / WebP：文件里写的就是总播放次数，0 = 无限
fn plays_of(l: LoopCount) -> Option<u32> {
    match l {
        LoopCount::Infinite => None,
        LoopCount::Finite(n) => Some(n.get()),
    }
}

/// GIF：NETSCAPE2.0 扩展里的循环次数 n 表示「再重复 n 次」，0 = 无限；没有这个扩展时只播一次
fn gif_plays(data: &[u8]) -> Option<u32> {
    let head = &data[..data.len().min(1 << 20)];
    for tag in [&b"NETSCAPE2.0"[..], b"ANIMEXTS1.0"] {
        if let Some(i) = head.windows(tag.len()).position(|w| w == tag) {
            let sub = &head[i + tag.len()..];
            if sub.len() >= 4 && sub[0] >= 3 && sub[1] == 1 {
                let n = u16::from_le_bytes([sub[2], sub[3]]);
                return if n == 0 { None } else { Some(u32::from(n) + 1) };
            }
        }
    }
    Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Rgba, RgbaImage};

    fn make_gif(repeat: Option<Repeat>, frames: usize, delay_ms: u32) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut buf);
            if let Some(r) = repeat {
                enc.set_repeat(r).unwrap();
            }
            for i in 0..frames {
                let img = RgbaImage::from_pixel(4, 3, Rgba([i as u8 * 60, 0, 0, 255]));
                let f = image::Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
                enc.encode_frame(f).unwrap();
            }
        }
        buf
    }

    #[test]
    fn loop_counts() {
        assert_eq!(gif_plays(&make_gif(Some(Repeat::Infinite), 2, 50)), None);
        assert_eq!(gif_plays(&make_gif(Some(Repeat::Finite(2)), 2, 50)), Some(3));
        assert_eq!(gif_plays(&make_gif(None, 2, 50)), Some(1));
    }

    #[test]
    fn frames_and_delay_clamp() {
        let data = make_gif(Some(Repeat::Infinite), 3, 0);
        let d = super::super::decode_bytes(&data, "gif", &Options::default()).unwrap();
        let Content::Animation { frames, plays, source, .. } = d.content else { panic!("not animated") };
        assert_eq!((frames.len(), plays, source.is_some()), (3, None, false));
        assert_eq!(frames[0].delay, Duration::from_millis(100));
        assert_eq!(frames[2].image.get_pixel(0, 0).0[0], 120);
    }

    #[test]
    fn single_frame_gif_is_still() {
        let d = super::super::decode_bytes(&make_gif(None, 1, 0), "gif", &Options::default()).unwrap();
        assert!(!d.is_animated());
    }

    #[test]
    fn gif_clips_frame_edges_to_the_logical_canvas() {
        let mut data = Vec::new();
        {
            let mut encoder = gif::Encoder::new(&mut data, 2, 2, &[255, 0, 0, 0, 0, 255]).unwrap();
            encoder.write_frame(&gif::Frame {
                width: 3, height: 2, buffer: vec![0, 1, 1, 1, 0, 0].into(), ..Default::default()
            }).unwrap();
        }
        let decoded = gif(&data, &Options::default()).unwrap();
        let red = Rgba([255, 0, 0, 255]);
        let blue = Rgba([0, 0, 255, 255]);
        assert_eq!(decoded.first_image().pixels().copied().collect::<Vec<_>>(), [red, blue, blue, red]);
    }

    #[test]
    fn interlaced_gif_decodes_complete_rows_and_composites_later_frames() {
        let mut data = Vec::new();
        {
            let mut palette = [0; 768];
            palette[765..].copy_from_slice(&[50, 209, 186]);
            palette[3] = 255;
            let mut encoder = gif::Encoder::new(&mut data, 513, 261, &palette).unwrap();
            encoder.write_frame(&gif::Frame {
                width: 513, height: 261, interlaced: true, buffer: vec![255; 513 * 261].into(), ..Default::default()
            }).unwrap();
            encoder.write_frame(&gif::Frame {
                top: 1, left: 3, width: 2, height: 5, interlaced: true, transparent: Some(0),
                buffer: vec![1, 0, 1, 1, 0, 1, 1, 0, 0, 0].into(), ..Default::default()
            }).unwrap();
        }
        let green = Rgba([50, 209, 186, 255]);
        let mut expected = RgbaImage::from_pixel(513, 261, green);
        for (x, y) in [(3, 1), (3, 5), (4, 5), (4, 3), (3, 2)] {
            expected.put_pixel(x, y, Rgba([255, 0, 0, 255]));
        }
        for anim_cache in [0, 4 << 20] {
            let decoded = gif(&data, &Options { anim_cache, ..Default::default() }).unwrap();
            assert!(decoded.first_image().pixels().all(|p| *p == green));
            assert_eq!(decoded.content.frame_count(), 2);
            assert_eq!(decoded.content.image_at(1).unwrap().as_ref(), &expected);
        }
    }

    #[test]
    fn cache_boundary_does_not_decode_an_extra_frame() {
        let opts = Options { anim_cache: 48, ..Default::default() };
        for count in [1, 3] {
            let data = make_gif(None, count, 40);
            let frames = image::Frames::new(Box::new((0..count).map(|i| {
                assert_eq!(i, 0, "only the first frame fits");
                Ok(image::Frame::new(RgbaImage::new(4, 3)))
            })));
            let decoded = collect(frames, 4, 3, ImageFormat::Gif, None, &opts, &data).unwrap();
            assert_eq!(decoded.is_animated(), count > 1);
            assert_eq!(decoded.content.frame_count(), count);
        }
    }

    #[test]
    fn cache_limit_keeps_full_timeline_and_stream_source() {
        let data = make_gif(Some(Repeat::Infinite), 5, 40);
        let opts = Options { anim_cache: 4 * 3 * 4 * 2, ..Options::default() };
        let d = super::super::decode_bytes(&data, "gif", &opts).unwrap();
        let Content::Animation { frames, delays, source, .. } = d.content else { panic!() };
        // 只缓存前 2 帧，但知道一共 5 帧、每帧多长，后面的边播边解
        assert_eq!((frames.len(), delays.len()), (2, 5));
        assert_eq!(frames[1].delay, Duration::from_millis(40));
        assert!(delays.iter().all(|d| *d == Duration::from_millis(40)));
        let src = source.expect("streaming source");
        let mut got = Vec::new();
        src.each_frame(|i, img| {
            got.push((i, img.get_pixel(0, 0).0[0]));
            true
        })
        .unwrap();
        assert_eq!(got, vec![(0, 0), (1, 60), (2, 120), (3, 180), (4, 240)]);
    }
}
