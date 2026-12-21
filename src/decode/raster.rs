//! 静态图：image crate 解码 → 按 EXIF 方向转正 → 8 位 RGBA；HDR / EXR 从线性转到 sRGB 显示。

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use rayon::prelude::*;

use super::{Content, Decoded, Error, Info, Options, format_name, img_error};

pub fn decode(data: &[u8], format: ImageFormat, opts: &Options) -> Result<Decoded, Error> {
    decode_while_active(data, format, opts, None)
}

/// 一些工具写出的 ICO 内嵌 RGB 或索引 PNG，image 的 ICO 解码器只接受 RGBA8。
/// 与它一样优先选高位深、再选大尺寸。校验目录和 PNG 尺寸后，复用有预算限制的 PNG 解码。
fn icon_png(data: &[u8]) -> Option<&[u8]> {
    if !data.starts_with(&[0, 0, 1, 0]) { return None; }
    let count = u16::from_le_bytes(data.get(4..6)?.try_into().ok()?) as usize;
    let end = 6 + count * 16;
    let side = |v: u8| if v == 0 { 256 } else { u32::from(v) };
    let entry = data.get(6..end)?.as_chunks::<16>().0.iter().max_by_key(|e| {
        (u16::from_le_bytes([e[6], e[7]]), side(e[0]) * side(e[1]))
    })?;
    let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
    let start = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
    if start < end { return None; }
    let png = data.get(start..start.checked_add(len)?)?;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.get(24..26)? == [8, 6] { return None; }
    let width = u32::from_be_bytes(png.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(png.get(20..24)?.try_into().ok()?);
    (width == side(entry[0]) && height == side(entry[1])).then_some(png)
}

pub(super) fn reader<'a>(data: &'a [u8], format: ImageFormat, opts: &Options) -> ImageReader<Cursor<&'a [u8]>> {
    let mut reader = if format == ImageFormat::Ico && let Some(png) = icon_png(data) {
        ImageReader::with_format(Cursor::new(png), ImageFormat::Png)
    } else {
        ImageReader::with_format(Cursor::new(data), format)
    };
    reader.limits(opts.image_limits());
    reader
}

pub(super) fn decode_while_active(data: &[u8], format: ImageFormat, opts: &Options, cancelled: Option<&AtomicBool>) -> Result<Decoded, Error> {
    if format == ImageFormat::Jpeg && crate::save::baseline_jpeg(data) {
        if let Some(decoded) = decode_jpeg(data, opts, cancelled)? {
            return Ok(decoded);
        }
        // 过期请求不再用兼容解码器重读一遍。调用方丢弃取消的结果。
        if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(Error::Unsupported);
        }
    }
    let mut decoder = reader(data, format, opts).into_decoder().map_err(img_error)?;
    let (w, h) = decoder.dimensions();
    // 按以前的路估（原始像素、转好方向的一份、RGBA 同时在内存里）：现在常见格式只要一份，这里估多了，
    // 但它只拦特别大的图，先不放宽
    opts.check_working(w, h, u64::from(decoder.color_type().bytes_per_pixel()) * 2 + 4)?;
    let exif = decoder.exif_metadata().ok().flatten();
    let icc = if format == ImageFormat::Tiff { super::tiff_meta::icc(data, opts)? } else { decoder.icc_profile().ok().flatten() };
    let orientation = match decoder.orientation() {
        Ok(Orientation::NoTransforms) | Err(_) => exif.as_deref().and_then(Orientation::from_exif_chunk).unwrap_or(Orientation::NoTransforms),
        Ok(o) => o,
    };
    let color = decoder.color_type();
    let rgba = if let Some(layout) = layout(color) {
        // 8 / 16 位灰度、RGB、RGBA（大多数 JPEG、PNG、TIFF）：直接解到最后的 RGBA 缓冲区开头，原地转成 8 位 RGBA，
        // 方向也原地转（转 90° 时原地转置）。以前原始像素、转好方向的和 RGBA 同时在内存里
        let n = w as usize * h as usize;
        let mut buf = vec![0u8; n * layout.bpp.max(4)];
        let pixels = &mut buf[..n * layout.bpp];
        if format != ImageFormat::Tiff || decoder.original_color_type() != color.into() || !read_tiff_pixels(data, pixels, opts) {
            decoder.read_image(pixels).map_err(img_error)?;
        }
        to_rgba(buf, w, h, layout, orientation)
    } else if matches!(format, ImageFormat::Hdr | ImageFormat::OpenExr) && matches!(color, image::ColorType::Rgb32F | image::ColorType::Rgba32F) {
        let stride = usize::from(color.bytes_per_pixel());
        let direct = if format == ImageFormat::OpenExr { read_exr_pixels(data, w, h, stride) } else { None };
        let buf = match direct {
            Some(buf) => buf,
            None => {
                let mut buf = vec![0; w as usize * h as usize * stride];
                decoder.read_image(&mut buf).map_err(img_error)?;
                buf
            }
        };
        tonemap(buf, w, h, stride, orientation)
    } else {
        let mut img = DynamicImage::from_decoder(decoder).map_err(img_error)?;
        img.apply_orientation(orientation);
        img.into_rgba8()
    };
    Ok(still(data, format, color, rgba, exif, icc))
}

fn still(data: &[u8], format: ImageFormat, color: image::ColorType, rgba: RgbaImage, exif: Option<Vec<u8>>, icc: Option<Vec<u8>>) -> Decoded {
    let channels = color.channel_count();
    Decoded {
        info: Info {
            format: format_name(format),
            width: rgba.width(),
            height: rgba.height(),
            bits: color.bits_per_pixel() / u16::from(channels.max(1)),
            channels,
            has_alpha: color.has_alpha(),
            translucent: color.has_alpha(),
            file_size: 0,
            jpeg_quality: (format == ImageFormat::Jpeg).then(|| super::jpeg_quality::estimate(data)).flatten(),
            exif: exif.map(Arc::new),
            icc: icc.map(Arc::new),
        },
        content: Content::Still { image: Arc::new(rgba), levels: Vec::new() },
    }
}

