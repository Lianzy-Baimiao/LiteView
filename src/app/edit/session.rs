//! 进入 / 退出编辑；每帧把编辑器从 App 里拿出来用（避免同时借用），用完放回。

use egui::{Align, Frame, Layout};

use super::{Editor, Source, Tool};
use crate::app::{After, App, Dialog, Shown, Tex};
use crate::decode::Content;
use crate::editor::history::Doc;
use crate::i18n::tr;
use crate::ui::theme;

impl App {
    /// 进入编辑（E）或直接进入打码（M）；已经在编辑时只换工具
    pub(crate) fn enter_edit(&mut self, tool: Tool) {
        if self.deleting_current() {
            return;
        }
        if self.rotation_save.is_some() {
            self.pending_edit = Some(tool);
            return;
        }
        if self.editor.is_some() {
            self.with_editor(|app, ed| app.switch_tool(ed, tool));
            return;
        }
        self.paste_epoch += 1;
        let t = tr();
        let Some(d) = self.decoded().cloned() else {
            // 只显示着缩略图：解码原图，到了再进入
            if self.cur.as_ref().is_some_and(|c| c.preview.is_some()) {
                self.pending_edit = Some(tool);
                self.want_full();
            }
            return;
        };
        let Content::Still { image, .. } = &d.content else {
            self.show_toast(t.anim_no_edit);
            return;
        };
        if self.dialog.is_some() || self.rename.is_some() {
            return;
        }
        if d.info.bits > 8 {
            self.show_toast(t.edit_8bit);
        } else if u64::from(d.info.width) * u64::from(d.info.height) > 64_000_000 {
            self.show_toast(t.edit_large);
        }
        let xf = self.view.xf;
        // 与查看器共用未变换的原图，局部写入时 Doc 通过 Arc::make_mut 分离像素。
        let img = if xf.is_identity() { image.clone() } else { std::sync::Arc::new(crate::save::apply_transform(image, xf)) };
        let s = &self.settings;
        let doc = Doc::new(img, s.undo_steps as usize, s.undo_mb as usize * 1048576);
        let Some(cur) = self.cur.as_ref() else { return };
        let src = Source {
            path: cur.path.clone(),
            clipboard: cur.clipboard,
            format: d.info.format,
            file_size: d.info.file_size,
            jpeg_quality: d.info.jpeg_quality,
            exif: d.info.exif.clone(),
            canvas_icc: d.info.icc.clone(),
            canvas_alpha: d.info.has_alpha,
        };
        self.view.xf = Default::default();
        self.shown = Some(Shown { width: doc.width(), height: doc.height(), has_alpha: true, translucent: false });
        // 看图用的纹理先放掉，退出时再建
        self.tex = Tex::None;
        self.play = None;
        self.info_open = false;
        self.pending_edit = None;
        self.editor = Some(Box::new(Editor::new(doc, src, tool, xf)));
    }

    /// 退出编辑，回到查看：显示最近保存的结果；没保存过就显示原图并恢复进入前的旋转
    pub(crate) fn exit_edit(&mut self, ed: Box<Editor>) {
        self.paste_epoch += 1;
        // 剪贴板来的图、结果已经复制回剪贴板：退出后显示复制出去的结果（没有文件可回退）
        let use_edited_pixels = ed.src.clipboard && ed.copied_rev == Some(ed.doc.rev) && ed.doc.modified();
        if use_edited_pixels && let Some(c) = &mut self.cur {
            c.loaded = Some(Ok(std::sync::Arc::new(crate::decode::from_rgba(ed.doc.image.clone(), "PNG"))));
        }
        let Some(l) = self.cur.as_ref().and_then(|c| c.loaded.clone()) else {
            self.tex = Tex::None;
            self.shown = None;
            return;
        };
        let pending = self.pending_reset;
        self.on_loaded(l);
        // 进入编辑时已把旋转和翻转写入画布，只有回退到原图时才恢复查看变换。
        if !ed.saved_once && !use_edited_pixels {
            self.view.xf = ed.xf_before;
        }
        // 尺寸没变时保持缩放与位置
        if let Some(s) = self.shown
            && self.view.shown_size(s.width, s.height) == egui::vec2(ed.doc.width() as f32, ed.doc.height() as f32)
        {
            self.pending_reset = pending;
        }
    }

