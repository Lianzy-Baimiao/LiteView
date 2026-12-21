//! 编辑模式的画布：图片、选区与控制点、浮动选区、打码画笔的圆圈光标；右键菜单；光标形状。

use crate::shortcuts::Action;
use egui::{Color32, CursorIcon, Painter, Pos2, Rect, Sense, Shape, Stroke, Vec2, vec2};

use super::pointer::{handles, hit_handle};
use super::{Drag, Editor, Tool};
use crate::app::App;
use crate::i18n::tr;
use crate::ui::theme;
use crate::viewer::texture::{self, Tile, paint_checker};
use crate::viewer::view::{View, WHEEL_STEP, snap, wheel_lines};

/// 黑白两色的虚线框：在任何背景上都看得见
pub(crate) fn dashed_rect(painter: &Painter, r: Rect) {
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    painter.add(Shape::line(pts.to_vec(), Stroke::new(1.0, Color32::WHITE)));
    painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, Color32::BLACK), 4.0, 4.0));
}

pub(crate) fn paint_handles(painter: &Painter, r: Rect) {
    for h in handles(r) {
        let b = Rect::from_center_size(h, Vec2::splat(7.0));
        painter.rect_filled(b, 1.0, Color32::WHITE);
        painter.rect_stroke(b, 1.0, Stroke::new(1.0, Color32::from_gray(40)), egui::StrokeKind::Inside);
    }
}

/// 黑白双色描边的圆圈
fn ring(painter: &Painter, c: Pos2, r: f32) {
    painter.circle_stroke(c, r + 0.75, Stroke::new(1.5, Color32::from_black_alpha(200)));
    painter.circle_stroke(c, r - 0.25, Stroke::new(1.0, Color32::WHITE));
}

pub(crate) enum FloatingTexture {
    Single(egui::TextureHandle),
    Visible(Vec<Tile>),
}

impl FloatingTexture {
    fn new(ctx: &egui::Context, img: &image::RgbaImage) -> Self {
        let max = ctx.input(|i| i.max_texture_side) as u32;
        if texture::use_visible_tiles(img) && img.width().max(img.height()) <= max {
            return Self::Visible(Vec::new());
        }
        let mut small: Option<image::RgbaImage> = None;
        while let Some(s) = small.as_ref().or(Some(img)).filter(|s| s.width() > max || s.height() > max) {
            small = Some(crate::decode::halve(s));
        }
        let src = small.as_ref().unwrap_or(img);
        Self::Single(ctx.load_texture("edit-floating", texture::region(src, 0, 0, src.width(), src.height()), egui::TextureOptions::LINEAR))
    }

    fn paint(&mut self, painter: &Painter, img: &image::RgbaImage, rect: Rect) {
        match self {
            Self::Single(tex) => {
                painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
            Self::Visible(tiles) => {
                let area = texture::visible_pixels(rect, painter.clip_rect(), Default::default(), img.width(), img.height());
                texture::sync_visible_tiles(tiles, painter.ctx(), "edit-floating", img, area, false);
                texture::paint_tiles(painter, tiles, img.dimensions(), rect, Default::default());
            }
        }
    }
}

impl App {
    /// 当前工具的圆圈直径（图片像素）；不是画笔类工具时 None
    fn brush_diameter(&self, ed: &Editor) -> Option<f32> {
        let s = &self.settings;
        Some(match ed.tool {
            Tool::Redact if s.redact_mode == crate::settings::RedactMode::Brush => ed.redact_params(s).3 as f32,
            Tool::Pencil => s.pencil_size as f32,
            Tool::Brush => s.paint_size as f32,
            Tool::Eraser => s.eraser_size as f32,
            _ => return None,
        })
    }