/// JPEG 熵解码器批量读取压缩数据，遇到标记字节时才用 fill_buf 检查流状态。
/// 在这个较少执行的分支检查取消，正常的批量读取保持原路径。
struct JpegSource<'a> {
    cursor: zune_core::bytestream::ZCursor<&'a [u8]>,
    cancelled: &'a AtomicBool,
}

impl std::io::Read for JpegSource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.cursor.read(buf)
    }
}

impl std::io::BufRead for JpegSource<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        self.cursor.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.cursor.consume(amount);
    }
}

impl std::io::Seek for JpegSource<'_> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.cursor.seek(pos)
    }
}

/// 与 image 使用同一个 JPEG 解码器，直接借用压缩数据，省去源文件副本及 RGB → RGBA 扩展。
/// 仅处理常见的基线 YCbCr。其它色彩空间和需要容错的文件由原适配器处理。
fn decode_jpeg(data: &[u8], opts: &Options, cancelled: Option<&AtomicBool>) -> Result<Option<Decoded>, Error> {
    let cursor = zune_core::bytestream::ZCursor::new(data);
    match cancelled {
        Some(flag) => decode_jpeg_from(data, opts, JpegSource { cursor, cancelled: flag }),
        None => decode_jpeg_from(data, opts, cursor),
    }
}

fn decode_jpeg_from(data: &[u8], opts: &Options, source: impl zune_core::bytestream::ZByteReaderTrait) -> Result<Option<Decoded>, Error> {
    use zune_core::{colorspace::ColorSpace, options::DecoderOptions};

    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(super::MAX_SIDE as usize)
        .set_max_height(super::MAX_SIDE as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(source, options);
    if decoder.decode_headers().is_err() || decoder.input_colorspace() != Some(ColorSpace::YCbCr) {
        return Ok(None);
    }
    let Some((w, h)) = decoder.dimensions() else { return Ok(None) };
    let (w, h) = (w as u32, h as u32);
    let color = image::ColorType::Rgb8;
    opts.check_working(w, h, u64::from(color.bytes_per_pixel()) * 2 + 4)?;
    let len = w as usize * h as usize * 4;
    if decoder.output_buffer_size() != Some(len) {
        return Ok(None);
    }
    let exif = decoder.exif().cloned();
    let icc = decoder.icc_profile();
    let orientation = exif.as_deref().and_then(Orientation::from_exif_chunk).unwrap_or(Orientation::NoTransforms);
    let mut pixels = vec![0; len];
    if decoder.decode_into(&mut pixels).is_err() {
        return Ok(None);
    }
    let rgba = orient(pixels, w, h, orientation);
    // 提前遇到结束标记时解码器可能留下一部分未写的行。
    if super::has_translucent_pixels(&rgba) {
        return Ok(None);
    }
    Ok(Some(still(data, ImageFormat::Jpeg, color, rgba, exif, icc)))
}

/// image 的 TIFF 适配器会先解出整张图再复制。单平面且无需色彩转换时直接写入目标。
/// 继续由 image 解析元数据、校验采样格式，分平面、CMYK、位打包和错误分类也走原路径。
fn read_tiff_pixels(data: &[u8], pixels: &mut [u8], opts: &Options) -> bool {
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = pixels.len();
    limits.intermediate_buffer_size = usize::try_from(opts.max_alloc).unwrap_or(usize::MAX).saturating_sub(pixels.len());
    limits.ifd_value_size = limits.intermediate_buffer_size;
    let Ok(decoder) = tiff::decoder::Decoder::new(Cursor::new(data)) else { return false };
    let mut decoder = decoder.with_limits(limits);
    let Ok(layout) = decoder.image_buffer_layout() else { return false };
    layout.planes == 1 && layout.complete_len == pixels.len() && decoder.read_image_bytes(pixels).is_ok()
}

/// 能在一个缓冲区里原地转成 8 位 RGBA 的像素格式
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    /// 每像素几个字节
    bpp: usize,
    /// 每个通道 16 位
    wide: bool,
    /// 通道数：1 灰度、2 灰度 + 透明、3 RGB、4 RGBA
    channels: usize,
}

fn layout(c: image::ColorType) -> Option<Layout> {
    use image::ColorType::{L8, L16, La8, La16, Rgb8, Rgb16, Rgba8, Rgba16};
    let wide = matches!(c, L16 | La16 | Rgb16 | Rgba16);
    matches!(c, L8 | La8 | Rgb8 | Rgba8 | L16 | La16 | Rgb16 | Rgba16).then(|| Layout { bpp: usize::from(c.bytes_per_pixel()), wide, channels: usize::from(c.channel_count()) })
}

/// JPEG XL 的交错样本沿用静态图转换。额外通道按原有显示规则只取前四个。
pub(super) fn from_interleaved(mut buf: Vec<u8>, w: u32, h: u32, channels: usize) -> RgbaImage {
    if channels > 4 {
        convert_batches(&mut buf, w as usize * h as usize, channels, |p| [p[0], p[1], p[2], p[3]]);
        buf.truncate(w as usize * h as usize * 4);
        buf.shrink_to_fit();
        return RgbaImage::from_raw(w, h, buf).expect("buffer size");
    }
    let layout = Layout { bpp: channels, wide: false, channels };
    to_rgba(buf, w, h, layout, Orientation::NoTransforms)
}

/// buf 开头是解码器给的 w × h 像素（layout），转成 8 位 RGBA 并按 EXIF 方向转正，都在这一个缓冲区里
fn to_rgba(mut buf: Vec<u8>, w: u32, h: u32, layout: Layout, o: Orientation) -> RgbaImage {
    let n = w as usize * h as usize;
    convert_in_place(&mut buf, n, layout);
    if buf.len() > n * 4 {
        // 16 位 RGB / RGBA 转完变短了：放掉后面那段
        buf.truncate(n * 4);
        buf.shrink_to_fit();
    }
    orient(buf, w, h, o)
}

