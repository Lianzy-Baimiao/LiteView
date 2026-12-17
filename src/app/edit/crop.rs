//! 独立的裁剪预览：调整边界不拿起、缩放或复制图片像素。

use egui::{Color32, CursorIcon, Painter, Pos2, Rect, Stroke, vec2};

use super::ops::irect_to_rect;
use super::pointer::handles;
use super::{Drag, Editor, Tool};
use crate::app::App;
use crate::editor::IRect;
use crate::editor::crop::{self, Ratio};
use crate::i18n::tr;

// 相邻两个 90° 快速旋转方向各覆盖一半，组合后可以转到任意角度。
const MAX_ANGLE: f32 = 45.0;

pub(crate) struct Crop {
    pub rect: IRect,
    pub angle: f32,
    trim: bool,
    // 用上一次手动调整的框计算拉直范围，避免反复移动滑块导致累积缩小。
    pub(super) manual: IRect,
}

impl Crop {
    pub(super) fn new(rect: IRect) -> Self {
        Self { rect, manual: rect, angle: 0.0, trim: true }
    }

    pub(super) fn bounds(&self, full: IRect, ratio: Option<f32>) -> IRect {
        if self.trim {
            crate::editor::straighten::bounds(full.width(), full.height(), self.angle, ratio)
        } else {
            full
        }
    }

