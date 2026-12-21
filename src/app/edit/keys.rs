//! 编辑模式的快捷键（PRD 第 8 节）。文本框输入时单键快捷键全部失效。

use egui::{Key, Modifiers};
use crate::shortcuts::{Action, Mode};

use super::ops::Xform;
use super::{Drag, Editor, SaveThen, Tool};
use crate::app::App;

impl App {
    pub(crate) fn edit_keys(&mut self, ctx: &egui::Context, ed: &mut Editor, mouse_action: Option<Action>) {
        if self.dialog.is_some() || self.settings_page.is_some() || self.printing() || ed.resize.is_some() || ed.save_options.is_some() || ed.busy() {
            return;
        }
        let dropped: Option<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).next());
        if let Some(p) = dropped {
            self.paste_file(p);
        }
        // 工具栏菜单接收 Enter / Esc / 方向键；关闭菜单的那一帧也不触发裁剪动作。
        if ed.crop.is_some() && (ed.popup_was_open || ctx.any_popup_open()) {
            return;
        }
        // 文本框（文字工具、颜色 HEX、调整大小的数字）里输入时，单键快捷键与撤销、全选、删除都交给文本框
        let typing = ctx.egui_wants_keyboard_input() || ed.text.is_some();
        let (shift, none) = (Modifiers::SHIFT, Modifiers::NONE);
        let k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        // Esc：文本框会放开焦点但不吃掉这个键，这里接着确认文字
        if k(none, Key::Escape) && !ctx.any_popup_open() {
            self.edit_escape(ctx, ed);
            return;
        }
        let keys = self.settings.shortcuts.pressed(ctx, Mode::Edit, typing);
        for action in mouse_action.into_iter().chain(keys) {
            match action {
                Action::Cut => self.edit_copy(ed, super::CopyThen::Cut),
                Action::Copy => self.edit_copy(ed, super::CopyThen::Stay),
                Action::Paste => self.edit_paste(),
                Action::CropSelection => self.edit_crop(ed),
                Action::Undo => self.edit_undo(ed),
                Action::Redo => self.edit_redo(ed),
                Action::Finish => {
                    self.edit_save(ed, SaveThen::Exit);
                    return;
                }
                Action::SaveAs => self.edit_save_as(ed, SaveThen::Stay),
                Action::Save => self.edit_save(ed, SaveThen::Stay),
                #[cfg(windows)]
                Action::Print => {
                    self.open_print_edit(ed);
                    return;
                }
                Action::Resize => self.open_resize(ed),
                Action::RotateCw => self.edit_transform(ed, Xform::Cw),
                Action::RotateCcw => self.edit_transform(ed, Xform::Ccw),
                Action::Fit => self.zoom_fit_shown(),
                Action::Actual => self.zoom_actual(),
                Action::ZoomIn | Action::ZoomOut => self.zoom_step(action == Action::ZoomIn),
                Action::Fullscreen => self.toggle_fullscreen(ctx),
                Action::SelectAll => self.edit_select_all(ed),
                Action::DeleteSelection => self.edit_delete(ed),
                Action::Select => self.switch_tool(ed, Tool::Select),
                Action::Crop => self.switch_tool(ed, Tool::Crop),
                Action::Pencil => self.switch_tool(ed, Tool::Pencil),
                Action::Brush => self.switch_tool(ed, Tool::Brush),
                Action::Eraser => self.switch_tool(ed, Tool::Eraser),
                Action::Fill => self.switch_tool(ed, Tool::Fill),
                Action::Picker => self.switch_tool(ed, Tool::Picker),
                Action::Text => self.switch_tool(ed, Tool::Text),
                Action::Shape => self.switch_tool(ed, Tool::Shape),
                Action::Redact => self.switch_tool(ed, Tool::Redact),
                Action::Smaller | Action::Larger => self.adjust_size(ed, action == Action::Larger),
                Action::Swap => std::mem::swap(&mut self.settings.color1, &mut self.settings.color2),
                _ => {}
            }
            if ed.busy() {
                return;
            }
        }
        if typing { return; }
        if ed.crop.is_some() && !ctx.any_popup_open() && k(none, Key::Enter) {
            self.apply_crop(ed);
            return;
        }
        // 方向键微调浮动选区（Shift 每次 10 像素）
        for (key, d) in [(Key::ArrowLeft, egui::vec2(-1.0, 0.0)), (Key::ArrowRight, egui::vec2(1.0, 0.0)), (Key::ArrowUp, egui::vec2(0.0, -1.0)), (Key::ArrowDown, egui::vec2(0.0, 1.0))] {
            let step = if k(shift, key) {
                10.0
            } else if k(none, key) {
                1.0
            } else {
                continue;
            };
            if let Some(f) = &mut ed.floating {
                f.rect = f.rect.translate(d * step);
            }
            if let Some(crop) = &mut ed.crop {
                let bounds = crop.bounds(ed.doc.full(), ed.crop_ratio.resolve(ed.doc.width(), ed.doc.height()));
                let r = crate::editor::crop::translate(crop.rect, (d.x * step, d.y * step), bounds.x1, bounds.y1);
                let moved = crate::editor::IRect::from_size(r.x0.max(bounds.x0), r.y0.max(bounds.y0), r.width(), r.height());
                if crop.rect != moved {
                    crop.rect = moved;
                    crop.manual = moved;
                }
            }
        }
    }

    /// Esc 依次取消：拖动中的 → 浮动选区 / 形状 / 文字（确认下来）→ 选区；都没有时退出编辑
    fn edit_escape(&mut self, ctx: &egui::Context, ed: &mut Editor) {
        if let Some(d) = ed.drag.take() {
            match d {
                Drag::Crop { from, .. } => {
                    if let Some(crop) = &mut ed.crop {
                        crop.rect = from;
                    }
                }
                Drag::Stroke(s) | Drag::RedactRect(_, s) => {
                    let r = s.cancel(ed.doc.image_mut());
                    ed.doc.mark(r);
                }
                Drag::Move { from, .. } | Drag::Handle { from, .. } => {
                    if let Some(f) = &mut ed.floating {
                        f.rect = from;
                    }
                }
                // 正在拖出的形状不要了；调整中的恢复原样
                Drag::Shape(_) => ed.shape = None,
                Drag::ShapeEdit { a, b, .. } => {
                    if let Some(s) = &mut ed.shape {
                        (s.a, s.b) = (a, b);
                    }
                }
                Drag::TextMove { from, .. } => {
                    if let Some(t) = &mut ed.text {
                        t.pos = from;
                    }
                }
                Drag::TextWidth { from, left, .. } => {
                    if let Some(t) = &mut ed.text {
                        t.width = from;
                        if let Some(x) = left {
                            t.pos.x = x;
                        }
                    }
                }
                Drag::Select(_) | Drag::Pan => {}
            }
        } else if ed.crop.is_some() {
            self.cancel_crop(ed);
        } else if ed.floating.is_some() || ed.shape.is_some() || ed.text.is_some() {
            self.edit_finalize(ed);
        } else if ed.sel.is_some() {
            ed.sel = None;
        } else if self.fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        } else {
            self.edit_request_exit(ed, None);
        }
    }
}