/// 原地转成 8 位 RGBA：变长的（灰度、RGB、16 位灰度）从后往前，变短的（16 位 RGB / RGBA）从前往后，写的位置总不在还没读的前面。
/// 16 位转 8 位与 image 的 `into_rgba8` 一样四舍五入：(c + 128) / 257
fn convert_in_place(buf: &mut [u8], n: usize, l: Layout) {
    /// 一个像素里第 k 个 16 位通道转成 8 位
    fn s16(p: &[u8], k: usize) -> u8 {
        ((u32::from(u16::from_ne_bytes([p[k * 2], p[k * 2 + 1]])) + 128) / 257) as u8
    }
    match (l.wide, l.channels) {
        (false, 4) => {}
        (false, 1) => convert_batches(buf, n, 1, |p| [p[0], p[0], p[0], 255]),
        (false, 2) => convert_batches(buf, n, 2, |p| [p[0], p[0], p[0], p[1]]),
        (false, _) => convert_batches(buf, n, 3, |p| [p[0], p[1], p[2], 255]),
        (true, 1) => convert_batches(buf, n, 2, |p| {
            let v = s16(p, 0);
            [v, v, v, 255]
        }),
        (true, 2) => convert_batches(buf, n, 4, |p| {
            let v = s16(p, 0);
            [v, v, v, s16(p, 1)]
        }),
        (true, 3) => convert_batches(buf, n, 6, |p| [s16(p, 0), s16(p, 1), s16(p, 2), 255]),
        (true, _) => convert_batches(buf, n, 8, |p| [s16(p, 0), s16(p, 1), s16(p, 2), s16(p, 3)]),
    }
}

/// 每像素 s 字节原地转成 4 字节（px 转一个像素）。一批批多线程做，每批读的和写的不重叠：
/// 变长（s < 4）从后往前，[lo, hi) 写 [4·lo, 4·hi)、读 [s·lo, s·hi)，lo ≥ s·hi / 4 即可；
/// 变短（s > 4）从前往后，hi ≤ s·lo / 4 即可，开头的一段先一个个做。前面（后面）的批次读完了才轮到这批写
fn convert_batches(buf: &mut [u8], n: usize, s: usize, px: impl Fn(&[u8]) -> [u8; 4] + Sync) {
    use std::cmp::Ordering;
    /// 少于这么多像素的部分一个个做
    const MIN: usize = 1 << 16;
    /// 每个线程任务的像素数
    const CH: usize = 1 << 12;
    let batch = |out: &mut [u8], src: &[u8]| {
        out.par_chunks_mut(4 * CH).zip(src.par_chunks(s * CH)).for_each(|(o, p)| {
            for (o, p) in o.as_chunks_mut::<4>().0.iter_mut().zip(p.chunks_exact(s)) {
                *o = px(p);
            }
        });
    };
    let one = |buf: &mut [u8], i: usize| {
        let v = px(&buf[s * i..s * i + s]);
        buf[4 * i..4 * i + 4].copy_from_slice(&v);
    };
    match s.cmp(&4) {
        // 16 位灰度 + 透明：读写同一处，像素之间不相干
        Ordering::Equal => buf[..n * 4].par_chunks_mut(4 * CH).for_each(|c| {
            for p in c.as_chunks_mut::<4>().0 {
                *p = px(p);
            }
        }),
        Ordering::Less => {
            let mut hi = n;
            while hi > MIN {
                let lo = (s * hi).div_ceil(4);
                let (left, right) = buf.split_at_mut(4 * lo);
                batch(&mut right[..4 * (hi - lo)], &left[s * lo..s * hi]);
                hi = lo;
            }
            for i in (0..hi).rev() {
                one(buf, i);
            }
        }
        Ordering::Greater => {
            let first = n.min(MIN);
            for i in 0..first {
                one(buf, i);
            }
            let mut lo = first;
            while lo < n {
                let hi = (s * lo / 4).min(n);
                let (left, right) = buf.split_at_mut(s * lo);
                batch(&mut left[4 * lo..4 * hi], &right[..s * (hi - lo)]);
                lo = hi;
            }
        }
    }
}

/// 按 EXIF 方向转正，都在原来的缓冲区里：翻转、转 180° 直接做；转 90° 先原地转置，再翻转
pub(super) fn orient(mut buf: Vec<u8>, w: u32, h: u32, o: Orientation) -> RgbaImage {
    let (wu, hu) = (w as usize, h as usize);
    let px = buf.as_chunks_mut::<4>().0;
    let (w, h) = match o {
        Orientation::NoTransforms => (w, h),
        Orientation::FlipHorizontal => {
            flip_h(px, wu);
            (w, h)
        }
        Orientation::FlipVertical => {
            flip_v(px, wu);
            (w, h)
        }
        Orientation::Rotate180 => {
            reverse(px);
            (w, h)
        }
        // 转置 = 顺时针 90° 再左右翻转（EXIF 5）
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH => {
            transpose_in_place(px, hu, wu);
            match o {
                Orientation::Rotate90 => flip_h(px, hu),
                Orientation::Rotate270 => flip_v(px, hu),
                Orientation::Rotate270FlipH => reverse(px),
                _ => {}
            }
            (h, w)
        }
    };
    RgbaImage::from_raw(w, h, buf).expect("buffer size")
}

/// 整个倒过来（转 180°）：前一半和后一半对换，分给几个线程
fn reverse(px: &mut [[u8; 4]]) {
    const CHUNK: usize = 1 << 16;
    let half = px.len() / 2;
    let (front, back) = px.split_at_mut(half);
    let back_len = back.len();
    let back = &mut back[back_len - half..];
    front.par_chunks_mut(CHUNK).zip(back.par_rchunks_mut(CHUNK)).for_each(|(a, b)| {
        let k = a.len();
        for i in 0..k {
            std::mem::swap(&mut a[i], &mut b[k - 1 - i]);
        }
    });
}

/// 每行左右翻转（一行 w 个像素）
fn flip_h(px: &mut [[u8; 4]], w: usize) {
    if w > 0 {
        px.par_chunks_mut(w).for_each(<[[u8; 4]]>::reverse);
    }
}

/// 上下翻转：第 y 行和倒数第 y 行互换
fn flip_v(px: &mut [[u8; 4]], w: usize) {
    if w == 0 {
        return;
    }
    let rows = px.len() / w;
    let (top, bottom) = px.split_at_mut(rows / 2 * w);
    let bottom = &mut bottom[(rows % 2) * w..];
    top.par_chunks_mut(w).zip(bottom.par_chunks_mut(w).rev()).for_each(|(a, b)| a.swap_with_slice(b));
}