    pub(crate) fn edit_canvas(&mut self, ui: &mut egui::Ui, ed: &mut Editor) -> Option<Action> {
        let ctx = ui.ctx().clone();
        let p = theme::palette(&ctx);
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, p.canvas);
        let dims = (ed.doc.width(), ed.doc.height());
        if dims != ed.dims {
            ed.dims = dims;
            self.shown = Some(crate::app::Shown { width: dims.0, height: dims.1, has_alpha: true, translucent: false });
            if self.view.fitted {
                self.pending_reset = true;
            }
        }
        let size = vec2(dims.0 as f32, dims.1 as f32);
        let img_rect = self.update_view(&ctx, rect, size, crate::settings::FitMode::Fit);
        paint_checker(&ctx, ui.painter(), img_rect, p.checker);
        ed.tex.sync(&mut ed.doc);
        let nearest = self.settings.nearest_above as f32 / 100.0;
        let settled = !self.view.animating();
        let angle = ed.crop.as_ref().map_or(0.0, |crop| crop.angle);
        let painter = ui.painter().with_clip_rect(rect.intersect(img_rect));
        ed.tex.paint(&ctx, &painter, &ed.doc.image, img_rect, self.view.zoom, nearest, settled, angle);
        let resp = ui.interact(rect, ui.id().with("edit-canvas"), Sense::click_and_drag());
        self.edit_wheel(&ctx, &resp, size);
        let allow_shortcuts = !ed.popup_was_open && !ed.busy() && !self.modal_open() && !ctx.egui_wants_keyboard_input() && ed.text.is_none();
        let action = if allow_shortcuts && ed.drag.is_none() {
            self.settings.shortcuts.mouse_action(crate::shortcuts::Mode::Edit, &resp)
        } else {
            None
        };
        self.edit_pointer(&ctx, &resp, ed, allow_shortcuts);
        self.edit_overlay(&ctx, ui.painter(), ed);
        self.crop_overlay(ui.painter(), ed);
        self.edit_cursor(&ctx, &resp, ed);
        if action.is_none() && !ed.busy() && matches!(ed.tool, Tool::Select | Tool::Redact) && ed.drag.is_none() {
            let mut popup = egui::Popup::context_menu(&resp);
            if resp.secondary_clicked() {
                popup = popup.close_behavior(egui::PopupCloseBehavior::IgnoreClicks);
            }
            popup.show(|ui| self.edit_menu(ui, ed));
        }
        if !self.first_paint_logged {
            self.first_paint_logged = true;
        }
        action
    }

