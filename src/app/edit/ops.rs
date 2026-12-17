//! 编辑操作：放下浮动选区、撤销重做、复制剪切删除粘贴、裁剪、调整大小、旋转翻转、换工具。

use std::sync::Arc;

use egui::{Pos2, Rect, pos2, vec2};
use image::RgbaImage;

use super::{CopyThen, Drag, Editor, Floating, FloatingOrigin, Tool};
use crate::app::{App, Dialog, Notice};
use crate::editor::history::Saved;
use crate::editor::stroke::Effect;
use crate::editor::{IRect, ops};
use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Xform {
    Cw,
    Ccw,
    R180,
    FlipH,
    FlipV,
}

pub(crate) fn irect_to_rect(r: IRect) -> Rect {
    Rect::from_min_max(pos2(r.x0 as f32, r.y0 as f32), pos2(r.x1 as f32, r.y1 as f32))
}

/// 浮动选区放下时的尺寸
fn float_size(f: &Floating) -> (u32, u32) {
    (f.rect.width().round().max(1.0) as u32, f.rect.height().round().max(1.0) as u32)
}

/// 浮动选区按当前大小的像素
fn float_pixels(f: &Floating) -> Arc<RgbaImage> {
    let (w, h) = float_size(f);
    if (w, h) == f.image.dimensions() { f.image.clone() } else { Arc::new(crate::editor::resample::resize_image(&f.image, w, h)) }
}

impl FloatingOrigin {
    fn commit(self, doc: &mut crate::editor::history::Doc) {
        match self {
            Self::Tiles(saved) => {
                doc.commit(saved, false);
            }
            Self::Canvas(original) => doc.commit_canvas(original),
        }
    }
}

impl App {
    /// 把进行中的东西定下来（保存、复制、裁剪、换工具之前）：涂抹、浮动选区、形状、文字
    pub(crate) fn edit_finalize(&mut self, ed: &mut Editor) {
        self.commit_stroke(ed);
        self.commit_floating(ed);
        self.commit_shape(ed);
        self.commit_text(ed);
    }

    /// 涂完一笔 / 框完一个框：记成一步
    pub(crate) fn commit_stroke(&mut self, ed: &mut Editor) {
        match ed.drag.take() {
            Some(Drag::Stroke(s) | Drag::RedactRect(_, s)) => {
                let effect = s.effect;
                if ed.doc.commit(s.finish(), effect.is_redact()) && let Effect::Solid([r, g, b]) = effect {
                    self.remember_color([r, g, b, 255]);
                }
            }
            other => ed.drag = other,
        }
    }

    /// 放下浮动选区（叠在图上），与拿起时清空原处一起记成一步
    pub(crate) fn commit_floating(&mut self, ed: &mut Editor) {
        let Some(f) = ed.floating.take() else { return };
        let img = float_pixels(&f);
        let (w, h) = (i64::from(ed.doc.width()), i64::from(ed.doc.height()));
        let (x, y) = (f.rect.min.x.round() as i64, f.rect.min.y.round() as i64);
        let c = |v: i64, m: i64| v.clamp(0, m) as u32;
        let dest = IRect::new(c(x, w), c(y, h), c(x + i64::from(img.width()), w), c(y + i64::from(img.height()), h));
        let mut origin = f.origin;
        if let FloatingOrigin::Tiles(saved) = &mut origin {
            saved.touch(&ed.doc.image, dest);
        }
        if !dest.is_empty() {
            ops::composite(ed.doc.image_mut(), &img, x, y);
            ed.doc.mark(dest);
        }
        origin.commit(&mut ed.doc);
        ed.sel = (!dest.is_empty()).then_some(dest);
    }

    /// 拿起选区里的像素（变成浮动选区），原处清空
    pub(crate) fn lift(&mut self, ed: &mut Editor) {
        let Some(r) = ed.sel else { return };
        let color = ed.clear_color(&self.settings);
        let (image, origin) = if r == ed.doc.full() {
            let cleared = RgbaImage::from_pixel(r.width(), r.height(), image::Rgba(color));
            let original = std::mem::replace(&mut ed.doc.image, Arc::new(cleared));
            (original.clone(), FloatingOrigin::Canvas(original))
        } else {
            let image = Arc::new(ops::extract(&ed.doc.image, r));
            let origin = self.selection_origin(ed, r);
            ops::fill_rect(ed.doc.image_mut(), r, color);
            (image, origin)
        };
        ed.doc.mark(r);
        ed.floating = Some(Floating { image, rect: irect_to_rect(r), origin, tex: None });
    }

    fn selection_origin(&self, ed: &Editor, r: IRect) -> FloatingOrigin {
        // 查看器已持有这份原图，清空选区时画布一定会分离。小选区仍用图块，节省撤销额度。
        if r.area() * 2 >= ed.doc.full().area()
            && self.decoded().is_some_and(|d| Arc::ptr_eq(d.first_image(), &ed.doc.image))
        {
            return FloatingOrigin::Canvas(ed.doc.image.clone());
        }
        let mut saved = Saved::default();
        saved.touch(&ed.doc.image, r);
        FloatingOrigin::Tiles(saved)
    }