/// 列内重排时新的第 r 行取原来的哪一行：每列从 start 开始，往下一行调用一次 next（累加，不做除法）
trait Rows: Sync {
    type State: Copy + Default;
    fn start(&self, col: usize) -> Self::State;
    fn next(&self, s: &mut Self::State) -> usize;
}

/// 整个缓冲区的指针，给几个线程各写不重叠的几列
#[derive(Clone, Copy)]
struct Shared(*mut [u8; 4]);
// SAFETY: 只在 permute_columns 里用，各线程碰的列不重叠（见那里）
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    /// SAFETY: [at, at + len) 在缓冲区里，且这段时间没有别的线程碰它
    unsafe fn seg<'a>(self, at: usize, len: usize) -> &'a mut [[u8; 4]] {
        unsafe { std::slice::from_raw_parts_mut(self.0.add(at), len) }
    }
}

/// 列内重排：16 列一块，一行行连着读进临时空间，再按 rows 给的行取出写回。各块之间不相干，分给几个线程做
fn permute_columns<R: Rows>(px: &mut [[u8; 4]], m: usize, n: usize, rows: &R) {
    const TILE: usize = 16;
    debug_assert_eq!(px.len(), m * n);
    let base = Shared(px.as_mut_ptr());
    (0..n.div_ceil(TILE)).into_par_iter().for_each_init(
        || vec![[0u8; 4]; m * TILE],
        |tile, t| {
            let c0 = t * TILE;
            let tw = TILE.min(n - c0);
            // SAFETY: 第 t 块只碰每行的 [c0, c0 + tw) 这几列，块与块不重叠；px 的 &mut 在这期间没有别的用处
            for r in 0..m {
                tile[r * tw..r * tw + tw].copy_from_slice(unsafe { base.seg(r * n + c0, tw) });
            }
            let mut state: [R::State; TILE] = std::array::from_fn(|k| if k < tw { rows.start(c0 + k) } else { R::State::default() });
            for r in 0..m {
                let out = unsafe { base.seg(r * n + c0, tw) };
                for (k, p) in out.iter_mut().enumerate() {
                    *p = tile[rows.next(&mut state[k]) * tw + k];
                }
            }
        },
    );
}

/// 第 1 步：第 j 列新的第 r 行取原来的第 (r + j / b) mod m 行
struct Rotate {
    m: usize,
    b: usize,
}

impl Rows for Rotate {
    type State = usize;
    fn start(&self, j: usize) -> usize {
        (j / self.b) % self.m
    }
    fn next(&self, s: &mut usize) -> usize {
        let at = *s;
        *s = if at + 1 == self.m { 0 } else { at + 1 };
        at
    }
}

/// 第 3 步：第 c 列新的第 r 行（线性位置 p = r·n + c）取第 2 步后原来的 (p mod m, p / m) 所在的行 (p mod m − (p / m) / b) mod m。
/// p 每往下一行加 n，p mod m、p / m、(p / m) / b 跟着累加
struct Gather {
    m: usize,
    b: usize,
    /// n / m、n % m
    nq: usize,
    nr: usize,
}

impl Rows for Gather {
    /// (p mod m, (p / m) mod b, ((p / m) / b) mod m)
    type State = (usize, usize, usize);
    fn start(&self, c: usize) -> Self::State {
        let q = c / self.m;
        (c % self.m, q % self.b, (q / self.b) % self.m)
    }
    fn next(&self, (rem, qr, qbm): &mut Self::State) -> usize {
        let m = self.m;
        let at = if *rem >= *qbm { *rem - *qbm } else { *rem + m - *qbm };
        let mut dq = self.nq;
        *rem += self.nr;
        if *rem >= m {
            *rem -= m;
            dq += 1;
        }
        *qr += dq;
        while *qr >= self.b {
            *qr -= self.b;
            *qbm = if *qbm + 1 == m { 0 } else { *qbm + 1 };
        }
        at
    }
}

/// m 行 n 列的像素原地转置成 n 行 m 列，只多用几列、几行大小的临时空间。
/// 分三步，每步只在一列里或一行里挪（Catanzaro, Keller, Garland, "A Decomposition for In-place Matrix Transposition", PPoPP 2014）。
/// 设 g = gcd(m, n)，b = n / g：
/// 1. 第 j 列转动：新的第 r 行取原来的第 (r + j / b) mod m 行（g = 1 时不用转）；
/// 2. 每行内：原来在 (i, j) 的元素（现在在第 (i − j / b) mod m 行）放到第 (j·m + i) mod n 列；
/// 3. 每列内：转置后线性位置 p = r·n + c 的元素是原来的 (p mod m, p / m)，取第 2 步后它所在的行
fn transpose_in_place(px: &mut [[u8; 4]], m: usize, n: usize) {
    debug_assert_eq!(px.len(), m * n);
    if m <= 1 || n <= 1 {
        return;
    }
    let b = n / gcd(m, n);
    if b < n {
        permute_columns(px, m, n, &Rotate { m, b });
    }
    let mm = m % n;
    px.par_chunks_mut(n).enumerate().for_each_init(
        || vec![[0u8; 4]; n],
        |tmp, (r, row)| {
            // 第 j 列的元素原来在第 i = (r + j / b) mod m 行，放到 (j·m + i) mod n 列：i、i mod n、j·m mod n 都累加着算
            let (mut i, mut i_n, mut jm, mut t) = (r, r % n, 0usize, 0usize);
            for p in row.iter() {
                let at = jm + i_n;
                tmp[if at >= n { at - n } else { at }] = *p;
                jm += mm;
                if jm >= n {
                    jm -= n;
                }
                t += 1;
                if t == b {
                    t = 0;
                    i += 1;
                    i_n += 1;
                    if i_n == n {
                        i_n = 0;
                    }
                    if i == m {
                        i = 0;
                        i_n = 0;
                    }
                }
            }
            row.copy_from_slice(tmp);
        },
    );
    permute_columns(px, m, n, &Gather { m, b, nq: n / m, nr: n % m });
}

fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// 只处理数据窗口覆盖整个显示窗口的单层 EXR。多层或有偏移时由 image 按原规则选择和裁剪。
fn read_exr_pixels(data: &[u8], w: u32, h: u32, stride: usize) -> Option<Vec<u8>> {
    use exr::prelude::*;
    let reader = exr::block::read(Cursor::new(data), false).ok()?;
    let [header] = reader.headers() else { return None };
    let window = header.shared_attributes.display_window;
    if header.own_attributes.layer_position != window.position || header.layer_size != window.size || window.size != Vec2(w as usize, h as usize) {
        return None;
    }
    // 让解码器直接生成可原地压缩的字节缓冲，避免从浮点数组复制一份整图。
    let image = read()
        .no_deep_data()
        .largest_resolution_level()
        .rgba_channels(
            move |_, _| vec![0u8; window.size.area() * stride],
            move |buf, pos, (r, g, b, a): (f32, f32, f32, f32)| {
                let start = pos.flat_index_for_size(window.size) * stride;
                buf[start..start + stride].copy_from_slice(&bytemuck::bytes_of(&[r, g, b, a])[..stride]);
            },
        )
        .first_valid_layer()
        .all_attributes()
        .from_chunks(reader).ok()?;
    Some(image.layer_data.channel_data.pixels)
}

/// 线性 → sRGB，1.0 为白，更亮的部分截断。原地收紧为 RGBA8 后再处理方向。
fn tonemap(mut buf: Vec<u8>, w: u32, h: u32, stride: usize, orientation: Orientation) -> RgbaImage {
    let n = w as usize * h as usize;
    let lookup = (n >= 65536).then(srgb_table);
    convert_batches(&mut buf, n, stride, |p| {
        let channel = |i: usize| f32::from_ne_bytes(p[i..i + 4].try_into().expect("float channel"));
        let rgb = |i| display_channel(channel(i), lookup);
        let alpha = if stride == 16 { (channel(12).clamp(0.0, 1.0) * 255.0 + 0.5) as u8 } else { 255 };
        [rgb(0), rgb(4), rgb(8), alpha]
    });
    buf.truncate(n * 4);
    buf.shrink_to_fit();
    orient(buf, w, h, orientation)
}

// RGBE 和半精度 EXR 的有效尾数不超过 10 位。2⁻¹³ 以下转 sRGB8 后为 0，1 以上为 255。
// 只对能精确表示的值查表，其余全精度 EXR 通道仍用原公式。
const TABLE_START: u32 = 114 << 23; // 2⁻¹³ 的 f32 位模式
const TABLE_LEN: usize = 13 * 1024;

fn srgb_table() -> &'static [u8; TABLE_LEN] {
    static TABLE: std::sync::OnceLock<[u8; TABLE_LEN]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| srgb_byte(f32::from_bits(TABLE_START + ((i as u32) << 13)))))
}

fn display_channel(v: f32, table: Option<&[u8; TABLE_LEN]>) -> u8 {
    if let Some(table) = table {
        let bits = v.to_bits().wrapping_sub(TABLE_START);
        if bits & 0x1fff == 0 && let Some(&value) = table.get((bits >> 13) as usize) {
            return value;
        }
    }
    srgb_byte(v)
}

fn srgb_byte(v: f32) -> u8 {
    (linear_to_srgb(v) * 255.0 + 0.5) as u8
}

