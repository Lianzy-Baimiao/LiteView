//! 编辑时的显示。缩小显示：按准确的显示尺寸高质量缩小（与看图一致，没有摩尔纹），改动时只重算受影响的部分；
//! 缩放变了先把旧的拉伸着显示，停下后在后台重算。放大显示：分块纹理（第一次用到时才上传），只上传改动的部分。

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2};
use image::RgbaImage;

use crate::editor::IRect;
use crate::editor::history::Doc;
use crate::editor::resample::{self, Axis, Filter};
use crate::viewer::texture::{Tile, exact_area, exact_covers, exact_size, exact_visible, normalized_area, paint_tiles_rotated, sync_visible_tiles, update_tiles, upload, use_visible_tiles, visible_pixels};
use crate::viewer::view::Transform;

/// 缩小显示的图：zoom 下准确尺寸
struct Exact {
    size: [u32; 2],
    area: IRect,
    ax: Axis,
    ay: Axis,
    tex: TextureHandle,
}

struct Job {
    size: [u32; 2],
    area: IRect,
    rx: Receiver<(Axis, Axis, ColorImage)>,
    /// 后台算的期间又改过的范围（算完后补上）
    dirty: IRect,
}

#[derive(Default)]
pub struct EditTextures {
    tiles: Vec<Tile>,
    nearest: bool,
    /// 分块纹理还没更新的范围
    stale: IRect,
    exact: Option<Exact>,
    job: Option<Job>,
}

fn compute(img: &RgbaImage, [w, h]: [u32; 2], area: IRect) -> (Axis, Axis, ColorImage) {
    let (ax, ay) = (Axis::new(img.width(), w, Filter::CatmullRom), Axis::new(img.height(), h, Filter::CatmullRom));
    let ci = render_part(img, &ax, &ay, area);
    (ax, ay, ci)
}

/// 输出的 out 这块：一条条算、直接写进结果的像素（不另外留一份 RGBA 再转；4800 万像素缩到九成时这一份约 150 MB）
fn render_part(img: &RgbaImage, ax: &Axis, ay: &Axis, out: IRect) -> ColorImage {
    let (w, h) = (out.width() as usize, out.height() as usize);
    let mut pixels = vec![Color32::TRANSPARENT; w * h];
    resample::render_banded_into(bytemuck::cast_slice_mut(&mut pixels), img, ax, ay, out, true);
    ColorImage::new([w, h], pixels)
}

impl Exact {
    /// 图上 dirty 变了：只重算受影响的部分
    fn patch(&mut self, img: &RgbaImage, dirty: IRect) {
        let out = resample::affected(&self.ax, &self.ay, dirty).intersect(&self.area);
        if out.is_empty() {
            return;
        }
        let ci = render_part(img, &self.ax, &self.ay, out);
        self.tex.set_partial([(out.x0 - self.area.x0) as usize, (out.y0 - self.area.y0) as usize], ci, TextureOptions::LINEAR);
    }
}

/// 拉直预览绕图片中心旋转，反向旋转视口的四个角，取能覆盖它们的矩形。
fn unrotate_clip(clip: Rect, center: Pos2, angle: f32) -> Rect {
    if angle == 0.0 || !clip.is_positive() {
        return clip;
    }
    let inverse = egui::emath::Rot2::from_angle(-angle.to_radians());
    let corners = [clip.left_top(), clip.right_top(), clip.left_bottom(), clip.right_bottom()];
    Rect::from_points(&corners.map(|p| center + inverse * (p - center)))
}

impl EditTextures {
    /// 每帧画之前：取走文档改过的范围，更新已有的纹理
    pub fn sync(&mut self, doc: &mut Doc) {
        let (dirty, resized) = doc.take_dirty();
        if resized {
            *self = Self::default();
            return;
        }
        if dirty.is_empty() {
            return;
        }
        self.stale = self.stale.union(&dirty);
        if let Some(e) = &mut self.exact {
            e.patch(&doc.image, dirty);
        }
        if let Some(j) = &mut self.job {
            j.dirty = j.dirty.union(&dirty);
        }
    }