    /// 撤销拿起 / 粘贴：恢复原样
    fn drop_floating(&mut self, ed: &mut Editor) {
        let Some(f) = ed.floating.take() else { return };
        let dirty = match f.origin {
            FloatingOrigin::Tiles(saved) if saved.is_empty() => return,
            FloatingOrigin::Tiles(saved) => saved.restore(ed.doc.image_mut()),
            FloatingOrigin::Canvas(original) => {
                ed.doc.image = original;
                ed.doc.full()
            }
        };
        ed.doc.mark(dirty);
    }

    pub(crate) fn edit_undo(&mut self, ed: &mut Editor) {
        if ed.drag.is_some() {
            return;
        }
        if ed.floating.is_some() {
            self.drop_floating(ed);
            ed.sel = None;
            return;
        }
        if ed.shape.take().is_some() {
            return;
        }
        // 还没确认的文字不要了；从图上拿起来的放回原处
        if ed.text.is_some() {
            self.drop_text(ed);
            return;
        }
        if ed.doc.undo() {
            self.after_history(ed);
        }
    }

    pub(crate) fn edit_redo(&mut self, ed: &mut Editor) {
        if ed.drag.is_some() {
            return;
        }
        self.edit_finalize(ed);
        if ed.doc.redo() {
            self.after_history(ed);
        }
    }

    fn after_history(&mut self, ed: &mut Editor) {
        self.cancel_crop(ed);
        let full = ed.doc.full();
        ed.sel = ed.sel.map(|s| s.intersect(&full)).filter(|s| !s.is_empty());
    }

    /// 剪切和退出都要等剪贴板确认写入，失败时仍能重试或另存。
    pub(crate) fn edit_copy(&mut self, ed: &mut Editor, then: CopyThen) {
        if ed.busy() || ed.drag.is_some() || (then == CopyThen::Cut && ed.sel.is_none() && ed.floating.is_none()) {
            return;
        }
        self.commit_shape(ed);
        self.commit_text(ed);
        let img = if then == CopyThen::Exit {
            ed.doc.image.clone()
        } else if let Some(f) = &ed.floating {
            float_pixels(f)
        } else if let Some(r) = ed.sel.filter(|r| *r != ed.doc.full()) {
            Arc::new(ops::extract(&ed.doc.image, r))
        } else {
            ed.doc.image.clone()
        };
        ed.copying = Some(then);
        self.spawn(move || Some(Notice::EditCopied(crate::clipboard::set_image(img))));
    }

    pub(crate) fn edit_copied(&mut self, ed: &mut Editor, result: Result<(), String>) {
        let Some(then) = ed.copying.take() else { return };
        let ok = result.is_ok();
        self.show_toast(crate::app::actions::copy_message(result));
        if !ok {
            ed.after = None;
            return;
        }
        let whole = then == CopyThen::Exit || (ed.floating.is_none() && ed.sel.is_none_or(|r| r == ed.doc.full()));
        ed.copied_rev = whole.then_some(ed.doc.rev);
        match then {
            CopyThen::Stay => {}
            CopyThen::Cut => self.edit_delete(ed),
            CopyThen::Exit => ed.leave = true,
        }
    }

    /// 删除选区：有透明通道时变透明，否则填辅色
    pub(crate) fn edit_delete(&mut self, ed: &mut Editor) {
        if ed.floating.is_none() && ed.sel == Some(ed.doc.full()) {
            self.lift(ed);
        }
        if let Some(f) = ed.floating.take() {
            // 拿起的：原处清空记成一步；粘贴的：直接丢掉
            f.origin.commit(&mut ed.doc);
            ed.sel = None;
            return;
        }
        let Some(r) = ed.sel.take() else { return };
        let origin = self.selection_origin(ed, r);
        let color = ed.clear_color(&self.settings);
        ops::fill_rect(ed.doc.image_mut(), r, color);
        ed.doc.mark(r);
        origin.commit(&mut ed.doc);
    }

    /// 粘贴（剪贴板 / 拖进来的图）：放成浮动选区；比画布大时先问要不要扩大画布
    pub(crate) fn edit_paste_image(&mut self, ed: &mut Editor, img: Arc<RgbaImage>) {
        self.edit_finalize(ed);
        if img.width() > ed.doc.width() || img.height() > ed.doc.height() {
            self.dialog = Some(Dialog::ExpandCanvas { image: img });
            return;
        }
        self.place_floating(ed, img, false);
    }

    /// 放下粘贴的图：at_origin 时放在左上角，否则放在看得见的区域中间
    pub(crate) fn place_floating(&mut self, ed: &mut Editor, image: Arc<RgbaImage>, at_origin: bool) {
        self.cancel_crop(ed);
        let (w, h) = (image.width() as f32, image.height() as f32);
        let (dw, dh) = (ed.doc.width() as f32, ed.doc.height() as f32);
        let min = if at_origin {
            Pos2::ZERO
        } else {
            let c = self.screen_to_image(ed, self.canvas.center());
            pos2((c.x - w / 2.0).clamp(0.0, (dw - w).max(0.0)).round(), (c.y - h / 2.0).clamp(0.0, (dh - h).max(0.0)).round())
        };
        ed.floating = Some(Floating { image, rect: Rect::from_min_size(min, vec2(w, h)), origin: FloatingOrigin::Tiles(Saved::default()), tex: None });
        ed.sel = None;
        ed.tool = Tool::Select;
    }

