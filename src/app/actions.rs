//! 复制、粘贴、删除、另存为、保存旋转、打开文件、缩放与旋转。耗时的都在后台线程做。

use std::sync::Arc;

use super::{After, App, Dialog, FileStamp, Notice, Paste, PendingAction};
use crate::i18n::{fill, tr};
use crate::save::{self, Format};
use crate::settings::FitMode;
use crate::viewer::view::{Transform, View, WHEEL_STEP, snap};

/// 写入和重新解码期间，画面仍以旧图为基准。只保留最后一次 Ctrl+S 指定的方向。
pub(super) struct RotationSave {
    target: Transform,
    queued: Option<Transform>,
    after: Option<After>,
    reloading: bool,
}

impl RotationSave {
    /// 原图已按 target 保存，求新图到用户指定方向还差的变换（包括镜像）。
    pub(super) fn remaining(&self, desired: Transform) -> Transform {
        let from = save::exif_of(self.target);
        let to = save::exif_of(desired);
        (1..=8).map(save::transform_of).find(|&xf| save::compose(from, xf) == to).expect("八种方向对复合封闭")
    }
}

pub(super) fn copy_message(result: Result<(), String>) -> String {
    match result {
        Ok(()) => tr().copied.to_owned(),
        Err(e) => fill(tr().failed, &[&e]),
    }
}

/// 浮动选区只用原尺寸首帧，显示时自行处理显卡尺寸限制。
fn paste_pixels(path: &std::path::Path, mut opts: crate::decode::Options) -> Option<Paste> {
    opts.pyramid = false;
    opts.anim_cache = 0;
    let decoded = crate::decode::decode_file(path, &opts).ok()?;
    Some(Paste::Selection(decoded.first_image().clone()))
}

impl App {
    fn spawn_paste(&mut self, read: impl FnOnce() -> Paste + Send + 'static) {
        self.paste_epoch += 1;
        let epoch = self.paste_epoch;
        self.spawn(move || Some(Notice::Paste(epoch, read())));
    }

    /// 编辑时 Ctrl+V：剪贴板里的图片 / 复制的图片文件 → 浮动选区
    pub(crate) fn edit_paste(&mut self) {
        let opts = super::decode_options(&self.settings);
        self.spawn_paste(move || {
            let paste = match crate::clipboard::get() {
                crate::clipboard::Content::Image(img) => Some(Paste::Selection(Arc::new(img))),
                crate::clipboard::Content::Files(files) => files.iter().find_map(|p| paste_pixels(p, opts)),
                crate::clipboard::Content::Path(p) => paste_pixels(&p, opts),
                crate::clipboard::Content::Nothing => None,
            };
            paste.unwrap_or_else(|| Paste::Failed(tr().nothing_to_paste))
        });
    }

    /// 编辑时拖进来的图片文件 → 浮动选区
    pub(crate) fn paste_file(&mut self, p: std::path::PathBuf) {
        let opts = super::decode_options(&self.settings);
        self.spawn_paste(move || paste_pixels(&p, opts).unwrap_or_else(|| Paste::Failed(tr().cannot_open)));
    }

    pub(crate) fn spawn(&self, f: impl FnOnce() -> Option<Notice> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Some(n) = f() {
                let _ = tx.send(n);
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn open_dialog(&mut self, ctx: &egui::Context) {
        let exts = crate::viewer::folder::all_exts();
        let mut d = rfd::FileDialog::new().add_filter(tr().image_files, &exts).add_filter(tr().all_files, &["*"]);
        if let Some(dir) = self.cur.as_ref().and_then(|c| (!c.clipboard).then(|| c.path.parent().map(|p| p.to_path_buf())).flatten()) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            self.open_path(p, ctx);
        }
    }

    /// 在调用时固定帧号；真正取像素在后台，拖动进度条后不会错导出缓存末帧。
    fn displayed_image(&self) -> Option<(Arc<crate::decode::Decoded>, usize, crate::viewer::view::Transform)> {
        Some((self.decoded()?.clone(), self.play.as_ref().map_or(0, |p| p.index), self.view.xf))
    }

    pub(crate) fn animation_snapshot(&self, index: usize) -> Option<Arc<image::RgbaImage>> {
        match &self.tex {
            super::Tex::Anim { frames, .. } => frames.snapshot(index),
            _ => None,
        }
    }

    /// 先固定调用时的像素。播放尚未追上进度条时，在后台解出请求的帧。
    fn displayed_pixels(
        &self,
        decoded: Arc<crate::decode::Decoded>,
        index: usize,
        xf: Transform,
    ) -> impl FnOnce() -> Result<Arc<image::RgbaImage>, String> + Send + 'static {
        let snapshot = self.animation_snapshot(index);
        move || {
            let img = snapshot.map_or_else(|| decoded.content.image_at(index), Ok).map_err(|e| {
                log::warn!("取动图帧失败：{e:?}");
                tr().err_corrupt.to_owned()
            })?;
            Ok(if xf.is_identity() { img } else { Arc::new(save::apply_transform(&img, xf)) })
        }
    }

