//! 编辑工具栏（只有图标，悬停提示「名称 + 快捷键」）：撤销重做 ｜ 选择 裁剪 调整大小 旋转 ｜ 画图工具 ｜ 打码 ｜ 颜色 ｜ 取消 完成。

use crate::shortcuts::Action;
use egui::containers::menu::MenuButton;
use egui::{Align, Layout, Popup, vec2};

use super::ops::Xform;
use super::{Editor, SaveThen, Tool};
use crate::app::App;
use crate::i18n::tr;
use crate::settings::ShapeKind;
use crate::ui::icons::Icon;
use crate::ui::widgets;

impl App {
    pub(crate) fn edit_toolbar(&mut self, ui: &mut egui::Ui, ed: &mut Editor) {
        let t = tr();
        ui.spacing_mut().item_spacing.x = 2.0;
        let on = !ed.saving;
        // 窗口变窄：先把画图工具收进下拉，再去掉撤销 / 重做按钮（Ctrl+Z / Ctrl+Y、右键菜单还在）
        let width = ui.available_width();
        let compact = width < 860.0;
        if width >= 620.0 {
            if widgets::icon_button(ui, Icon::Undo, t.undo, &self.settings.shortcuts.edit(Action::Undo), on && (ed.doc.can_undo() || ed.floating.is_some())).clicked() {
                self.edit_undo(ed);
            }
            if widgets::icon_button(ui, Icon::Redo, t.redo, &self.settings.shortcuts.edit(Action::Redo), on && ed.doc.can_redo()).clicked() {
                self.edit_redo(ed);
            }
            widgets::separator(ui);
        }
        let tool = |app: &mut Self, ui: &mut egui::Ui, ed: &mut Editor, icon: Icon, tip: &str, action: Action, tl: Tool| {
            if widgets::icon_button_ex(ui, icon, tip, &app.settings.shortcuts.edit(action), on, ed.tool == tl, None).clicked() {
                app.switch_tool(ed, tl);
            }
        };
        tool(self, ui, ed, Icon::Select, t.t_select, Action::Select, Tool::Select);
        tool(self, ui, ed, Icon::Crop, t.t_crop_tool, Action::Crop, Tool::Crop);
        if widgets::icon_button(ui, Icon::Resize, t.t_resize, &self.settings.shortcuts.edit(Action::Resize), on).clicked() {
            self.open_resize(ed);
        }
        let rot = widgets::icon_button(ui, Icon::RotateCw, t.t_rotate, "", on);
        Popup::menu(&rot).show(|ui| {
            ui.set_min_width(180.0);
            for (x, label, sc) in [
                (Xform::Cw, t.rotate_cw, self.settings.shortcuts.edit(Action::RotateCw)),
                (Xform::Ccw, t.rotate_ccw, self.settings.shortcuts.edit(Action::RotateCcw)),
                (Xform::R180, t.rotate_180, String::new()),
                (Xform::FlipH, t.flip_h, String::new()),
                (Xform::FlipV, t.flip_v, String::new()),
            ] {
                if ui.add(egui::Button::new(label).shortcut_text(sc)).clicked() {
                    self.edit_transform(ed, x);
                    ui.close();
                }
            }
        });
        widgets::separator(ui);
        let shape_icon = match self.settings.shape {
            ShapeKind::Line => Icon::Line,
            ShapeKind::Arrow => Icon::Arrow,
            ShapeKind::Rect => Icon::Rect,
            ShapeKind::RoundRect => Icon::RoundRect,
            ShapeKind::Ellipse => Icon::Ellipse,
        };
        let paint = [
            (Icon::Pencil, t.t_pencil, Action::Pencil, Tool::Pencil),
            (Icon::Brush, t.t_brush, Action::Brush, Tool::Brush),
            (Icon::Eraser, t.t_eraser, Action::Eraser, Tool::Eraser),
            (Icon::Fill, t.t_fill, Action::Fill, Tool::Fill),
            (Icon::Picker, t.t_picker, Action::Picker, Tool::Picker),
            (Icon::Text, t.t_text, Action::Text, Tool::Text),
            (shape_icon, t.t_shape, Action::Shape, Tool::Shape),
        ];
        if compact {
            // 窗口窄：画图工具收进一个下拉
            let cur = paint.iter().find(|p| p.3 == ed.tool);
            let icon = cur.map_or(Icon::Pencil, |p| p.0);
            let r = widgets::icon_button_ex(ui, icon, t.more, "", on, cur.is_some(), None);
            Popup::menu(&r).show(|ui| {
                ui.set_min_width(170.0);
                for (icon, tip, key, tl) in paint {
                    let img = egui::Image::new((crate::ui::icons::texture(ui.ctx(), icon, 16.0).id(), vec2(16.0, 16.0))).tint(crate::ui::theme::palette(ui.ctx()).text);
                    if ui.add(egui::Button::image_and_text(img, tip).shortcut_text(self.settings.shortcuts.edit(key)).selected(ed.tool == tl)).clicked() {
                        self.switch_tool(ed, tl);
                        ui.close();
                    }
                }
            });
        } else {
            for (icon, tip, key, tl) in paint {
                tool(self, ui, ed, icon, tip, key, tl);
            }
        }
        widgets::separator(ui);
        // 打码单独一组，选中时用强调色底
        if widgets::accent_icon_button(ui, Icon::Mosaic, t.t_redact, &self.settings.shortcuts.edit(Action::Redact), on, ed.tool == Tool::Redact).clicked() {
            self.switch_tool(ed, Tool::Redact);
        }
        widgets::separator(ui);
        self.color_swatches(ui, ed);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.done_cancel(ui, ed));
    }

    /// 右边：完成（旁边的下拉：另存为、复制到剪贴板并退出）、取消
    fn done_cancel(&mut self, ui: &mut egui::Ui, ed: &mut Editor) {
        let t = tr();
        let on = !ed.saving;
        ui.spacing_mut().item_spacing.x = 2.0;
        let tex = crate::ui::icons::texture(ui.ctx(), Icon::Dropdown, 16.0);
        let img = egui::Image::new((tex.id(), vec2(16.0, 16.0))).tint(crate::ui::theme::palette(ui.ctx()).text);
        let more = ui.add_enabled(on, egui::Button::image(img).min_size(vec2(24.0, 32.0)).frame_when_inactive(false)).on_hover_text(tr().more);
        Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            ui.set_min_width(200.0);
            if ui.add(egui::Button::new(t.save_as).shortcut_text(self.settings.shortcuts.edit(Action::SaveAs))).clicked() {
                ui.close();
                self.edit_save_as(ed, SaveThen::Exit);
            }
            if ui.button(t.copy_and_exit).clicked() {
                ui.close();
                self.apply_crop(ed);
                self.edit_finalize(ed);
                self.edit_copy_all(ed);
                ed.leave = true;
            }
        });
        let done = ui.add_enabled(on, egui::Button::new(egui::RichText::new(t.done).color(crate::ui::theme::palette(ui.ctx()).on_accent))
            .fill(crate::ui::theme::palette(ui.ctx()).accent)
            .corner_radius(egui::CornerRadius::same(4))
            .min_size(vec2(72.0, 32.0)));
        if done.on_hover_text(format!("{}  {}", t.done_hint, self.settings.shortcuts.edit(Action::Finish))).clicked() {
            self.edit_save(ed, SaveThen::Exit);
        }
        ui.add_space(6.0);
        if ui.add_enabled(on, egui::Button::new(t.cancel).min_size(vec2(64.0, 32.0))).clicked() {
            self.edit_request_exit(ed, None);
        }
    }
}

/// 形状下拉（属性栏里也用）
pub(crate) fn shape_menu(ui: &mut egui::Ui, kind: &mut ShapeKind) {
    let t = tr();
    let names = [(ShapeKind::Line, t.shape_line), (ShapeKind::Arrow, t.shape_arrow), (ShapeKind::Rect, t.shape_rect), (ShapeKind::RoundRect, t.shape_round), (ShapeKind::Ellipse, t.shape_ellipse)];
    let cur = names.iter().find(|(k, _)| k == kind).map_or("", |(_, n)| *n);
    MenuButton::new(cur).ui(ui, |ui| {
        for (k, n) in names {
            if ui.selectable_label(*kind == k, n).clicked() {
                *kind = k;
                ui.close();
            }
        }
    });
}