fn linear_to_srgb(v: f32) -> f32 {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// 只生成不小于目标的缩小层，与显示时选择的源一致。
fn next_level(src: &RgbaImage, translucent: bool, tw: u32, th: u32) -> Option<Arc<RgbaImage>> {
    let (w, h) = src.dimensions();
    (w.max(h) > 512 && w.div_ceil(2) >= tw && h.div_ceil(2) >= th).then(|| Arc::new(halve_pixels(src, translucent)))
}

/// 逐级缩小一半，直到长边 ≤ 512
pub fn pyramid(img: &RgbaImage, translucent: bool) -> Vec<Arc<RgbaImage>> {
    let mut out: Vec<Arc<RgbaImage>> = Vec::new();
    while let Some(half) = next_level(out.last().map_or(img, |l| l), translucent, 1, 1) {
        out.push(half);
    }
    out
}

/// 窗口预览只需最后一级，每次缩小后即可放掉上一层。
pub(crate) fn preview_source(mut image: Arc<RgbaImage>, translucent: bool, tw: u32, th: u32, cancelled: &AtomicBool) -> Option<Arc<RgbaImage>> {
    while !cancelled.load(Ordering::Relaxed) {
        let Some(half) = next_level(&image, translucent, tw, th) else { return Some(image) };
        image = half;
    }
    None
}

/// 2×2 平均缩小一半（按不透明度加权，透明像素的颜色不会渗进来）；奇数边重复最后一行 / 列
pub fn halve(src: &RgbaImage) -> RgbaImage {
    halve_pixels(src, true)
}

fn halve_pixels(src: &RgbaImage, translucent: bool) -> RgbaImage {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let s = src.as_raw();
    let mut out = vec![0u8; nw * nh * 4];
    out.par_chunks_mut(nw * 4).enumerate().for_each(|(y, row)| {
        let (y0, y1) = ((y * 2).min(h - 1), (y * 2 + 1).min(h - 1));
        for x in 0..nw {
            let (x0, x1) = ((x * 2).min(w - 1), (x * 2 + 1).min(w - 1));
            let idx = [(y0 * w + x0) * 4, (y0 * w + x1) * 4, (y1 * w + x0) * 4, (y1 * w + x1) * 4];
            let o = &mut row[x * 4..x * 4 + 4];
            if !translucent {
                // 四个权重都是 255，约去后只需取平均。奇数边仍重复最后一个样本。
                for c in 0..3 {
                    let sum: u16 = idx.iter().map(|&i| u16::from(s[i + c])).sum();
                    o[c] = ((sum + 2) / 4) as u8;
                }
                o[3] = 255;
                continue;
            }
            let a: u32 = idx.iter().map(|&i| u32::from(s[i + 3])).sum();
            if a == 0 {
                o.fill(0);
                continue;
            }
            for c in 0..3 {
                let sum: u32 = idx.iter().map(|&i| u32::from(s[i + c]) * u32::from(s[i + 3])).sum();
                o[c] = ((sum + a / 2) / a) as u8;
            }
            o[3] = ((a + 2) / 4) as u8;
        }
    });
    RgbaImage::from_raw(nw as u32, nh as u32, out).expect("buffer size")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在一个缓冲区里转 RGBA、转方向，与以前的「解成原始格式 → apply_orientation → into_rgba8」逐像素相同：
    /// 8 / 16 位的灰度、灰度 + 透明、RGB、RGBA，8 种方向，宽高互质、有公因数、只有一行 / 一列
    #[test]
    fn in_place_conversion_matches_the_old_conversion() {
        use image::{GrayAlphaImage, GrayImage, ImageBuffer, Luma, LumaA, Rgb, RgbImage, Rgba};
        let v8 = |x: u32, y: u32, k: u32| ((x * 37 + y * 101 + k * 59) % 251) as u8;
        let v16 = |x: u32, y: u32, k: u32| ((x * 9_371 + y * 22_307 + k * 15_013) % 65_521) as u16;
        // 400 × 301：超过 65536 像素，转换分成几批多线程做
        for (w, h) in [(5u32, 3u32), (6, 4), (12, 8), (7, 7), (1, 9), (9, 1), (40, 17), (400, 301)] {
            let images = [
                DynamicImage::ImageLuma8(GrayImage::from_fn(w, h, |x, y| Luma([v8(x, y, 0)]))),
                DynamicImage::ImageLumaA8(GrayAlphaImage::from_fn(w, h, |x, y| LumaA([v8(x, y, 0), v8(x, y, 1)]))),
                DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| Rgb([v8(x, y, 0), v8(x, y, 1), v8(x, y, 2)]))),
                DynamicImage::ImageRgba8(RgbaImage::from_fn(w, h, |x, y| Rgba([v8(x, y, 0), v8(x, y, 1), v8(x, y, 2), v8(x, y, 3)]))),
                DynamicImage::ImageLuma16(ImageBuffer::from_fn(w, h, |x, y| Luma([v16(x, y, 0)]))),
                DynamicImage::ImageLumaA16(ImageBuffer::from_fn(w, h, |x, y| LumaA([v16(x, y, 0), v16(x, y, 1)]))),
                DynamicImage::ImageRgb16(ImageBuffer::from_fn(w, h, |x, y| Rgb([v16(x, y, 0), v16(x, y, 1), v16(x, y, 2)]))),
                DynamicImage::ImageRgba16(ImageBuffer::from_fn(w, h, |x, y| Rgba([v16(x, y, 0), v16(x, y, 1), v16(x, y, 2), v16(x, y, 3)]))),
            ];
            for src in images {
                let l = layout(src.color()).expect("in-place layout");
                for e in 1..=8 {
                    let o = Orientation::from_exif(e).unwrap();
                    let mut old = src.clone();
                    old.apply_orientation(o);
                    let n = (w * h) as usize;
                    let mut buf = vec![0u8; n * l.bpp.max(4)];
                    buf[..src.as_bytes().len()].copy_from_slice(src.as_bytes());
                    assert_eq!(to_rgba(buf, w, h, l, o), old.into_rgba8(), "{w}x{h} {:?} {o:?}", src.color());
                }
            }
        }
        assert_eq!(layout(image::ColorType::Rgb32F), None);
    }

    /// 原地转置与直接按下标搬的结果相同：所有 1 ~ 20 的宽高，以及多块、多批的大小
    #[test]
    fn in_place_transpose_matches_a_copy() {
        let mut sizes: Vec<(usize, usize)> = (1..=20).flat_map(|m| (1..=20).map(move |n| (m, n))).collect();
        sizes.extend([(37, 100), (100, 37), (64, 96), (96, 64), (3, 1000), (1000, 3), (250, 250), (333, 1024)]);
        for (m, n) in sizes {
            let src: Vec<[u8; 4]> = (0..m * n).map(|i| (i as u32).to_le_bytes()).collect();
            let mut px = src.clone();
            transpose_in_place(&mut px, m, n);
            for r in 0..n {
                for c in 0..m {
                    assert_eq!(px[r * m + c], src[c * n + r], "{m}x{n} at ({r}, {c})");
                }
            }
        }
    }

    /// 分块多线程倒过来与 slice::reverse 相同（奇数长度，好几块）
    #[test]
    fn parallel_reverse_matches_reverse() {
        for len in [0usize, 1, 2, 65_536 * 2 + 1, 200_003] {
            let src: Vec<[u8; 4]> = (0..len).map(|i| (i as u32).to_le_bytes()).collect();
            let (mut a, mut b) = (src.clone(), src);
            reverse(&mut a);
            b.reverse();
            assert!(a == b, "len {len}");
        }
    }

    #[test]
    fn cancelled_jpeg_stops_reading_before_fallback() {
        let src = image::RgbImage::from_fn(800, 600, |x, y| image::Rgb([(x * 31) as u8, (y * 97) as u8, (x * y) as u8]));
        let mut data = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90).encode_image(&src).unwrap();
        let cancelled = AtomicBool::new(true);
        assert!(decode_jpeg(&data, &Options::default(), Some(&cancelled)).unwrap().is_none());
        let result = decode_while_active(&data, ImageFormat::Jpeg, &Options::default(), Some(&cancelled));
        assert!(matches!(result, Err(Error::Unsupported)));
        cancelled.store(false, Ordering::Relaxed);
        let resumed = decode_while_active(&data, ImageFormat::Jpeg, &Options::default(), Some(&cancelled)).unwrap();
        let expected = decode(&data, ImageFormat::Jpeg, &Options::default()).unwrap();
        assert_eq!(resumed.first_frame(), expected.first_frame());
    }

    #[test]
    fn jpeg_direct_output_preserves_color_metadata_and_fallbacks() {
        use image::ImageEncoder;
        let opts = Options::default();
        for (w, h) in [(1, 1), (7, 17), (16, 16), (31, 9), (129, 65)] {
            let src = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 31) as u8, (y * 97) as u8, (x * y) as u8]));
            let mut data = Vec::new();
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90);
            encoder.set_icc_profile(b"test profile".to_vec()).unwrap();
            encoder.encode_image(&src).unwrap();
            let expected = image::load_from_memory(&data).unwrap().into_rgba8();
            let d = decode_jpeg(&data, &opts, None).unwrap().expect("baseline JPEG");
            assert_eq!(d.first_frame(), Some(&expected));
            assert_eq!((d.info.channels, d.info.bits, d.info.has_alpha, d.info.jpeg_quality), (3, 8, false, Some(90)));
            assert_eq!(d.info.icc.as_deref().unwrap(), b"test profile");
            let limited = Options { max_alloc: u64::from(w * h) * 10 - 1, ..opts };
            assert!(matches!(decode_jpeg(&data, &limited, None), Err(Error::TooLarge { .. })));
            if w == 129 {
                data.truncate(data.len() / 2);
                if let Ok(expected) = image::load_from_memory(&data) {
                    let d = decode(&data, ImageFormat::Jpeg, &opts).unwrap();
                    assert_eq!(d.first_frame(), Some(&expected.into_rgba8()));
                }
            }
        }
        let mut gray = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut gray).encode_image(&image::GrayImage::new(13, 7)).unwrap();
        assert!(decode_jpeg(&gray, &opts, None).unwrap().is_none());
        let d = decode(&gray, ImageFormat::Jpeg, &opts).unwrap();
        assert_eq!(d.info.channels, 1);
        assert_eq!(d.first_frame(), Some(&image::load_from_memory(&gray).unwrap().into_rgba8()));
    }

    /// 整个解码：JPEG 带 EXIF 方向 1 ~ 8，结果与以前的路（apply_orientation → into_rgba8）逐像素相同
    #[test]
    fn jpeg_with_every_exif_orientation_decodes_like_before() {
        let src = image::RgbImage::from_fn(40, 24, |x, y| image::Rgb([(x * 6) as u8, (y * 10) as u8, ((x * y) % 256) as u8]));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&src).unwrap();
        for e in 1u8..=8 {
            let exif = [&b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0"[..], &[e], &[0u8; 6]].concat();
            let mut app1 = vec![0xFF, 0xE1];
            app1.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
            app1.extend_from_slice(&exif);
            let data = [&jpeg[..2], &app1, &jpeg[2..]].concat();
            let d = decode(&data, ImageFormat::Jpeg, &Options::default()).unwrap();
            let Content::Still { image, .. } = d.content else { panic!("still") };
            let mut old = DynamicImage::from_decoder(ImageReader::with_format(Cursor::new(&data), ImageFormat::Jpeg).into_decoder().unwrap()).unwrap();
            old.apply_orientation(Orientation::from_exif(e).unwrap());
            assert_eq!(*image, old.into_rgba8(), "orientation {e}");
            assert_eq!(image.dimensions(), if e >= 5 { (24, 40) } else { (40, 24) });
        }
    }

    #[test]
    fn display_lookup_preserves_all_half_values_and_full_precision_neighbors() {
        let table = Some(srgb_table());
        for word in 0..=u16::MAX {
            let v = exr::prelude::f16::from_bits(word).to_f32();
            for sample in [v.next_down(), v, v.next_up()] {
                assert_eq!(display_channel(sample, table), srgb_byte(sample), "{sample}");
            }
        }
    }

    #[test]
    fn hdr_and_exr_match_float_reference_after_in_place_conversion() {
        use image::{Rgb, Rgb32FImage, Rgba, Rgba32FImage};
        // 超过 convert_batches 的串行区，同时检查负数、超白、透明和通道顺序。
        let rgb = Rgb32FImage::from_fn(321, 213, |x, y| Rgb([x as f32 / 257.0, y as f32 / 256.0, 0.003]));
        let rgba = Rgba32FImage::from_fn(321, 213, |x, y| Rgba([-0.1, 1.3, y as f32 / 255.0, x as f32 / 320.0]));
        for (src, format) in [
            (DynamicImage::ImageRgb32F(rgb.clone()), ImageFormat::Hdr),
            (DynamicImage::ImageRgb32F(rgb), ImageFormat::OpenExr),
            (DynamicImage::ImageRgba32F(rgba), ImageFormat::OpenExr),
        ] {
            let mut data = Vec::new();
            src.write_to(&mut Cursor::new(&mut data), format).unwrap();
            let reference = image::load_from_memory_with_format(&data, format).unwrap();
            if format == ImageFormat::OpenExr {
                let bytes = read_exr_pixels(&data, 321, 213, usize::from(reference.color().bytes_per_pixel())).unwrap();
                assert_eq!(bytes, reference.as_bytes());
            }
            let expected = RgbaImage::from_fn(321, 213, |x, y| {
                let [r, g, b, a] = match &reference {
                    DynamicImage::ImageRgb32F(img) => {
                        let [r, g, b] = img.get_pixel(x, y).0;
                        [r, g, b, 1.0]
                    }
                    DynamicImage::ImageRgba32F(img) => img.get_pixel(x, y).0,
                    _ => panic!("expected floating point image"),
                };
                let channel = |v| (linear_to_srgb(v) * 255.0 + 0.5) as u8;
                Rgba([channel(r), channel(g), channel(b), (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8])
            });
            let decoded = decode(&data, format, &Options::default()).unwrap();
            assert_eq!(decoded.first_frame().unwrap(), &expected);
            assert_eq!(decoded.info.bits, 32);
            assert_eq!(decoded.info.has_alpha, src.color().has_alpha());
            let opts = Options { max_alloc: 1024, ..Options::default() };
            assert!(matches!(decode(&data, format, &opts), Err(Error::TooLarge { .. })));
        }
    }

    #[test]
    fn direct_tiff_pixels_match_lzw_rgba16_with_orientation_and_icc() {
        use tiff::encoder::{Compression, TiffEncoder, colortype::RGBA16};
        use tiff::tags::Tag;
        let pixels: Vec<_> = (0u32..21 * 15 * 4).map(|n| (n * 731) as u16).collect();
        let profile = [7u8; 160];
        let mut data = Vec::new();
        {
            let mut encoder = TiffEncoder::new(Cursor::new(&mut data)).unwrap().with_compression(Compression::Lzw);
            let mut image = encoder.new_image::<RGBA16>(21, 15).unwrap();
            image.encoder().write_tag(Tag::Orientation, 6u16).unwrap();
            image.encoder().write_tag(Tag::IccProfile, profile.as_slice()).unwrap();
            image.write_data(&pixels).unwrap();
        }
        let opts = Options::default();
        let mut buf = vec![0; pixels.len() * 2];
        assert!(read_tiff_pixels(&data, &mut buf, &opts));
        assert_eq!(buf, bytemuck::cast_slice::<_, u8>(&pixels));
        let decoded = decode(&data, ImageFormat::Tiff, &opts).unwrap();
        let reference = image::load_from_memory_with_format(&data, ImageFormat::Tiff).unwrap().rotate90().into_rgba8();
        assert_eq!(decoded.first_frame().unwrap(), &reference);
        assert_eq!(decoded.info.icc.as_deref().unwrap().as_slice(), profile);
        assert_eq!((decoded.info.width, decoded.info.height, decoded.info.bits), (15, 21, 16));
    }

    /// 整个解码：16 位的 PNG、TIFF 走新路，结果与 image 自己转的一样
    #[test]
    fn sixteen_bit_png_and_tiff_decode_like_before() {
        use image::{ImageBuffer, Luma, Rgb, Rgba};
        let rgb: ImageBuffer<Rgb<u16>, Vec<u16>> = ImageBuffer::from_fn(9, 5, |x, y| Rgb([(x * 7000) as u16, (y * 13000) as u16, 65535 - (x * y * 900) as u16]));
        let rgba: ImageBuffer<Rgba<u16>, Vec<u16>> = ImageBuffer::from_fn(9, 5, |x, y| Rgba([(x * 300) as u16, 40000, (y * 9000) as u16, (x * 7000 + 129) as u16]));
        let grey: ImageBuffer<Luma<u16>, Vec<u16>> = ImageBuffer::from_fn(9, 5, |x, y| Luma([(x * 5000 + y * 1000 + 127) as u16]));
        for src in [DynamicImage::ImageRgb16(rgb), DynamicImage::ImageRgba16(rgba), DynamicImage::ImageLuma16(grey)] {
            for format in [ImageFormat::Png, ImageFormat::Tiff] {
                let mut data = Vec::new();
                src.write_to(&mut Cursor::new(&mut data), format).unwrap();
                let d = decode(&data, format, &Options::default()).unwrap();
                let Content::Still { image, .. } = d.content else { panic!("still") };
                assert_eq!(*image, src.to_rgba8(), "{format:?} {:?}", src.color());
                assert_eq!(d.info.bits, 16);
            }
        }
    }

    /// 整个解码：8 位 RGB 的 PNG 走新路，结果与 image 自己转的一样
    #[test]
    fn rgb_png_decodes_to_the_same_pixels() {
        let src = image::RgbImage::from_fn(7, 4, |x, y| image::Rgb([(x * 30) as u8, (y * 60) as u8, (x * y) as u8]));
        let mut png = Vec::new();
        src.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let d = decode(&png, ImageFormat::Png, &Options::default()).unwrap();
        let Content::Still { image, .. } = d.content else { panic!("still") };
        assert_eq!(*image, DynamicImage::ImageRgb8(src).into_rgba8());
        assert_eq!((d.info.channels, d.info.has_alpha), (3, false));
    }

    /// 透明通道 ≠ 透明像素：全不透明的 RGBA PNG 不算 translucent（无边框时照旧有阴影），有一个半透明像素就算
    #[test]
    fn translucent_means_a_pixel_is_not_fully_opaque() {
        let encode = |img: &RgbaImage| {
            let mut png = Vec::new();
            img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
            super::super::decode_bytes(&png, "png", &Options::default()).unwrap()
        };
        // 大于并行分块（256 KiB），透明像素放在最后一块的最后一个
        let mut img = RgbaImage::from_pixel(400, 300, image::Rgba([10, 20, 30, 255]));
        let opaque = encode(&img);
        assert!(opaque.info.has_alpha && !opaque.info.translucent);
        img.put_pixel(399, 299, image::Rgba([10, 20, 30, 254]));
        let one = encode(&img);
        assert!(one.info.has_alpha && one.info.translucent);
        let clear = encode(&RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 0])));
        assert!(clear.info.translucent);
        assert!(!super::super::has_translucent_pixels(&RgbaImage::from_pixel(3, 1, image::Rgba([0, 0, 0, 255]))));
    }

    #[test]
    fn halve_weights_alpha_and_handles_odd_sizes() {
        let mut img = RgbaImage::new(3, 3);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([0, 255, 0, 0])); // 透明，颜色不应渗入
        let h = halve(&img);
        assert_eq!(h.dimensions(), (2, 2));
        let p = h.get_pixel(0, 0).0;
        assert_eq!(&p[..3], &[255, 0, 0]);
        assert_eq!(p[3], 64);
        assert_eq!(h.get_pixel(1, 1).0, [0, 0, 0, 0]);
    }

    #[test]
    fn opaque_pyramid_matches_alpha_weighted_filter() {
        for (w, h) in [(1, 1201), (2001, 1), (1024, 700), (1583, 903)] {
            let image = RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8, y as u8, (x * 37 + y * 11) as u8, 255]));
            assert_eq!(pyramid(&image, false), pyramid(&image, true));
        }
    }

    #[test]
    fn pyramid_stops_at_512() {
        let levels = pyramid(&RgbaImage::new(2000, 300), true);
        let sizes: Vec<_> = levels.iter().map(|l| l.dimensions()).collect();
        assert_eq!(sizes, [(1000, 150), (500, 75)]);
    }

    #[test]
    fn exif_orientation_applied() {
        // 2×1 JPEG，EXIF Orientation = 6（顺时针 90°）→ 显示为 1×2
        let mut jpeg = Vec::new();
        let img = image::RgbImage::from_pixel(2, 1, image::Rgb([200, 10, 10]));
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&img).unwrap();
        let exif: &[u8] = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut app1 = vec![0xFF, 0xE1];
        app1.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        app1.extend_from_slice(exif);
        let with_exif = [&jpeg[..2], &app1, &jpeg[2..]].concat();
        let d = super::super::decode_bytes(&with_exif, "jpg", &Options::default()).unwrap();
        assert_eq!((d.info.width, d.info.height), (1, 2));
    }
}