    /// 扩大画布以放下粘贴的图（左上角不动）
    pub(crate) fn expand_and_paste(&mut self, ed: &mut Editor, image: Arc<RgbaImage>) {
        let (ow, oh) = (ed.doc.width() as f32, ed.doc.height() as f32);
        let (nw, nh) = (image.width().max(ed.doc.width()), image.height().max(ed.doc.height()));
        let fill = ed.clear_color(&self.settings);
        let big = ops::expand(&ed.doc.image, nw, nh, fill);
        ed.doc.replace(big);
        let k = self.view.zoom / self.ctx.pixels_per_point();
        self.view.offset += vec2(nw as f32 - ow, nh as f32 - oh) * k / 2.0;
        self.place_floating(ed, image, true);
    }

    /// 裁剪到选区（Ctrl+Shift+X）：保持选区在屏幕上的位置
    pub(crate) fn edit_crop(&mut self, ed: &mut Editor) {
        if ed.crop.is_some() {
            self.apply_crop(ed);
            return;
        }
        self.edit_finalize(ed);
        let Some(r) = ed.sel.take() else {
            self.show_toast(tr().need_selection);
            self.switch_tool(ed, Tool::Select);
            return;
        };
        self.crop_to_rect(ed, r, 0.0);
    }

    /// 拉直与裁剪合为一次撤销，角度为零时直接提取原像素。
    pub(crate) fn crop_to_rect(&mut self, ed: &mut Editor, r: IRect, angle: f32) {
        let r = r.intersect(&ed.doc.full());
        if r.is_empty() || (angle == 0.0 && r == ed.doc.full()) {
            return;
        }
        let k = self.view.zoom / self.ctx.pixels_per_point();
        let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
        self.view.offset += vec2(cx - ed.doc.width() as f32 / 2.0, cy - ed.doc.height() as f32 / 2.0) * k;
        let img = crate::editor::straighten::render(&ed.doc.image, r, angle);
        ed.doc.replace(img);
    }

    /// 调整大小（高质量重采样）
    pub(crate) fn edit_resize(&mut self, ed: &mut Editor, w: u32, h: u32) {
        self.cancel_crop(ed);
        self.edit_finalize(ed);
        let (w, h) = (w.clamp(1, crate::decode::MAX_SIDE), h.clamp(1, crate::decode::MAX_SIDE));
        if (w, h) == (ed.doc.width(), ed.doc.height()) {
            return;
        }
        let img = crate::editor::resample::resize_image(&ed.doc.image, w, h);
        ed.doc.replace(img);
        ed.sel = None;
    }

    pub(crate) fn edit_transform(&mut self, ed: &mut Editor, x: Xform) {
        self.cancel_crop(ed);
        self.edit_finalize(ed);
        let src = &ed.doc.image;
        let img = match x {
            Xform::Cw => ops::rotate90(src),
            Xform::Ccw => ops::rotate270(src),
            Xform::R180 => ops::rotate180(src),
            Xform::FlipH => ops::flip_h(src),
            Xform::FlipV => ops::flip_v(src),
        };
        ed.doc.replace(img);
        ed.sel = None;
    }

    pub(crate) fn switch_tool(&mut self, ed: &mut Editor, tool: Tool) {
        if ed.tool == tool {
            return;
        }
        if tool == Tool::Crop {
            self.begin_crop(ed);
            return;
        }
        self.cancel_crop(ed);
        self.edit_finalize(ed);
        if tool != Tool::Select {
            ed.sel = None;
        }
        if tool == Tool::Picker {
            ed.prev_tool = ed.tool;
        }
        if tool == Tool::Text {
            // 系统字体在后台先加载好
            crate::decode::extra::preload_fontdb();
        }
        ed.tool = tool;
    }

    pub(crate) fn edit_select_all(&mut self, ed: &mut Editor) {
        self.cancel_crop(ed);
        self.edit_finalize(ed);
        ed.tool = Tool::Select;
        ed.sel = Some(ed.doc.full());
    }

    /// 屏幕坐标 → 图片像素坐标（编辑时没有旋转）
    pub(crate) fn screen_to_image(&self, ed: &Editor, p: Pos2) -> Pos2 {
        let size = vec2(ed.doc.width() as f32, ed.doc.height() as f32);
        self.view.to_image(self.canvas, self.ctx.pixels_per_point(), size, p)
    }

    /// 图片像素坐标 → 屏幕坐标
    pub(crate) fn image_to_screen(&self, ed: &Editor, p: Pos2) -> Pos2 {
        let ppp = self.ctx.pixels_per_point();
        let size = vec2(ed.doc.width() as f32, ed.doc.height() as f32);
        let r = self.view.image_rect(self.canvas, ppp, size);
        r.min + p.to_vec2() * self.view.zoom / ppp
    }
}