    fn spawn_with_pixels(
        &self,
        decoded: Arc<crate::decode::Decoded>,
        index: usize,
        xf: Transform,
        action: impl FnOnce(Arc<image::RgbaImage>) -> Option<Notice> + Send + 'static,
    ) {
        let pixels = self.displayed_pixels(decoded, index, xf);
        self.spawn(move || match pixels() {
            Ok(img) => action(img),
            Err(e) => Some(Notice::Toast(e)),
        });
    }

    /// 只显示着缩略图：先解码原图，到了再做这件事；返回 true = 已推迟
    fn defer_until_full(&mut self, action: PendingAction) -> bool {
        if self.decoded().is_some() || self.cur.as_ref().is_none_or(|c| c.preview.is_none()) {
            return false;
        }
        self.pending_action = Some(action);
        self.want_full();
        true
    }

    pub(crate) fn copy_image(&mut self) {
        if self.defer_until_full(PendingAction::Copy) {
            return;
        }
        if self.copy_defaults_to_file() {
            self.copy_animation_file();
        } else {
            self.copy_frame();
        }
    }

    pub(crate) fn copy_defaults_to_file(&self) -> bool {
        self.decoded().is_some_and(|d| d.is_animated() && d.info.format == "GIF")
            && self.cur.as_ref().is_some_and(|c| !c.clipboard)
    }

    /// 动图原文件保留全部帧、时间线和循环信息。查看时的旋转只作用于复制当前帧。
    pub(crate) fn copy_animation_file(&self) {
        let Some(cur) = self.cur.as_ref().filter(|c| !c.clipboard) else { return };
        let path = cur.path.clone();
        self.spawn(move || Some(Notice::Toast(copy_message(crate::clipboard::set_file(path)))));
    }

    pub(crate) fn copy_frame(&self) {
        let Some((decoded, index, xf)) = self.displayed_image() else { return };
        self.spawn_with_pixels(decoded, index, xf, |img| Some(Notice::Toast(copy_message(crate::clipboard::set_image(img)))));
    }

    pub(crate) fn copy_path(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.cur.as_ref().filter(|c| !c.clipboard) {
            ctx.copy_text(c.path.to_string_lossy().into_owned());
            self.show_toast(tr().copied);
        }
    }

    /// Ctrl+V：文件（资源管理器里复制的）→ 图片 → 文字里的路径
    pub(crate) fn paste(&mut self) {
        self.spawn_paste(|| match crate::clipboard::get() {
            crate::clipboard::Content::Files(files) => match files.into_iter().find(|p| p.is_file()) {
                Some(p) => Paste::File(p),
                None => Paste::Failed(tr().nothing_to_paste),
            },
            crate::clipboard::Content::Image(img) => Paste::Image(Box::new(crate::decode::from_rgba(img, "PNG"))),
            crate::clipboard::Content::Path(p) => Paste::File(p),
            crate::clipboard::Content::Nothing => Paste::Failed(tr().nothing_to_paste),
        });
    }

    pub(super) fn deleting_current(&self) -> bool {
        self.deleting.as_deref().is_some_and(|path| self.folder.current().is_some_and(|p| crate::viewer::folder::same_path(p, path)))
    }

    pub(crate) fn request_delete(&mut self, forever: bool) {
        if self.rotation_save.is_some() || self.deleting.is_some() {
            return;
        }
        let Some(c) = self.cur.as_ref().filter(|c| !c.clipboard) else { return };
        let path = c.path.clone();
        if forever || self.settings.confirm_delete {
            self.dialog = Some(Dialog::Delete { path, forever, dont_ask: false });
        } else {
            self.do_delete(path, false);
        }
    }

    /// 后台删除成功后再换图。文件被占用或回收站操作取消时保留原图及其未保存的旋转。
    pub(crate) fn do_delete(&mut self, path: std::path::PathBuf, forever: bool) {
        self.deleting = Some(path.clone());
        self.spawn(move || {
            let result = if forever { std::fs::remove_file(&path).map_err(|e| e.to_string()) } else { crate::platform::trash(&path) };
            Some(Notice::Deleted { forever, result })
        });
    }