    /// 画到 rect（图片在屏幕上的矩形）；settled = 缩放没有在动画中
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, ctx: &egui::Context, painter: &Painter, img: &Arc<RgbaImage>, rect: Rect, zoom: f32, nearest_above: f32, settled: bool, angle: f32) {
        let max = ctx.input(|i| i.max_texture_side) as u32;
        let clip = unrotate_clip(painter.clip_rect(), rect.center(), angle);
        let (tw, th) = exact_size(img.width(), img.height(), zoom);
        let size = [tw, th];
        let aligned = if angle == 0.0 { Rect::from_min_size(rect.min, vec2(tw as f32, th as f32) / ctx.pixels_per_point()) } else { rect };
        let visible = exact_visible(aligned, clip, Transform::default(), size, max);
        let requested = if zoom < 0.999 { exact_area(visible, size, max) } else { None };
        self.poll(ctx, img, size, visible, requested.is_some());
        if let Some(area) = requested {
            let ready = self.exact.as_ref().is_some_and(|e| exact_covers(e.size, e.area, size, visible));
            if !ready && self.job.is_none() {
                if self.exact.is_none() && area == IRect::full(tw, th) {
                    // 刚进入编辑或尺寸刚变时立即显示完整小图。
                    let (ax, ay, ci) = compute(img, size, area);
                    let tex = ctx.load_texture("edit-exact", ci, TextureOptions::LINEAR);
                    self.exact = Some(Exact { size, area, ax, ay, tex });
                } else if settled {
                    let (tx, rx) = channel();
                    let (src, ctx2) = (img.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(compute(&src, size, area));
                        ctx2.request_repaint();
                    });
                    self.job = Some(Job { size, area, rx, dirty: IRect::EMPTY });
                }
            }
            // 缩放过程中可以拉伸完整旧图。局部结果覆盖不全时，先画原图的可见分块。
            if let Some(e) = &self.exact && (ready || e.area == IRect::full(e.size[0], e.size[1])) {
                if use_visible_tiles(img) {
                    self.tiles.clear();
                    self.stale = IRect::EMPTY;
                }
                let r = if e.size == size { aligned } else { rect };
                let src = normalized_area(e.area, e.size);
                let mesh = crate::viewer::texture::quad_mesh(e.tex.id(), r, Transform::default(), src, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
                crate::viewer::texture::paint_rotated(painter, mesh, rect.center(), angle);
                return;
            }
        }
        if self.exact.as_ref().is_some_and(|e| e.area != IRect::full(e.size[0], e.size[1])) {
            self.exact = None;
        }
        let nearest = zoom >= nearest_above;
        if self.nearest != nearest {
            self.tiles.clear();
            self.nearest = nearest;
        }
        if !self.stale.is_empty() {
            let s = std::mem::take(&mut self.stale);
            update_tiles(&mut self.tiles, img, s.x0, s.y0, s.x1, s.y1, nearest);
        }
        if use_visible_tiles(img) {
            let area = visible_pixels(rect, clip, Transform::default(), img.width(), img.height());
            sync_visible_tiles(&mut self.tiles, ctx, "edit", img, area, nearest);
        } else if self.tiles.is_empty() {
            self.tiles = upload(ctx, "edit", img, max.max(2048) as usize, nearest);
        }
        paint_tiles_rotated(painter, &self.tiles, img.dimensions(), rect, Transform::default(), angle);
    }

    /// 后台算好了：换上，并补上算的期间的改动
    fn poll(&mut self, ctx: &egui::Context, img: &RgbaImage, size: [u32; 2], visible: IRect, requested: bool) {
        let Some(j) = &self.job else { return };
        let (ax, ay, ci) = match j.rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                return;
            }
        };
        let (dims, area, dirty) = (j.size, j.area, j.dirty);
        self.job = None;
        if !requested || !exact_covers(dims, area, size, visible) {
            return;
        }
        let tex = ctx.load_texture("edit-exact", ci, TextureOptions::LINEAR);
        let mut e = Exact { size, area, ax, ay, tex };
        if !dirty.is_empty() {
            e.patch(img, dirty);
        }
        self.exact = Some(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cropped_job_patches_only_visible_edits_and_rejects_stale_results() {
        let ctx = egui::Context::default();
        let mut img = RgbaImage::new(500, 400);
        let size = [375, 300];
        let area = IRect::new(100, 100, 290, 230);
        let dirty = IRect::new(120, 120, 241, 210);
        let (tx, rx) = channel();
        tx.send(compute(&img, size, area)).unwrap();
        let mut textures = EditTextures { job: Some(Job { size, area, rx, dirty }), ..Default::default() };
        for y in dirty.y0..dirty.y1 {
            for x in dirty.x0..dirty.x1 {
                img.put_pixel(x, y, image::Rgba([10, 20, 40, 255]));
            }
        }
        textures.poll(&ctx, &img, size, area, true);
        let exact = textures.exact.as_mut().unwrap();
        let expected = resample::affected(&exact.ax, &exact.ay, dirty).intersect(&area);
        let id = exact.tex.id();
        exact.patch(&img, IRect::new(0, 0, 10, 10));
        let mut delta = ctx.tex_manager().write().take_delta();
        let changes = &delta.set[&id];
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].image.size(), [190, 130]);
        assert_eq!(changes[1].pos, Some([0, 0]));
        assert_eq!(changes[1].image.size(), [expected.width() as usize, expected.height() as usize]);
        delta.clear();
        for (dims, viewport) in [([374, 300], area), (size, IRect::new(10, 10, 140, 130))] {
            let (tx, rx) = channel();
            tx.send(compute(&img, size, area)).unwrap();
            textures.job = Some(Job { size, area, rx, dirty });
            textures.poll(&ctx, &img, dims, viewport, true);
            assert!(textures.job.is_none());
            assert_eq!(textures.exact.as_ref().unwrap().tex.id(), id);
        }
    }

    #[test]
    fn straightening_includes_every_visible_corner_at_high_zoom() {
        let center = pos2(-540.0, 3141.0);
        let clip = Rect::from_min_size(pos2(10.0, 20.0), vec2(1301.0, 820.0));
        for angle in [-45.0_f32, -15.0, -3.5, 0.0, 10.0, 15.0, 30.0, 45.0] {
            let bounds = unrotate_clip(clip, center, angle);
            let rotation = egui::emath::Rot2::from_angle(angle.to_radians());
            for corner in [clip.left_top(), clip.right_top(), clip.left_bottom(), clip.right_bottom()] {
                let source = center + rotation.inverse() * (corner - center);
                assert!(bounds.expand(0.001).contains(source));
            }
        }
    }

    /// 直接写进 ColorImage 的像素，与以前「算出 RGBA → from_rgba_premultiplied」的结果相同（整张和改了一块）
    #[test]
    fn writes_the_same_pixels_as_the_rgba_copy() {
        let img = RgbaImage::from_fn(900, 700, |x, y| image::Rgba([(x * 7) as u8, (y * 3) as u8, ((x ^ y) * 5) as u8, 128 + (x % 128) as u8]));
        let (ax, ay, ci) = compute(&img, [333, 259], IRect::full(333, 259));
        let full = IRect::new(0, 0, ax.len(), ay.len());
        let old = ColorImage::from_rgba_premultiplied(ci.size, &resample::render(&img, &ax, &ay, full, true));
        assert_eq!(ci.pixels, old.pixels);
        let part = IRect::new(13, 40, 300, 233);
        let old = ColorImage::from_rgba_premultiplied([part.width() as usize, part.height() as usize], &resample::render(&img, &ax, &ay, part, true));
        assert_eq!(render_part(&img, &ax, &ay, part).pixels, old.pixels);
    }
}