    /// 滚轮缩放（编辑时滚轮总是缩放）
    fn edit_wheel(&mut self, ctx: &egui::Context, resp: &egui::Response, size: Vec2) {
        if !resp.hovered() {
            return;
        }
        let mut factor = 1.0f32;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::MouseWheel { unit, delta, .. } => {
                        factor *= WHEEL_STEP.powf(wheel_lines(*unit, delta.y, self.settings.reverse_zoom));
                    }
                    egui::Event::Zoom(z) => factor *= z,
                    _ => {}
                }
            }
        });
        if (factor - 1.0).abs() > 1e-4 {
            let anchor = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(self.canvas.center());
            let fit = View::fit_zoom(crate::settings::FitMode::Fit, self.canvas.size(), ctx.pixels_per_point(), size);
            let from = self.view.target_zoom();
            let to = snap(from, from * factor, &[1.0, fit]);
            self.view.zoom_to(to, anchor, self.settings.smooth_zoom, self.canvas);
            self.show_zoom();
            ctx.request_repaint();
        }
    }

    /// 叠加层：浮动选区、选区、框选打码的框、圆圈光标、调整大小时的提示
    fn edit_overlay(&mut self, ctx: &egui::Context, painter: &Painter, ed: &mut Editor) {
        let to_screen = |ed: &Editor, r: Rect| Rect::from_min_max(self.image_to_screen(ed, r.min), self.image_to_screen(ed, r.max));
        if let Some(sr) = ed.floating.as_ref().map(|f| to_screen(ed, f.rect))
            && let Some(f) = &mut ed.floating
        {
            let tex = f.tex.get_or_insert_with(|| FloatingTexture::new(ctx, &f.image));
            tex.paint(painter, &f.image, sr);
            dashed_rect(painter, sr);
            paint_handles(painter, sr);
        } else if let Some(s) = ed.sel {
            let sr = to_screen(ed, super::ops::irect_to_rect(s));
            dashed_rect(painter, sr);
            if ed.tool == Tool::Select {
                paint_handles(painter, sr);
            }
        }
        if let Some(Drag::RedactRect(a, _)) = &ed.drag
            && let Some(c) = ed.cursor
        {
            let r = super::pointer::select_rect(*a, c, false, ed.doc.width(), ed.doc.height());
            dashed_rect(painter, to_screen(ed, super::ops::irect_to_rect(r)));
        }
        self.shape_overlay(ctx, painter, ed);
        self.text_ui(ctx, painter, ed);
        let k = self.view.zoom / ctx.pixels_per_point();
        if let (Some(d), Some(c)) = (self.brush_diameter(ed), ed.cursor) {
            let r = (d * k / 2.0).max(1.0);
            let center = self.image_to_screen(ed, c);
            ring(painter, center, r);
            if r < 4.0 {
                painter.line_segment([center - vec2(6.0, 0.0), center + vec2(6.0, 0.0)], Stroke::new(1.0, Color32::from_black_alpha(160)));
                painter.line_segment([center - vec2(0.0, 6.0), center + vec2(0.0, 6.0)], Stroke::new(1.0, Color32::from_black_alpha(160)));
            }
        }
        if let (Some(at), Some(d)) = (ed.size_hint, self.brush_diameter(ed)) {
            let age = at.elapsed().as_secs_f32();
            if age < 0.8 {
                let c = self.canvas.center();
                ring(painter, c, (d * k / 2.0).max(1.0));
                let p = theme::palette(ctx);
                painter.text(c, egui::Align2::CENTER_CENTER, format!("{d:.0} px"), egui::FontId::proportional(14.0), p.text);
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            } else {
                ed.size_hint = None;
            }
        }
        if ed.busy() {
            let p = theme::palette(ctx);
            let c = self.canvas.center();
            let status = if ed.saving { tr().saving } else { tr().copying };
            painter.text(c, egui::Align2::CENTER_CENTER, status, egui::FontId::proportional(15.0), p.text);
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn edit_cursor(&mut self, ctx: &egui::Context, resp: &egui::Response, ed: &Editor) {
        if !resp.hovered() && ed.drag.is_none() {
            return;
        }
        let pos = ctx.input(|i| i.pointer.hover_pos()).unwrap_or_default();
        let icon = match &ed.drag {
            Some(Drag::Crop { action: super::crop::CropAction::Corner(index), .. }) => handle_cursor(*index),
            Some(Drag::Crop { action: super::crop::CropAction::Move(_), .. }) => CursorIcon::Move,
            Some(Drag::Pan(_)) => CursorIcon::Grabbing,
            Some(Drag::Move { .. }) => CursorIcon::Move,
            Some(Drag::Handle { index, .. }) => handle_cursor(*index),
            Some(Drag::ShapeEdit { handle: None, .. } | Drag::TextMove { .. }) => CursorIcon::Move,
            Some(Drag::TextWidth { .. }) => CursorIcon::ResizeHorizontal,
            _ if ctx.input(|i| i.key_down(egui::Key::Space)) => CursorIcon::Grab,
            _ if self.brush_diameter(ed).is_some() => CursorIcon::None,
            _ if ed.tool == Tool::Shape => match self.shape_hit(ed, pos) {
                Some(super::paint::ShapeHit::Handle(i)) if !matches!(self.settings.shape, crate::settings::ShapeKind::Line | crate::settings::ShapeKind::Arrow) => handle_cursor(i),
                Some(super::paint::ShapeHit::Handle(_)) => CursorIcon::Crosshair,
                Some(super::paint::ShapeHit::Body) => CursorIcon::Move,
                None => CursorIcon::Crosshair,
            },
            _ => match ed.tool {
                Tool::Crop => self.crop_cursor(ed, pos),
                Tool::Select => {
                    let float = ed.floating.as_ref().map(|f| f.rect).or(ed.sel.map(super::ops::irect_to_rect));
                    match float {
                        Some(r) => {
                            let sr = Rect::from_min_max(self.image_to_screen(ed, r.min), self.image_to_screen(ed, r.max));
                            match hit_handle(sr, pos) {
                                Some(i) => handle_cursor(i),
                                None if sr.contains(pos) => CursorIcon::Move,
                                None => CursorIcon::Crosshair,
                            }
                        }
                        None => CursorIcon::Crosshair,
                    }
                }
                // 文本框两侧：拉宽；上下边：拖动；写进图里、还能拿起来的文字：拖动
                Tool::Text => match self.text_hit(ed, pos, self.screen_to_image(ed, pos)) {
                    Some(Drag::TextWidth { .. }) => CursorIcon::ResizeHorizontal,
                    Some(_) => CursorIcon::Move,
                    None if ed.text.is_none() && ed.text_at(self.screen_to_image(ed, pos)).is_some() => CursorIcon::Move,
                    None => CursorIcon::Text,
                },
                _ => CursorIcon::Crosshair,
            },
        };
        ctx.set_cursor_icon(icon);
    }

    /// 选择、打码工具下的右键菜单
    fn edit_menu(&mut self, ui: &mut egui::Ui, ed: &mut Editor) {
        ui.set_min_width(200.0);
        let t = tr();
        let has_sel = ed.sel.is_some() || ed.floating.is_some();
        let item = |ui: &mut egui::Ui, text: &str, sc: String, on: bool| ui.add_enabled(on, egui::Button::new(text).shortcut_text(sc)).clicked();
        if item(ui, t.copy_image, self.settings.shortcuts.edit(Action::Copy), true) {
            self.edit_copy(ed, super::CopyThen::Stay);
            ui.close();
        }
        if item(ui, t.cut, self.settings.shortcuts.edit(Action::Cut), has_sel) {
            self.edit_copy(ed, super::CopyThen::Cut);
            ui.close();
        }
        if item(ui, t.paste, self.settings.shortcuts.edit(Action::Paste), true) {
            self.edit_paste();
            ui.close();
        }
        ui.separator();
        if item(ui, t.t_crop, self.settings.shortcuts.edit(Action::CropSelection), has_sel) {
            self.edit_crop(ed);
            ui.close();
        }
        if item(ui, t.p_select_all, self.settings.shortcuts.edit(Action::SelectAll), true) {
            self.edit_select_all(ed);
            ui.close();
        }
        if item(ui, t.delete_sel, self.settings.shortcuts.edit(Action::DeleteSelection), has_sel) {
            self.edit_delete(ed);
            ui.close();
        }
        ui.separator();
        if item(ui, t.undo, self.settings.shortcuts.edit(Action::Undo), ed.doc.can_undo() || ed.floating.is_some()) {
            self.edit_undo(ed);
            ui.close();
        }
    }

    /// [ ] 调整当前工具的大小（约 10%），在画布中央短暂显示
    pub(crate) fn adjust_size(&mut self, ed: &mut Editor, up: bool) {
        let step = |v: u32, lo: u32, hi: u32| {
            let d = (v as f32 * 0.1).round().max(1.0) as u32;
            if up { (v + d).min(hi) } else { v.saturating_sub(d).max(lo) }
        };
        let s = &mut self.settings;
        match ed.tool {
            Tool::Redact => {
                let cur = ed.redact_params(s).3;
                s.brush_size = Some(step(cur, 4, 1000));
            }
            Tool::Pencil => s.pencil_size = step(s.pencil_size, 1, 100),
            Tool::Brush => s.paint_size = step(s.paint_size, 1, 100),
            Tool::Eraser => s.eraser_size = step(s.eraser_size, 2, 400),
            Tool::Shape => s.shape_width = step(s.shape_width, 1, 100),
            Tool::Text => s.text_size = step(s.text_size, 6, 400),
            _ => return,
        }
        ed.size_hint = Some(std::time::Instant::now());
    }
}

fn handle_cursor(i: usize) -> CursorIcon {
    match i {
        0 | 4 => CursorIcon::ResizeNwSe,
        2 | 6 => CursorIcon::ResizeNeSw,
        1 | 5 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeHorizontal,
    }
}