    /// 编辑模式的一帧：工具栏、属性栏、状态栏、画布、快捷键
    pub(crate) fn edit_frame(&mut self, ui: &mut egui::Ui) {
        let Some(mut ed) = self.editor.take() else { return };
        let ctx = ui.ctx().clone();
        // 什么都还没画：看 egui 记着的
        ed.popup_was_open = crate::app::popup_open(&ctx);
        let p = theme::palette(&ctx);
        let bar = Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(8, 0));
        egui::Panel::top("edit-toolbar").exact_size(48.0).resizable(false).frame(bar).show(ui, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.edit_toolbar(ui, &mut ed));
        });
        let presets = matches!(ed.tool, Tool::Select | Tool::Crop);
        let props = egui::Panel::top("edit-props").resizable(false).frame(bar);
        let props = if presets { props.min_size(72.0) } else { props.exact_size(40.0) };
        props.show(ui, |ui| {
            if presets {
                // 比例在普通编辑入口直接呈现，窄窗换行而不隐藏常用项。
                self.edit_props(ui, &mut ed);
            } else {
                egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    ui.set_min_height(40.0);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.edit_props(ui, &mut ed));
                });
            }
        });
        egui::Panel::bottom("edit-status").exact_size(28.0).resizable(false).frame(bar).show(ui, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.edit_status(ui, &mut ed));
        });
        let mouse_action = egui::CentralPanel::no_frame().show(ui, |ui| self.edit_canvas(ui, &mut ed)).inner;
        self.edit_keys(&ctx, &mut ed, mouse_action);
        self.edit_dialogs(&ctx, &mut ed);
        self.finish_edit_frame(ed);
    }

    /// 放回编辑器；要退出时退出并接着做之后的事
    pub(crate) fn finish_edit_frame(&mut self, mut ed: Box<Editor>) {
        if ed.leave {
            let after = ed.after.take();
            self.exit_edit(ed);
            if let Some(a) = after {
                self.after_edit(a);
            }
        } else {
            self.editor = Some(ed);
        }
    }

    /// 在编辑器拿出来的情况下做一件事（处理通知、确认框时用）
    pub(crate) fn with_editor(&mut self, f: impl FnOnce(&mut Self, &mut Editor)) {
        let Some(mut ed) = self.editor.take() else { return };
        f(self, &mut ed);
        self.finish_edit_frame(ed);
    }

    /// 退出编辑之后继续：切换图片、打开文件、关闭窗口
    fn after_edit(&mut self, a: After) {
        match a {
            After::Step(d) => {
                self.navigate(d);
            }
            After::Go(i) => self.go(i),
            After::Open(p, tool) => self.open_with_tool(p, tool, &self.ctx.clone()),
            After::Paste(image) => self.paste_or_prompt(image),
            // 进入编辑前旋转过、又没保存：先问要不要保存旋转
            After::Close if self.needs_rotation_prompt() => self.dialog = Some(Dialog::SaveRotation { after: After::Close }),
            After::Close => {
                self.allow_close = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// 要离开编辑（取消、Esc、关闭窗口、打开别的图）：有没保存的修改时先询问
    pub(crate) fn edit_request_exit(&mut self, ed: &mut Editor, after: Option<After>) {
        if ed.busy() {
            return;
        }
        self.edit_finalize(ed);
        let copied = ed.src.clipboard && ed.copied_rev == Some(ed.doc.rev);
        if !ed.modified() || copied {
            ed.leave = true;
            ed.after = after;
        } else {
            self.dialog = Some(Dialog::ExitEdit { after });
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
    use image::RgbaImage;

    use super::{Doc, Editor, Source, Tool};
    use crate::app::App;
    use crate::settings::Settings;
    use crate::viewer::loader::Loader;

    /// 编辑模式的一帧；`menu` 时最后再画一个开着的菜单（像工具栏上的旋转、颜色菜单）。返回这一帧过后是不是在画
    fn pass(app: &mut App, ctx: &egui::Context, events: Vec<Event>, menu: bool) -> bool {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))), events, ..Default::default() };
        crate::ui::test_frame(ctx, input, |ui| {
            app.edit_frame(ui);
            if menu {
                egui::Popup::new(egui::Id::new("menu"), ui.ctx().clone(), pos2(20.0, 60.0), egui::LayerId::background()).open_memory(None).show(|ui| ui.label("…"));
            }
        });
        app.editor.as_ref().is_some_and(|ed| ed.drag.is_some())
    }

    #[test]
    fn editing_shares_unmodified_pixels_and_preserves_the_original_on_discard() {
        use std::sync::Arc;
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(13, 7), "PNG"));
        let original = app.decoded().unwrap().first_image().clone();
        app.enter_edit(Tool::Redact);
        let mut ed = app.editor.take().unwrap();
        assert!(Arc::ptr_eq(&ed.doc.image, &original));
        ed.doc.image_mut().put_pixel(0, 0, image::Rgba([255; 4]));
        assert!(!Arc::ptr_eq(&ed.doc.image, &original));
        app.exit_edit(ed);
        assert_eq!(app.decoded().unwrap().first_image().get_pixel(0, 0).0, [0; 4]);
        app.view.xf.rotate(true);
        app.enter_edit(Tool::Select);
        assert_eq!(app.editor.as_ref().unwrap().doc.image.dimensions(), (7, 13));
    }

    #[test]
    fn whole_selection_shares_undo_pixels_and_restores_the_canvas_on_cancel() {
        use std::sync::Arc;
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let source = RgbaImage::from_fn(13, 7, |x, y| image::Rgba([x as u8, y as u8, 27, 255]));
        app.show_pasted(crate::decode::from_rgba(source, "PNG"));
        app.enter_edit(Tool::Select);
        let mut ed = app.editor.take().unwrap();
        let original = ed.doc.image.clone();
        app.edit_select_all(&mut ed);
        app.lift(&mut ed);
        assert!(Arc::ptr_eq(&ed.floating.as_ref().unwrap().image, &original));
        app.edit_undo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &original));
        app.edit_select_all(&mut ed);
        app.lift(&mut ed);
        app.commit_floating(&mut ed);
        assert!(!ed.modified() && !ed.doc.can_undo());
        app.lift(&mut ed);
        let f = ed.floating.as_mut().unwrap();
        f.rect = Rect::from_min_size(pos2(-2.0, 1.0), vec2(8.0, 5.0));
        app.commit_floating(&mut ed);
        let scaled = crate::editor::resample::resize_image(&original, 8, 5);
        assert_eq!(ed.doc.image.get_pixel(0, 1), scaled.get_pixel(2, 0));
        assert_eq!(ed.doc.history_bytes(), original.len());
        let moved = ed.doc.image.clone();
        app.edit_undo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &original));
        app.edit_redo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &moved));
        app.edit_select_all(&mut ed);
        app.edit_delete(&mut ed);
        assert!(ed.doc.image.pixels().all(|p| p.0 == ed.clear_color(&app.settings)));
        app.edit_undo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &moved));
    }

    #[test]
    fn temporary_references_do_not_keep_a_sparse_selection_above_budget() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(768, 256), "PNG"));
        app.enter_edit(Tool::Select);
        let mut ed = app.editor.take().unwrap();
        ed.doc.set_limits(10, 256 * 256 * 4);
        ed.doc.image_mut().put_pixel(1, 1, image::Rgba([255; 4]));
        for moving in [false, true] {
            let old = std::sync::Arc::downgrade(&ed.doc.image);
            app.edit_select_all(&mut ed);
            if moving {
                app.lift(&mut ed);
                let f = ed.floating.as_mut().unwrap();
                f.rect = f.rect.translate(vec2(1.0, 0.0));
                app.commit_floating(&mut ed);
            } else {
                app.edit_delete(&mut ed);
            }
            assert!(old.upgrade().is_none());
            assert_eq!(ed.doc.image.get_pixel(1, 1).0, [0; 4]);
            assert!(ed.doc.undo());
            assert_eq!(ed.doc.image.get_pixel(1, 1).0, [255; 4]);
        }
    }

    #[test]
    fn large_partial_selection_shares_the_viewer_canvas_and_restores_overlapping_pixels() {
        use crate::editor::IRect;
        use std::sync::Arc;
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let source = RgbaImage::from_fn(600, 400, |x, y| image::Rgba([x as u8, y as u8, 27, 255]));
        app.show_pasted(crate::decode::from_rgba(source, "PNG"));
        app.enter_edit(Tool::Select);
        let mut ed = app.editor.take().unwrap();
        let original = ed.doc.image.clone();
        let selection = IRect::new(30, 20, 570, 380);
        ed.sel = Some(selection);
        app.lift(&mut ed);
        app.edit_undo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &original));
        ed.sel = Some(selection);
        app.lift(&mut ed);
        let f = ed.floating.as_mut().unwrap();
        f.rect = f.rect.translate(vec2(50.0, 10.0));
        app.commit_floating(&mut ed);
        let moved = ed.doc.image.clone();
        assert_eq!(moved.get_pixel(30, 20).0, ed.clear_color(&app.settings));
        assert_eq!(moved.get_pixel(599, 30), original.get_pixel(549, 20));
        assert_eq!(moved.get_pixel(0, 0), original.get_pixel(0, 0));
        app.edit_undo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &original));
        app.edit_redo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &moved));
        ed.sel = Some(selection);
        app.edit_delete(&mut ed);
        app.edit_undo(&mut ed);
        assert_eq!(ed.doc.image, moved);
        app.edit_undo(&mut ed);
        ed.sel = Some(selection);
        app.edit_delete(&mut ed);
        app.edit_undo(&mut ed);
        assert!(Arc::ptr_eq(&ed.doc.image, &original));
    }

    #[test]
    fn failed_clipboard_write_preserves_selection_and_blocks_early_exit() {
        use super::super::CopyThen;
        use crate::app::Notice;
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(8, 6), "PNG"));
        app.enter_edit(Tool::Select);
        let pixels = RgbaImage::from_pixel(8, 6, image::Rgba([20, 90, 170, 255]));
        let ed = app.editor.as_mut().unwrap();
        ed.doc.replace(pixels.clone());
        ed.sel = Some(ed.doc.full());
        for then in [CopyThen::Stay, CopyThen::Cut, CopyThen::Exit] {
            app.editor.as_mut().unwrap().copying = Some(then);
            app.with_editor(|app, ed| app.edit_request_exit(ed, None));
            assert!(app.dialog.is_none());
            app.tx.send(Notice::EditCopied(Err("busy".into()))).unwrap();
            app.poll_notices(&ctx);
            let ed = app.editor.as_ref().unwrap();
            assert!(!ed.busy() && ed.modified());
            assert_eq!(ed.copied_rev, None);
            assert_eq!(ed.sel, Some(ed.doc.full()));
            assert_eq!(*ed.doc.image, pixels);
        }
        app.editor.as_mut().unwrap().copying = Some(CopyThen::Cut);
        app.tx.send(Notice::EditCopied(Ok(()))).unwrap();
        app.poll_notices(&ctx);
        let ed = app.editor.as_mut().unwrap();
        assert!(ed.sel.is_none() && ed.doc.image.pixels().all(|p| p.0 == [0; 4]));
        assert!(ed.doc.undo());
        ed.copying = Some(CopyThen::Exit);
        app.tx.send(Notice::EditCopied(Ok(()))).unwrap();
        app.poll_notices(&ctx);
        assert!(app.editor.is_none());
        assert_eq!(**app.decoded().unwrap().first_image(), pixels);
    }

    #[test]
    fn leaving_a_copied_clipboard_document_keeps_its_pixels_and_alpha() {
        use std::sync::Arc;
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(13, 7), "PNG"));
        app.view.xf.rotate(true);
        app.enter_edit(Tool::Select);
        let unchanged = app.editor.take().unwrap();
        assert_eq!(unchanged.doc.image.dimensions(), (7, 13));
        app.exit_edit(unchanged);
        assert_eq!(app.view.xf.rotation, 1);
        app.enter_edit(Tool::Select);
        let mut ed = app.editor.take().unwrap();
        ed.doc.replace(RgbaImage::from_pixel(601, 177, image::Rgba([12, 34, 56, 128])));
        ed.copied_rev = Some(ed.doc.rev);
        let edited = ed.doc.image.clone();
        app.exit_edit(ed);
        assert!(app.view.xf.is_identity());
        let result = app.decoded().unwrap();
        assert!(Arc::ptr_eq(result.first_image(), &edited));
        assert!(result.info.has_alpha && result.info.translucent);
        assert_eq!((result.info.width, result.info.height), (601, 177));
        assert!(result.bytes() > edited.len());
    }

    #[test]
    fn busy_editor_defers_the_latest_remote_open_with_its_tool() {
        use super::super::CopyThen;
        use crate::app::Notice;
        use std::path::Path;
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, sort_explorer: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(8, 6), "PNG"));
        app.enter_edit(Tool::Select);
        app.editor.as_mut().unwrap().copying = Some(CopyThen::Stay);
        for (name, mosaic) in [("first.png", false), ("last.png", true)] {
            app.tx.send(Notice::Remote(crate::single::request(Path::new(name), !mosaic, mosaic))).unwrap();
            app.poll_notices(&ctx);
            assert!(app.editor.as_ref().unwrap().busy());
            assert!(app.pending_edit.is_none());
        }
        app.tx.send(Notice::EditCopied(Ok(()))).unwrap();
        app.poll_notices(&ctx);
        assert!(app.editor.is_none());
        assert_eq!(app.cur.as_ref().unwrap().path, Path::new("last.png"));
        assert_eq!(app.pending_edit, Some(Tool::Redact));
    }

    #[test]
    fn editor_context_menu_reopens_at_each_right_click() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(400, 300), "PNG"));
        app.enter_edit(Tool::Select);
        for x in [100.0, 850.0, 150.0, 800.0] {
            let pos = pos2(x, 260.0);
            pass(&mut app, &ctx, vec![Event::PointerMoved(pos)], false);
            for pressed in [true, false] {
                pass(&mut app, &ctx, vec![Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE }], false);
            }
            pass(&mut app, &ctx, Vec::new(), false);
            assert!(egui::Popup::is_any_open(&ctx), "menu at {pos:?}");
        }
    }

    #[test]
    fn mouse_shortcuts_leave_editor_pan_gestures_available() {
        use crate::shortcuts::{Action, Chord, Mode};
        for button in [PointerButton::Middle, PointerButton::Primary] {
            let ctx = egui::Context::default();
            let mut settings = Settings { ask_default_app: false, ..Default::default() };
            settings.shortcuts.assign(Mode::Edit, Action::Select, Some(Chord::mouse(button))).unwrap();
            let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
            app.show_pasted(crate::decode::from_rgba(RgbaImage::new(400, 300), "PNG"));
            app.enter_edit(Tool::Pencil);
            let start = pos2(500.0, 400.0);
            let end = start + vec2(32.0, 10.0);
            let press = |pos, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
            let space = |pressed| Event::Key { key: egui::Key::Space, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
            pass(&mut app, &ctx, vec![Event::PointerMoved(start)], false);
            if button == PointerButton::Primary {
                pass(&mut app, &ctx, vec![space(true)], false);
            }
            pass(&mut app, &ctx, vec![press(start, true)], false);
            assert!(pass(&mut app, &ctx, vec![Event::PointerMoved(end)], false), "pan with {button:?}");
            assert_eq!(app.view.offset, end - start);
            pass(&mut app, &ctx, vec![press(end, false), space(false)], false);
            assert_eq!(app.editor.as_ref().unwrap().tool, Tool::Pencil);
            assert!(!app.editor.as_ref().unwrap().doc.modified());
            // 在 Windows 上保留单独的设置窗口，图片窗口仍能操作。
            #[cfg(windows)]
            app.open_settings(None);
            pass(&mut app, &ctx, vec![press(end, true)], false);
            pass(&mut app, &ctx, vec![press(end, false)], false);
            assert_eq!(app.editor.as_ref().unwrap().tool, Tool::Select);
        }
    }

    #[test]
    fn bound_primary_drag_still_draws_from_the_press_position() {
        use crate::shortcuts::{Action, Chord, Mode};
        let ctx = egui::Context::default();
        let mut settings = Settings { ask_default_app: false, ..Default::default() };
        let button = PointerButton::Primary;
        settings.shortcuts.assign(Mode::Edit, Action::Select, Some(Chord::mouse(button))).unwrap();
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(400, 300), "PNG"));
        app.enter_edit(Tool::Pencil);
        let start = pos2(470.0, 400.0);
        let end = start + vec2(60.0, 0.0);
        let press = |pos, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        pass(&mut app, &ctx, vec![Event::PointerMoved(start)], false);
        pass(&mut app, &ctx, vec![press(start, true)], false);
        pass(&mut app, &ctx, vec![Event::PointerMoved(end), press(end, false)], false);
        let ed = app.editor.as_ref().unwrap();
        assert_eq!(ed.tool, Tool::Pencil);
        assert!(ed.doc.modified());
        let p = app.screen_to_image(ed, start);
        assert_ne!(ed.doc.image.get_pixel(p.x as u32, p.y as u32)[3], 0);
    }

    #[test]
    fn bound_mouse_clicks_do_not_draw_or_open_an_editor_menu() {
        use crate::shortcuts::{Action, Chord, Mode};
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(RgbaImage::new(400, 300), "PNG"));
        app.enter_edit(Tool::Pencil);
        let pos = pos2(500.0, 400.0);
        for (button, action, tool) in [(PointerButton::Primary, Action::Select, Tool::Select), (PointerButton::Secondary, Action::Brush, Tool::Brush), (PointerButton::Extra1, Action::Pencil, Tool::Pencil)] {
            app.settings.shortcuts.assign(Mode::Edit, action, Some(Chord::mouse(button))).unwrap();
            pass(&mut app, &ctx, vec![Event::PointerMoved(pos)], false);
            for pressed in [true, false] {
                assert!(!pass(&mut app, &ctx, vec![Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }], false));
            }
            let ed = app.editor.as_ref().unwrap();
            assert_eq!(ed.tool, tool);
            assert!(!ed.doc.modified());
            assert!(!egui::Popup::is_any_open(&ctx));
        }
    }

    #[test]
    fn the_click_that_closes_a_menu_does_not_draw_on_the_image() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        let src = Source { path: "a.png".into(), clipboard: false, format: "PNG", file_size: 0, jpeg_quality: None, exif: None, canvas_icc: None, canvas_alpha: false };
        app.editor = Some(Box::new(Editor::new(Doc::new(RgbaImage::new(400, 300), 100, 1 << 20), src, Tool::Pencil, Default::default())));
        let at = pos2(500.0, 400.0);
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        egui::Popup::open_id(&ctx, egui::Id::new("menu"));
        pass(&mut app, &ctx, vec![Event::PointerMoved(at)], true);
        assert!(!pass(&mut app, &ctx, vec![button(true)], true), "the press only closes the menu");
        pass(&mut app, &ctx, vec![button(false)], true);
        assert!(!egui::Popup::is_any_open(&ctx), "closed by the click");
        // 没有菜单开着：照常画
        assert!(pass(&mut app, &ctx, vec![button(true)], false));
    }
}