    pub(super) fn delete_finished(&mut self, forever: bool, result: Result<(), String>) {
        let current = self.deleting_current();
        let Some(path) = self.deleting.take() else { return };
        if let Err(e) = result {
            self.show_toast(fill(tr().failed, &[&e]));
            return;
        }
        self.thumbnails.invalidate(&path);
        self.loader.forget(&path);
        if current {
            self.view.xf = Default::default();
            self.folder.deleted_current(self.settings.order(), self.ctx.clone());
            self.show_current();
        } else if self.folder.dir() == path.parent() {
            // 若用户已翻页，只更新原目录的列表，避免跳回刚删除的文件。
            self.folder.rescan(self.settings.order(), Some(self.ctx.clone()));
        }
        self.show_toast(if forever {
            tr().deleted
        } else if cfg!(target_os = "macos") {
            tr().trashed_mac
        } else {
            tr().trashed
        });
    }

    /// 另存为；动图是导出当前帧（默认 PNG，文件名带帧号）
    pub(crate) fn save_as(&mut self) {
        if self.rotation_save.is_some() || self.deleting_current() {
            return;
        }
        if self.defer_until_full(PendingAction::SaveAs) {
            return;
        }
        let Some((decoded, index, xf)) = self.displayed_image() else { return };
        let stem = self.cur.as_ref().filter(|c| !c.clipboard).and_then(|c| c.path.file_stem()).map_or("image".into(), |s| s.to_string_lossy().into_owned());
        let name = match &self.play {
            Some(p) if self.is_animated() => format!("{stem}-{}.png", p.index + 1),
            _ => format!("{stem}.png"),
        };
        let mut d = rfd::FileDialog::new().set_file_name(name);
        for f in Format::ALL {
            d = d.add_filter(f.name(), f.exts());
        }
        if let Some(dir) = self.cur.as_ref().filter(|c| !c.clipboard).and_then(|c| c.path.parent()) {
            d = d.set_directory(dir);
        }
        let Some(dest) = d.save_file() else { return };
        self.export_frame(dest, decoded, index, xf);
    }