    fn update(&mut self, full: IRect, ratio: Option<f32>) {
        let bounds = self.bounds(full, ratio);
        let fitted = crop::fit(IRect::full(self.manual.width().min(bounds.width()), self.manual.height().min(bounds.height())), ratio);
        let (w, h) = (fitted.width(), fitted.height());
        let x = ((self.manual.x0 + self.manual.x1 - w) / 2).clamp(bounds.x0, bounds.x1 - w);
        let y = ((self.manual.y0 + self.manual.y1 - h) / 2).clamp(bounds.y0, bounds.y1 - h);
        self.rect = IRect::from_size(x, y, w, h);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum CropAction {
    New(Pos2),
    Move(Pos2),
    Corner(usize),
}

/// 与绘制一致，只命中四个角；小框优先使用最近的角。
fn hit_corner(rect: Rect, point: Pos2) -> Option<usize> {
    let points = handles(rect);
    [0, 2, 4, 6].into_iter()
        .map(|i| (i, points[i].distance_sq(point)))
        .filter(|(_, distance)| *distance <= 8.0 * 8.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn ratio_label(ratio: Ratio) -> &'static str {
    match ratio {
        Ratio::Custom(_) => tr().crop_custom,
        Ratio::Free => tr().crop_free,
        Ratio::Original => tr().crop_original,
        Ratio::Square => "1:1",
        Ratio::Photo => "3:2",
        Ratio::PhotoPortrait => "2:3",
        Ratio::Portrait => "3:4",
        Ratio::Landscape => "4:3",
        Ratio::Wide => "16:9",
        Ratio::Tall => "9:16",
    }
}

fn angle_step(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let palette = crate::ui::theme::palette(ui.ctx());
    let button = egui::Button::new(egui::RichText::new(label).strong().color(palette.accent))
        .min_size(vec2(44.0, 28.0))
        .stroke(Stroke::new(1.0, palette.accent));
    ui.add_enabled(enabled, button).clicked()
}

fn angle_slider(ui: &mut egui::Ui, angle: &mut f32, label: egui::Id) {
    // egui 用 inactive.bg_fill 画轨道，按钮主题的透明底会让整条轨道消失。
    ui.scope(|ui| {
        let palette = crate::ui::theme::palette(ui.ctx());
        ui.spacing_mut().slider_width = 140.0;
        ui.spacing_mut().slider_rail_height = 4.0;
        ui.spacing_mut().interact_size.y = 22.0;
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.bg_fill = palette.text_weak;
        for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
            state.fg_stroke = Stroke::new(2.5, palette.surface);
        }
        widgets.hovered.bg_fill = palette.accent;
        widgets.active.bg_fill = palette.accent;
        // 中心留给地平线微调，越靠近两端角度变化越快。
        let slider = egui::Slider::new(angle, -MAX_ANGLE..=MAX_ANGLE)
            .logarithmic(true).smallest_positive(0.1)
            .step_by(0.1).fixed_decimals(1).show_value(false)
            .trailing_fill(true).handle_shape(egui::style::HandleShape::Circle);
        ui.add(slider).labelled_by(label);
    });
}

impl App {
    pub(crate) fn begin_crop(&mut self, ed: &mut Editor) {
        self.edit_finalize(ed);
        ed.drag = None;
        let rect = ed.sel.take().map(|r| r.intersect(&ed.doc.full())).filter(|r| !r.is_empty()).unwrap_or(ed.doc.full());
        ed.crop = Some(Crop::new(crop::fit(rect, ed.crop_ratio.resolve(ed.doc.width(), ed.doc.height()))));
        ed.tool = Tool::Crop;
    }

    /// 每次点击预设（包括当前比例）都从整张图片计算最大范围。
    fn set_crop_ratio(&mut self, ed: &mut Editor, ratio: Ratio) {
        if ed.crop.is_none() {
            self.begin_crop(ed);
        }
        ed.crop_ratio = ratio;
        let crop = ed.crop.as_mut().unwrap();
        crop.manual = ed.doc.full();
        crop.update(ed.doc.full(), ratio.resolve(ed.doc.width(), ed.doc.height()));
        ed.drag = None;
    }

    pub(crate) fn cancel_crop(&mut self, ed: &mut Editor) {
        ed.crop = None;
        if matches!(ed.drag, Some(Drag::Crop { .. })) {
            ed.drag = None;
        }
        if ed.tool == Tool::Crop {
            ed.tool = Tool::Select;
        }
    }

    pub(crate) fn apply_crop(&mut self, ed: &mut Editor) {
        let Some(crop) = ed.crop.take() else { return };
        self.cancel_crop(ed);
        self.crop_to_rect(ed, crop.rect, crop.angle);
    }

    pub(crate) fn crop_props(&mut self, ui: &mut egui::Ui, ed: &mut Editor) {
        let t = tr();
        let weak = crate::ui::theme::palette(ui.ctx()).text_weak;
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.add_enabled_ui(!ed.busy(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding = vec2(8.0, 4.0);
                ui.label(t.crop_ratio).on_hover_text(t.crop_hint);
                for ratio in Ratio::ALL.into_iter().chain([Ratio::Custom(self.settings.custom_crop)]) {
                    let selected = ed.crop.is_some() && ed.crop_ratio == ratio;
                    if ui.selectable_label(selected, ratio_label(ratio)).clicked() {
                        self.set_crop_ratio(ed, ratio);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ed.crop.is_some() {
                    if ui.button(t.crop_apply).on_hover_text("Enter").clicked() {
                        self.apply_crop(ed);
                    } else if ui.button(t.crop_cancel).on_hover_text("Esc").clicked() {
                        self.cancel_crop(ed);
                    }
                    if let Some(crop) = &mut ed.crop {
                        let previous = (crop.angle, crop.trim);
                        let label = ui.label(t.straighten);
                        // 两个步进按钮紧贴滑杆，数值位数变化时点击位置保持固定。
                        ui.allocate_ui_with_layout(vec2(236.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if angle_step(ui, "−1°", crop.angle > -MAX_ANGLE) {
                                crop.angle -= 1.0;
                            }
                            angle_slider(ui, &mut crop.angle, label.id);
                            if angle_step(ui, "+1°", crop.angle < MAX_ANGLE) {
                                crop.angle += 1.0;
                            }
                        });
                        ui.add(egui::DragValue::new(&mut crop.angle).range(-MAX_ANGLE..=MAX_ANGLE).speed(0.1).fixed_decimals(1).suffix("°"));
                        if ui.button(t.reset_angle).clicked() {
                            crop.angle = 0.0;
                        }
                        ui.checkbox(&mut crop.trim, t.trim_edges);
                        crop.angle = (crop.angle.clamp(-MAX_ANGLE, MAX_ANGLE) * 10.0).round() / 10.0;
                        if previous != (crop.angle, crop.trim) {
                            crop.update(ed.doc.full(), ed.crop_ratio.resolve(ed.doc.width(), ed.doc.height()));
                        }
                    }
                } else {
                    if ui.link(t.p_select_all).clicked() {
                        self.edit_select_all(ed);
                    }
                    if ed.sel.is_some() && ui.link(t.t_crop).clicked() {
                        self.edit_crop(ed);
                    }
                    ui.label(egui::RichText::new(t.p_select_hint).size(13.0).color(weak));
                }
            });
            if ed.crop.is_some() && matches!(ed.crop_ratio, Ratio::Custom(_)) {
                let mut pair = self.settings.custom_crop;
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::DragValue::new(&mut pair[0]).range(1..=u16::MAX));
                    ui.label(":");
                    ui.add(egui::DragValue::new(&mut pair[1]).range(1..=u16::MAX));
                    if ui.button(t.crop_swap).clicked() {
                        pair.swap(0, 1);
                    }
                });
                if pair != self.settings.custom_crop {
                    self.settings.custom_crop = pair;
                    self.set_crop_ratio(ed, Ratio::Custom(pair));
                }
            }
        });
    }

    fn crop_screen_rect(&self, ed: &Editor, rect: IRect) -> Rect {
        let rect = irect_to_rect(rect);
        Rect::from_min_max(self.image_to_screen(ed, rect.min), self.image_to_screen(ed, rect.max))
    }

    pub(crate) fn crop_press(&mut self, ed: &mut Editor, point: Pos2, screen: Pos2) {
        let Some(crop) = &ed.crop else { return };
        let from = crop.rect;
        let action = if let Some(index) = hit_corner(self.crop_screen_rect(ed, from), screen) {
            CropAction::Corner(index)
        } else if irect_to_rect(from).contains(point) {
            CropAction::Move(point)
        } else if irect_to_rect(crop.bounds(ed.doc.full(), ed.crop_ratio.resolve(ed.doc.width(), ed.doc.height()))).contains(point) {
            CropAction::New(point)
        } else {
            return;
        };
        ed.drag = Some(Drag::Crop { from, action });
    }

    pub(crate) fn crop_drag(&mut self, ed: &mut Editor, point: Pos2, shift: bool) {
        let Some(Drag::Crop { from, action }) = ed.drag else { return };
        let Some(crop) = &mut ed.crop else { return };
        let ratio = ed.crop_ratio.resolve(ed.doc.width(), ed.doc.height());
        let bounds = crop.bounds(ed.doc.full(), ratio);
        let (w, h) = (bounds.width(), bounds.height());
        let origin = vec2(bounds.x0 as f32, bounds.y0 as f32);
        let local = point - origin;
        let start = IRect::from_size(from.x0 - bounds.x0, from.y0 - bounds.y0, from.width(), from.height());
        let ratio = ratio.or(shift.then_some(1.0));
        let rect = match action {
            CropAction::New(anchor) if anchor.distance_sq(point) < 1.0 => start,
            CropAction::New(anchor) => crop::draw((anchor.x - origin.x, anchor.y - origin.y), (local.x, local.y), ratio, w, h),
            CropAction::Move(grab) => crop::translate(start, (point.x - grab.x, point.y - grab.y), w, h),
            CropAction::Corner(index) => crop::resize(start, index, (local.x, local.y), ratio, w, h),
        };
        crop.rect = IRect::from_size(rect.x0 + bounds.x0, rect.y0 + bounds.y0, rect.width(), rect.height());
    }

    pub(crate) fn crop_overlay(&self, painter: &Painter, ed: &Editor) {
        let Some(crop) = &ed.crop else { return };
        let frame = self.crop_screen_rect(ed, crop.rect);
        for part in ed.doc.full().subtract(&crop.rect) {
            painter.rect_filled(self.crop_screen_rect(ed, part), 0.0, Color32::from_black_alpha(150));
        }
        let grid = Stroke::new(1.0, Color32::from_white_alpha(100));
        for third in [1.0 / 3.0, 2.0 / 3.0] {
            let x = frame.left() + frame.width() * third;
            let y = frame.top() + frame.height() * third;
            painter.line_segment([egui::pos2(x, frame.top()), egui::pos2(x, frame.bottom())], grid);
            painter.line_segment([egui::pos2(frame.left(), y), egui::pos2(frame.right(), y)], grid);
        }
        super::canvas::dashed_rect(painter, frame);
        let points = handles(frame);
        for index in [0, 2, 4, 6] {
            let rect = Rect::from_center_size(points[index], vec2(9.0, 9.0));
            painter.rect_filled(rect, 1.0, Color32::WHITE);
            painter.rect_stroke(rect, 1.0, Stroke::new(1.0, Color32::from_gray(40)), egui::StrokeKind::Inside);
        }
    }

    pub(crate) fn crop_cursor(&self, ed: &Editor, point: Pos2) -> CursorIcon {
        let Some(crop) = &ed.crop else { return CursorIcon::Crosshair };
        let rect = self.crop_screen_rect(ed, crop.rect);
        match hit_corner(rect, point) {
            Some(0 | 4) => CursorIcon::ResizeNwSe,
            Some(_) => CursorIcon::ResizeNeSw,
            None if rect.contains(point) => CursorIcon::Move,
            None => CursorIcon::Crosshair,
        }
    }
}