    fn export_frame(&mut self, dest: std::path::PathBuf, decoded: Arc<crate::decode::Decoded>, index: usize, xf: Transform) {
        use crate::viewer::folder::same_path;
        if decoded.is_animated()
            && let Some(c) = self.cur.as_ref().filter(|c| !c.clipboard)
            && (same_path(&c.path, &dest) || same_file::is_same_file(&c.path, &dest).unwrap_or(false))
        {
            self.show_toast(tr().export_new_file);
            return;
        }
        if self.exports.iter().any(|path| same_path(path, &dest)) {
            self.show_toast(tr().saving);
            return;
        }
        let fmt = Format::from_path(&dest).unwrap_or(Format::Png);
        let q = if fmt == Format::WebP { self.settings.webp_quality } else { self.settings.jpeg_quality };
        let webp_lossless = self.settings.webp_lossless;
        let meta = save_as_meta(&decoded.info, self.settings.keep_metadata);
        let pixels = self.displayed_pixels(decoded, index, xf);
        self.exports.push(dest.clone());
        self.spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let img = pixels()?;
                save::write_with_mode(&dest, &img, fmt, q, &meta, webp_lossless)?;
                Ok(FileStamp::read(&dest))
            })).unwrap_or_else(|_| Err(tr().err_corrupt.to_owned()));
            Some(Notice::Saved(dest, result))
        });
    }

    pub(super) fn export_finished(&mut self, path: std::path::PathBuf, result: Result<Option<FileStamp>, String>) {
        self.exports.retain(|p| *p != path);
        match result {
            Ok(stamp) => {
                self.thumbnails.invalidate(&path);
                self.loader.forget(&path);
                self.remember_save(&path, stamp);
                if self.rotation_save.is_none() && self.cur.as_ref().is_some_and(|c| c.path == path) {
                    self.reload_current();
                }
            }
            Err(e) => {
                self.close_after_exports = false;
                self.export_error = Some(fill(tr().failed, &[&e]));
            }
        }
        if !self.exports.is_empty() {
            return;
        }
        // 并发导出中任意一项失败，都保留窗口和失败提示。
        let close = std::mem::take(&mut self.close_after_exports);
        if let Some(error) = self.export_error.take() {
            self.show_toast(error);
        } else if close {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.show_toast(tr().saved);
        }
    }

    /// 设为桌面背景：按显示方向存一份到配置目录（原图被移走、删除后背景还在；HEIC 等格式也能用）
    pub(crate) fn set_wallpaper(&mut self) {
        if self.defer_until_full(PendingAction::Wallpaper) {
            return;
        }
        let Some((decoded, index, xf)) = self.displayed_image() else { return };
        self.spawn_with_pixels(decoded, index, xf, move |img| {
            let dir = crate::settings::config_dir();
            let _ = std::fs::create_dir_all(&dir);
            let opaque = img.pixels().all(|p| p.0[3] == 255);
            let (path, fmt) = if opaque { (dir.join("wallpaper.jpg"), Format::Jpeg) } else { (dir.join("wallpaper.png"), Format::Png) };
            let r = save::write(&path, &img, fmt, 95).and_then(|()| crate::platform::set_wallpaper(&path));
            Some(Notice::Toast(match r {
                Ok(()) => tr().wallpaper_set.to_owned(),
                Err(e) => fill(tr().failed, &[&e]),
            }))
        });
    }

    pub(super) fn defer_for_rotation(&mut self, after: After) -> bool {
        if let Some(save) = &mut self.rotation_save {
            save.after = Some(after);
        } else if self.needs_rotation_prompt() {
            self.dialog = Some(Dialog::SaveRotation { after });
        } else {
            return false;
        }
        true
    }

    pub(super) fn save_rotation(&mut self, after: Option<After>) {
        if self.deleting_current() {
            return;
        }
        if let Some(save) = &mut self.rotation_save {
            save.queued = Some(self.view.xf);
            return;
        }
        self.start_rotation_save(self.view.xf, after);
    }

    fn start_rotation_save(&mut self, target: Transform, after: Option<After>) {
        let Some(c) = self.cur.as_ref().filter(|c| !c.clipboard) else { return };
        let (path, opts) = (c.path.clone(), super::decode_options(&self.settings));
        self.rotation_save = Some(RotationSave { target, queued: None, after, reloading: false });
        self.spawn(move || {
            let result = save::save_rotation(&path, target, &opts).map(|()| FileStamp::read(&path));
            Some(Notice::RotationSaved(result))
        });
    }

    pub(super) fn rotation_saved(&mut self, result: Result<Option<FileStamp>, String>) {
        let Some(save) = &mut self.rotation_save else { return };
        match result {
            Ok(stamp) => {
                let Some(cur) = &self.cur else {
                    self.rotation_save = None;
                    return;
                };
                save.reloading = true;
                let path = cur.path.clone();
                self.remember_save(&path, stamp);
                self.reload_current();
            }
            Err(e) => {
                self.rotation_save = None;
                log::warn!("保存旋转失败：{e}");
                self.show_toast(fill(tr().failed, &[&e]));
            }
        }
    }

    pub(super) fn finish_rotation_reload(&mut self, ctx: &egui::Context) {
        if !self.rotation_save.as_ref().is_some_and(|s| s.reloading) {
            return;
        }
        if self.current_info().is_none() {
            if self.cur.as_ref().is_none_or(|c| c.loaded.is_some()) {
                self.rotation_save = None;
                self.show_toast(tr().rotation_reload_failed);
            }
            return;
        }
        let save = self.rotation_save.take().unwrap();
        if let Some(target) = save.queued.map(|xf| save.remaining(xf)) && !target.is_identity() {
            self.start_rotation_save(target, save.after);
            return;
        }
        self.show_toast(tr().saved);
        if let Some(after) = save.after {
            if self.needs_rotation_prompt() {
                self.dialog = Some(Dialog::SaveRotation { after });
            } else {
                self.resume(after, ctx);
            }
        }
        ctx.request_repaint();
    }

    pub(crate) fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!self.fullscreen));
    }

    fn fit_zoom(&self) -> f32 {
        let Some(s) = self.shown else { return 1.0 };
        View::fit_zoom(FitMode::Fit, self.fit_area(), self.ctx.pixels_per_point(), self.view.shown_size(s.width, s.height))
    }

    pub(crate) fn zoom_step(&mut self, zoom_in: bool) {
        let from = self.view.target_zoom();
        let to = if zoom_in { from * WHEEL_STEP * WHEEL_STEP } else { from / WHEEL_STEP / WHEEL_STEP };
        let to = snap(from, to, &[1.0, self.fit_zoom()]);
        self.view.zoom_to(to, self.canvas.center(), self.settings.smooth_zoom, self.canvas);
        self.show_zoom();
    }

    pub(crate) fn zoom_set(&mut self, z: f32) {
        self.view.zoom_to(z, self.canvas.center(), self.settings.smooth_zoom, self.canvas);
        self.show_zoom();
    }

    /// 用户按「适应窗口」（Ctrl+0、工具栏）：适应，并显示一下比例。转图片时跟着适应用 `zoom_fit`，不显示
    pub(crate) fn zoom_fit_shown(&mut self) {
        self.zoom_fit();
        self.show_zoom();
    }

    pub(crate) fn zoom_fit(&mut self) {
        if let Some(s) = self.shown {
            let size = self.view.shown_size(s.width, s.height);
            self.view.reset(FitMode::Fit, self.fit_area(), self.ctx.pixels_per_point(), size);
        }
    }

    pub(crate) fn zoom_actual(&mut self) {
        self.zoom_set(1.0);
    }

    pub(crate) fn rotate(&mut self, clockwise: bool) {
        if self.shown.is_none() {
            return;
        }
        self.view.xf.rotate(clockwise);
        if self.view.fitted {
            self.zoom_fit();
        }
    }
}

/// 看图时「另存为」写进文件的元数据，与编辑后保存一样：颜色配置文件跟着像素走，一直留着（否则颜色会变）；
/// EXIF 按「保存时保留 EXIF」，清理后写（缩略图、厂商数据去掉，方向改成 1：像素已经按显示的方向转好）
fn save_as_meta(info: &crate::decode::Info, keep_exif: bool) -> save::Meta {
    let exif = if keep_exif { info.exif.as_deref().and_then(|e| save::clean_exif(e)) } else { None };
    save::Meta { exif, icc: info.icc.as_deref().cloned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_paste_cannot_replace_another_document_or_edit_session() {
        use crate::app::edit::Tool;
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let image = |w| crate::decode::from_rgba(image::RgbaImage::new(w, 10), "PNG");
        app.show_pasted(image(12));
        let viewer = app.paste_epoch;
        app.enter_edit(Tool::Select);
        app.tx.send(Notice::Paste(viewer, Paste::Image(Box::new(image(28))))).unwrap();
        app.poll_notices(&ctx);
        assert_eq!(app.decoded().unwrap().info.width, 12);

        let selection = || Paste::Selection(Arc::new(image::RgbaImage::new(3, 3)));
        let first = app.paste_epoch;
        app.with_editor(|app, ed| app.edit_request_exit(ed, None));
        app.enter_edit(Tool::Select);
        app.tx.send(Notice::Paste(first, selection())).unwrap();
        app.poll_notices(&ctx);
        assert!(app.editor.as_ref().unwrap().floating.is_none());
        app.dialog = Some(Dialog::ExitEdit { after: None });
        app.tx.send(Notice::Paste(app.paste_epoch, selection())).unwrap();
        app.poll_notices(&ctx);
        assert!(app.editor.as_ref().unwrap().floating.is_none());
        app.dialog = None;
        app.tx.send(Notice::Paste(app.paste_epoch, selection())).unwrap();
        app.poll_notices(&ctx);
        assert!(app.editor.as_ref().unwrap().floating.is_some());
    }

    #[test]
    fn pasted_files_use_the_first_frame_without_detaching_the_canvas_on_cancel() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.show_pasted(crate::decode::from_rgba(image::RgbaImage::new(512, 512), "PNG"));
        app.enter_edit(crate::app::edit::Tool::Select);
        let mut ed = app.editor.take().unwrap();
        let original = ed.doc.image.clone();
        for name in ["poster.png", "animation.png", "animation.webp", "animation.jxl"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
            let expected = crate::decode::decode_file(&path, &Default::default()).unwrap();
            let Some(Paste::Selection(image)) = paste_pixels(&path, Default::default()) else { panic!("{name}") };
            assert_eq!(&image, expected.first_image(), "{name}");
            app.edit_paste_image(&mut ed, image.clone());
            assert!(Arc::ptr_eq(&ed.floating.as_ref().unwrap().image, &image));
            app.edit_undo(&mut ed);
            assert!(ed.floating.is_none());
            assert!(Arc::ptr_eq(&ed.doc.image, &original));
            assert!(!ed.doc.modified());
        }
    }

    #[test]
    fn animation_export_protects_source_and_waits_for_all_writes_before_close() {
        use egui::ViewportCommand::{CancelClose, Close};
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, anim_autoplay: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let dir = std::env::temp_dir().join(format!("liteview-export-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("animation.webp");
        let original = include_bytes!("../../tests/fixtures/animation.webp");
        std::fs::write(&path, original).unwrap();
        let decoded = Arc::new(crate::decode::decode_file(&path, &Default::default()).unwrap());
        app.cur = Some(crate::app::Current { path: path.clone(), loaded: None, preview: None, since: Instant::now(), clipboard: false });
        app.on_loaded(Ok(decoded.clone()));
        let alias = dir.join("alias.webp");
        std::fs::hard_link(&path, &alias).unwrap();
        for dest in [path.clone(), alias.clone()] {
            app.export_frame(dest, decoded.clone(), 1, Default::default());
            assert!(app.exports.is_empty());
            assert_eq!(app.toast.take().unwrap().0, tr().export_new_file);
        }
        let wait = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(5);
            assert!(app.defer_close_for_exports(&ctx));
            while !app.exports.is_empty() {
                assert!(Instant::now() < deadline);
                app.poll_notices(&ctx);
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(!app.close_after_exports);
            let output = crate::ui::test_frame(&ctx, Default::default(), |_| {});
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(commands.contains(&CancelClose));
            commands.contains(&Close)
        };
        app.export_frame(dir.join("missing/bad.png"), decoded.clone(), 1, Default::default());
        app.export_frame(dir.join("good.png"), decoded.clone(), 1, Default::default());
        assert!(!wait(&mut app));
        assert_ne!(app.toast.take().unwrap().0, tr().saved);
        std::fs::remove_file(dir.join("good.png")).unwrap();
        for index in [1, 2, 1] {
            app.export_frame(dir.join(format!("{index}.png")), decoded.clone(), index, Default::default());
        }
        assert_eq!(app.exports.len(), 2);
        assert!(wait(&mut app));
        for index in [1, 2] {
            let dest = dir.join(format!("{index}.png"));
            assert_eq!(image::open(&dest).unwrap().to_rgba8(), *decoded.content.image_at(index).unwrap());
            std::fs::remove_file(dest).unwrap();
        }
        for source in [path, alias] {
            assert_eq!(std::fs::read(&source).unwrap(), original.as_slice());
            std::fs::remove_file(source).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn streamed_animation_copy_reuses_the_displayed_frame_and_follows_the_requested_index() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, anim_autoplay: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let data = include_bytes!("../../tests/fixtures/animation.webp");
        let opts = crate::decode::Options { anim_cache: 1, ..Default::default() };
        let decoded = Arc::new(crate::decode::decode_bytes(data, "webp", &opts).unwrap());
        app.cur = Some(crate::app::Current { path: "test.webp".into(), loaded: None, preview: None, since: std::time::Instant::now(), clipboard: false });
        app.on_loaded(Ok(decoded.clone()));
        assert!(!app.copy_defaults_to_file());
        let current = app.animation_snapshot(0).unwrap();
        assert!(app.animation_snapshot(3).is_none());
        let capture = |index, xf| {
            let (tx, rx) = std::sync::mpsc::channel();
            app.spawn_with_pixels(decoded.clone(), index, xf, move |img| {
                tx.send(img).unwrap();
                None
            });
            rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap()
        };
        assert!(Arc::ptr_eq(&current, &capture(0, Default::default())));
        let xf = save::transform_of(6);
        assert_eq!(*capture(3, xf), save::apply_transform(&decoded.content.image_at(3).unwrap(), xf));
    }

    /// Uses the real copy action and system clipboard; run explicitly on a desktop.
    #[cfg(windows)]
    #[test]
    #[ignore = "writes to the system clipboard"]
    fn copying_gif_preserves_animation_on_the_clipboard() {
        fn copy(app: &mut App) {
            app.copy_image();
            let notice = app.rx.recv_timeout(std::time::Duration::from_secs(5)).expect("copy finished");
            assert!(matches!(notice, Notice::Toast(ref text) if text == tr().copied));
        }

        let mut bytes = Vec::new();
        {
            let mut encoder = gif::Encoder::new(&mut bytes, 2, 1, &[255, 0, 0, 0, 255, 0]).unwrap();
            encoder.set_repeat(gif::Repeat::Infinite).unwrap();
            for (colour, delay) in [(0, 4), (1, 12)] {
                let frame = gif::Frame { width: 2, height: 1, delay, buffer: vec![colour; 2].into(), ..Default::default() };
                encoder.write_frame(&frame).unwrap();
            }
        }
        let path = std::env::temp_dir().join(format!("liteview-复制动图-{}.GIF", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = arboard::Clipboard::new().and_then(|mut cb| cb.clear());
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(path.clone());
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let opts = crate::decode::Options { anim_cache: 8, ..Default::default() };
        let decoded = Arc::new(crate::decode::decode_file(&path, &opts).unwrap());
        assert_eq!(decoded.content.frame_count(), 2);
        assert!(matches!(&decoded.content, crate::decode::Content::Animation { frames, source: Some(_), .. } if frames.len() == 1));
        app.cur = Some(crate::app::Current { path: path.clone(), loaded: None, preview: None, since: std::time::Instant::now(), clipboard: false });
        app.on_loaded(Ok(decoded));
        let still = image::RgbaImage::from_pixel(3, 2, image::Rgba([20, 40, 60, 128]));
        let mut cb = arboard::Clipboard::new().unwrap();
        for paused in [false, true] {
            if paused {
                app.play.as_mut().unwrap().step(1);
                app.view.xf.rotate(true);
            }
            // A previous image copy must not remain as a preferred static fallback.
            crate::clipboard::set_image(still.clone()).unwrap();
            copy(&mut app);
            let pasted_frames = match crate::clipboard::get() {
                crate::clipboard::Content::Files(files) => {
                    assert_eq!(files.len(), 1);
                    assert_eq!(std::fs::read(&files[0]).unwrap(), bytes, "original frames, timing and looping survive copying");
                    crate::decode::decode_file(&files[0], &Default::default()).unwrap().content.frame_count()
                }
                crate::clipboard::Content::Image(_) => 1,
                _ => panic!("no pasteable image on the clipboard"),
            };
            assert_eq!(pasted_frames, 2, "copying an animated GIF must not flatten it to one frame");
            assert!(cb.get_image().is_err(), "stale PNG / DIB must not compete with the GIF");
        }

        app.paste();
        let notice = app.rx.recv_timeout(std::time::Duration::from_secs(5)).expect("paste finished");
        assert!(matches!(notice, Notice::Paste(_, Paste::File(ref p)) if p.canonicalize().unwrap() == path.canonicalize().unwrap()));

        // A missing source reports failure instead of silently copying one frame.
        std::fs::remove_file(&path).unwrap();
        crate::clipboard::set_image(still.clone()).unwrap();
        app.copy_image();
        let notice = app.rx.recv_timeout(std::time::Duration::from_secs(5)).expect("copy finished");
        assert!(matches!(notice, Notice::Toast(ref text) if text != tr().copied));
        assert_eq!(cb.get_image().unwrap().bytes.as_ref(), still.as_raw());

        // Copying a transparent, rotated static image after a GIF still uses pixels.
        cb.set().file_list(&[std::env::current_exe().unwrap()]).unwrap();
        app.show_pasted(crate::decode::from_rgba(still.clone(), "PNG"));
        app.view.xf.rotate(true);
        copy(&mut app);
        assert!(cb.get().file_list().is_err(), "no stale file after copying pixels");
        let crate::clipboard::Content::Image(pasted) = crate::clipboard::get() else { panic!("expected static image") };
        assert_eq!(pasted, save::apply_transform(&still, app.view.xf));
    }

    #[test]
    fn save_as_keeps_the_colour_profile_and_follows_the_exif_setting() {
        use exif::{Field, In, Tag, Value};
        let fields = [
            Field { tag: Tag::Make, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"TestCam".to_vec()]) },
            Field { tag: Tag::Orientation, ifd_num: In::PRIMARY, value: Value::Short(vec![6]) },
        ];
        let mut w = exif::experimental::Writer::new();
        for f in &fields {
            w.push_field(f);
        }
        let mut raw = std::io::Cursor::new(Vec::new());
        w.write(&mut raw, false).unwrap();
        let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([20, 40, 60, 255]));
        let png = save::encode_with(&img, Format::Png, 90, &save::Meta { exif: Some(raw.into_inner()), icc: Some(b"wide gamut".to_vec()) }).unwrap();
        let info = crate::decode::decode_bytes(&png, "png", &Default::default()).unwrap().info;
        let kept = save_as_meta(&info, true);
        assert_eq!(kept.icc.as_deref(), Some(&b"wide gamut"[..]));
        let exif = exif::Reader::new().read_raw(kept.exif.expect("EXIF kept")).unwrap();
        assert_eq!(exif.get_field(Tag::Orientation, In::PRIMARY).and_then(|f| f.value.get_uint(0)), Some(1), "pixels are already turned");
        assert!(exif.get_field(Tag::Make, In::PRIMARY).is_some());
        let dropped = save_as_meta(&info, false);
        assert!(dropped.exif.is_none());
        assert_eq!(dropped.icc.as_deref(), Some(&b"wide gamut"[..]), "the profile describes the pixels, so it stays");
    }

    #[test]
    fn rotation_save_composes_every_exif_direction_pair() {
        for first in 1..=8 {
            for second in 1..=8 {
                let save = RotationSave { target: save::transform_of(first), queued: None, after: None, reloading: false };
                assert_eq!(save::compose(first, save.remaining(save::transform_of(second))), second);
            }
        }
    }

    #[test]
    fn rapid_rotation_saves_apply_the_queued_transform_before_navigating() {
        use std::time::{Duration, Instant};

        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(1, Default::default(), 1 << 24), Default::default(), &ctx);
        let source = image::RgbaImage::from_fn(37, 23, |x, y| image::Rgba([(x * 7) as u8, (y * 11) as u8, (x + y * 37) as u8, 255]));
        let dir = std::env::temp_dir().join(format!("liteview-rapid-rotation-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("first.png");
        let next = dir.join("next.png");
        let bytes = save::encode(&source, Format::Png, 90).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        std::fs::write(&next, bytes).unwrap();
        app.folder.files = vec![path.clone(), next.clone()];
        app.cur = Some(crate::app::Current {
            path: path.clone(),
            loaded: Some(Ok(Arc::new(crate::decode::decode_file(&path, &Default::default()).unwrap()))),
            preview: None,
            since: Instant::now(),
            clipboard: false,
        });
        app.view.xf.rotate(true);
        app.save_rotation(None);
        app.save_rotation(None);
        app.view.xf.rotate(true);
        let desired = app.view.xf;
        app.save_rotation(None);
        assert_eq!(app.rotation_save.as_ref().and_then(|save| save.queued), Some(desired));
        assert_eq!(app.navigate(1), crate::app::flip::Nav::Stopped);
        assert!(app.dialog.is_none());

        let deadline = Instant::now() + Duration::from_secs(8);
        while app.rotation_save.is_some() || app.current_info().is_none() {
            assert!(Instant::now() < deadline, "rotation save did not finish");
            app.poll_notices(&ctx);
            app.poll_loader(&ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(app.cur.as_ref().unwrap().path, next);
        assert!(app.view.xf.is_identity());
        assert_eq!(app.current_info().unwrap().width, source.width());
        let saved = crate::decode::decode_file(&path, &Default::default()).unwrap();
        assert_eq!(**saved.first_image(), save::apply_transform(&source, desired));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(next).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn pasting_pixels_waits_for_the_unsaved_rotation_decision() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let image = |width| crate::decode::from_rgba(image::RgbaImage::new(width, 10), "PNG");
        app.show_pasted(image(12));
        app.cur.as_mut().unwrap().clipboard = false;
        app.view.xf.rotate(true);
        for width in [21, 34] {
            app.tx.send(Notice::Paste(app.paste_epoch, Paste::Image(Box::new(image(width))))).unwrap();
            app.poll_notices(&ctx);
            assert!(app.needs_rotation_prompt());
            assert_eq!(app.current_info().unwrap().width, 12);
            let Some(Dialog::SaveRotation { after }) = app.dialog.take() else { panic!("missing prompt") };
            if width == 34 {
                app.resume(after, &ctx);
            }
        }
        assert_eq!(app.current_info().unwrap().width, 34);
        assert!(app.cur.as_ref().unwrap().clipboard);
        assert!(app.view.xf.is_identity());
        app.rotation_save = Some(RotationSave { target: Default::default(), queued: None, after: None, reloading: true });
        app.tx.send(Notice::Paste(app.paste_epoch, Paste::Image(Box::new(image(55))))).unwrap();
        app.poll_notices(&ctx);
        assert_eq!(app.current_info().unwrap().width, 34);
        app.finish_rotation_reload(&ctx);
        assert_eq!(app.current_info().unwrap().width, 55);
    }

    #[test]
    fn deleting_during_initial_scan_loads_a_surviving_neighbor() {
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, sort_explorer: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(1, Default::default(), 1 << 20), Default::default(), &ctx);
        let dir = std::env::temp_dir().join(format!("liteview-scan-delete-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("first.png");
        let next = dir.join("next.png");
        let bytes = save::encode(&image::RgbaImage::new(7, 3), Format::Png, 90).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        std::fs::write(&next, bytes).unwrap();
        app.folder = crate::viewer::folder::Folder::open(&path, app.settings.order(), None);
        assert!(app.folder.scanning());
        std::fs::remove_file(&path).unwrap();
        app.deleting = Some(path);
        app.delete_finished(true, Ok(()));
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.folder.scanning() || app.cur.as_ref().is_some_and(|c| c.loaded.is_none()) {
            assert!(Instant::now() < deadline);
            app.poll_loader(&ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        std::fs::remove_file(&next).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert_eq!(app.folder.current(), Some(next.as_path()));
        assert_eq!(app.current_info().unwrap().width, 7);
    }

    #[test]
    fn failed_rotation_reload_warns_and_cancels_pending_close() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.cur = Some(crate::app::Current {
            path: "rotated.png".into(), loaded: Some(Err(crate::decode::Error::Unsupported)), preview: None,
            since: std::time::Instant::now(), clipboard: false,
        });
        app.rotation_save = Some(RotationSave {
            target: save::transform_of(6), queued: Some(save::transform_of(3)), after: Some(After::Close), reloading: true,
        });
        app.finish_rotation_reload(&ctx);
        assert!(app.rotation_save.is_none() && !app.allow_close);
        assert_eq!(app.toast.unwrap().0, tr().rotation_reload_failed);
    }

    #[test]
    fn delete_only_clears_the_current_image_and_rotation_on_success() {
        let ctx = egui::Context::default();
        let settings = crate::settings::Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let path = std::path::PathBuf::from("still-here.png");
        app.folder = crate::viewer::folder::Folder::single(path.clone());
        app.cur = Some(crate::app::Current { path: path.clone(), loaded: None, preview: None, since: std::time::Instant::now(), clipboard: false });
        app.deleting = Some(path.clone());
        app.view.xf.rotate(true);
        app.delete_finished(false, Err("locked".to_owned()));
        assert_eq!(app.folder.current(), Some(path.as_path()));
        assert_eq!(app.cur.as_ref().map(|current| current.path.as_path()), Some(path.as_path()));
        assert_eq!(app.view.xf.rotation, 1);
        assert!(app.deleting.is_none());

        app.deleting = Some(path);
        app.delete_finished(true, Ok(()));
        assert!(app.folder.is_empty());
        assert!(app.cur.is_none());
        assert!(app.view.xf.is_identity());
    }
}
