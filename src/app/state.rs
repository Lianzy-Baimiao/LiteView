//! 打开、切换图片；解码完成后换上新图（预读过的图先显示缩略图）。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::flip::Nav;
use super::{After, App, Current, Dialog, FileStamp, Shown, Tex};

/// 放大看过后回到适应窗口，停多久放掉原图
const SETTLE: Duration = Duration::from_secs(3);
const SAVE_NOTICE_WINDOW: Duration = Duration::from_secs(3);
use crate::decode::{Content, Decoded};
use crate::i18n::tr;
use crate::viewer::folder::{Folder, Polled, Step, same_path};
use crate::viewer::loader::{Loaded, Preview};
use crate::viewer::playback::Playback;
use crate::viewer::texture::{AnimTexture, StillTextures};

impl App {
    /// 打开一个文件（命令行、拖入、Ctrl+O、粘贴的文件）
    pub(crate) fn open_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.open_with_tool(path, None, ctx);
    }

    pub(super) fn open_with_tool(&mut self, path: PathBuf, tool: Option<super::edit::Tool>, ctx: &egui::Context) {
        self.rename = None;
        if self.defer_for_rotation(After::Open(path.clone(), tool)) {
            return;
        }
        let same_dir = self.folder.current().and_then(|c| c.parent()) == path.parent() && !self.folder.scanning();
        let order = self.settings.order();
        match self.folder.files.iter().position(|p| p == &path) {
            Some(i) if same_dir => {
                self.folder.go(i);
                // 跟随资源管理器：每次从外面打开都重新问一次（在资源管理器里改了排序再双击，就按新的）
                if order.explorer {
                    self.folder.rescan(order, Some(ctx.clone()));
                }
            }
            _ => self.folder = Folder::open(&path, order, Some(ctx.clone())),
        }
        self.show_current();
        self.pending_edit = tool;
    }

    /// 显示 folder 的当前项；解码完成前继续显示旧图
    pub(crate) fn show_current(&mut self) {
        // 外部打开、拖入、文件夹重扫都可能换图，旧文件的确认框不能跟到新图上。
        if matches!(self.dialog, Some(Dialog::Delete { .. } | Dialog::SaveRotation { .. })) {
            self.dialog = None;
        }
        self.rename = None;
        self.pending_edit = None;
        self.pending_action = None;
        self.paste_epoch += 1;
        self.reduced.reset();
        self.thumbnails.set_allowed(false);
        let Some(path) = self.folder.current().map(PathBuf::from) else {
            self.cur = None;
            self.tex = Tex::None;
            self.shown = None;
            self.play = None;
            self.loader.release();
            return;
        };
        self.cur = Some(Current { path: path.clone(), loaded: None, preview: None, since: Instant::now(), clipboard: false });
        self.sharp_svg.reset();
        self.full_requested = false;
        self.settle_since = None;
        self.loader.request(&path);
        self.sync_current();
        self.loader.preload(&self.folder.neighbors(self.settings.preload as usize));
    }

    /// 要原图像素（放大到缩略图不够清楚、编辑、复制、另存为）：留住或马上解码，到了之后换上
    pub(crate) fn want_full(&mut self) {
        let Some(c) = self.cur.as_ref().filter(|c| !c.clipboard && c.loaded.is_none()) else { return };
        if !self.full_requested {
            self.full_requested = true;
            let path = c.path.clone();
            self.loader.want_full(&path);
        }
    }

    /// 把缓存里的状态反映到画面上：先显示缩略图；要原图时换上原图；不再需要时（停在适应窗口 3 秒）换回缩略图、放掉原图
    fn sync_current(&mut self) {
        let Some(c) = &self.cur else { return };
        // 编辑中由画布持有当前内容。等退出后再把外部变更产生的预览或原图换上。
        if c.clipboard || self.editor.is_some() {
            return;
        }
        let path = c.path.clone();
        let showing_full = c.loaded.is_some();
        let shown_preview = c.preview.clone();
        let full = self.loader.get(&path);
        let fresh = self.loader.fresh_preview(&path);
        // 停在这张缩略图的比例上（适应窗口），换成它就和原图准确缩小一样
        let (reset, animating, zoom) = (self.pending_reset, self.view.animating(), self.view.zoom);
        let fits = move |p: &Preview| !reset && !animating && (zoom - p.zoom).abs() < 1e-5;
        if !showing_full {
            match (shown_preview, fresh, full) {
                // 还什么都没显示：按当前窗口做的缩略图优先，然后是原图（第一张图、动图、比窗口小的图、打不开），
                // 最后是按之前窗口大小做的缩略图（先拉伸着显示，新的解完换上）
                (None, Some(p), _) => self.on_preview(p),
                (None, None, Some(l)) => self.on_loaded(l),
                (None, None, None) => {
                    if let Some(p) = self.loader.preview(&path) {
                        self.on_preview(p);
                    }
                }
                // 窗口大小变了：有按新大小做的缩略图、比例对上了就换上，不用原图
                (Some(old), Some(p), _) if !Arc::ptr_eq(&old, &p) && fits(&p) && self.pending_action.is_none() && self.pending_edit.is_none() => {
                    self.swap_to_preview(p);
                    if self.full_requested {
                        self.full_requested = false;
                        self.loader.release_full(&path);
                    }
                }
                (Some(_), _, Some(l)) if self.full_requested || l.is_err() => self.on_upgrade(l),
                _ => {}
            }
            return;
        }
        if reset || animating || self.pending_action.is_some() || self.pending_edit.is_some() {
            self.settle_since = None;
            return;
        }
        let fresh = fresh.filter(|p| fits(p));
        // Ctrl+0 的比例可能不同于默认打开方式。只复用完整画面，保留尚未保存的变换所需的原图。
        let reusable = if fresh.is_none() && self.view.fitted && self.view.xf.is_identity() && zoom < 0.999
            && let (Tex::Still(t), Some(Ok(decoded))) = (&self.tex, &c.loaded)
        {
            t.complete_texture(zoom).map(|tex| (decoded, tex))
        } else {
            None
        };
        if fresh.is_none() && reusable.is_none() {
            self.settle_since = None;
            return;
        }
        // 初次显示可以马上用缓存的缩略图。看过原图则等待 3 秒，避免来回缩放反复解码。
        if self.full_requested || reusable.is_some() {
            let since = *self.settle_since.get_or_insert_with(Instant::now);
            let wait = SETTLE.saturating_sub(since.elapsed());
            if !wait.is_zero() {
                self.ctx.request_repaint_after(wait);
                return;
            }
        }
        let preview = fresh.or_else(|| {
            let (decoded, tex) = reusable?;
            self.loader.reuse_preview(&path, decoded, zoom, tex)
        });
        if let Some(p) = preview {
            self.swap_to_preview(p);
            self.full_requested = false;
            self.loader.release_full(&path);
        }
    }

    /// 换回缩略图：缩放、位置、旋转都不动；原图的纹理和像素放掉
    fn swap_to_preview(&mut self, p: Arc<Preview>) {
        let Some(cur) = &mut self.cur else { return };
        log::debug!("换回缩略图 {}", cur.path.display());
        cur.loaded = None;
        cur.preview = Some(p.clone());
        self.settle_since = None;
        self.tex = Tex::Still(StillTextures::preview("image", &p));
    }

    /// 正在看的图的信息（原图，或只解了缩略图时缩略图带的那份）
    pub(crate) fn current_info(&self) -> Option<&crate::decode::Info> {
        let c = self.cur.as_ref()?;
        match &c.loaded {
            Some(Ok(d)) => Some(&d.info),
            _ => c.preview.as_ref().map(|p| &p.info),
        }
    }

    /// 转了、而且能存回原文件（按文件内容认出的格式；动图等存不回去，见 `save::can_save_rotation`）
    pub(crate) fn needs_rotation_prompt(&self) -> bool {
        self.rotation_unsaved() && self.current_info().is_some_and(|i| crate::save::can_save_rotation(i.format))
    }

    /// 转了还没存的文件里的图（不管能不能存回去）
    pub(crate) fn rotation_unsaved(&self) -> bool {
        !self.view.xf.is_identity() && self.cur.as_ref().is_some_and(|c| !c.clipboard)
    }

    /// 上一张 / 下一张；到头、循环、只有一张时在画布左下角提示
    pub(crate) fn navigate(&mut self, delta: isize) -> Nav {
        if self.defer_for_rotation(After::Step(delta)) {
            return Nav::Stopped;
        }
        let t = tr();
        let nav = match self.folder.step(delta, self.settings.wrap_around) {
            Step::Moved => Nav::Moved,
            Step::Wrapped => {
                self.show_toast(if delta > 0 { t.wrapped_first } else { t.wrapped_last });
                Nav::Wrapped
            }
            Step::AtEdge => {
                self.show_toast(if delta > 0 { t.at_last } else { t.at_first });
                return Nav::Stopped;
            }
            Step::Single => {
                if !self.folder.scanning() && self.cur.is_some() {
                    self.show_toast(t.only_one);
                }
                return Nav::Stopped;
            }
        };
        self.show_current();
        nav
    }

    pub(crate) fn go(&mut self, index: usize) {
        if self.defer_for_rotation(After::Go(index)) {
            return;
        }
        if index != self.folder.index && index < self.folder.len() {
            self.folder.go(index);
            self.show_current();
        }
    }

    /// 确认框之后继续
    pub(crate) fn resume(&mut self, after: After, ctx: &egui::Context) {
        self.view.xf = Default::default();
        match after {
            After::Step(d) => {
                self.navigate(d);
            }
            After::Go(i) => self.go(i),
            After::Open(p, tool) => self.open_with_tool(p, tool, ctx),
            After::Paste(image) => self.show_pasted(*image),
            After::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(crate) fn poll_loader(&mut self, ctx: &egui::Context) {
        // 编辑期间保持文件夹游标与文档绑定。退出后再合并扫描结果，此时保存可能已重建原文件。
        if self.editor.is_none() && self.rotation_save.is_none() {
            self.poll_folder(ctx);
        }
        self.loader.poll();
        // 结果也可能是 request / preload 时收进缓存的，所以每帧直接看缓存
        self.sync_current();
        self.finish_rotation_reload(ctx);
        // 换回缩略图时界面放掉了原图，再让下一张预读开始（不然两张大图的像素会同时在内存里）
        self.loader.wake();
    }

    fn poll_folder(&mut self, ctx: &egui::Context) {
        match self.folder.poll() {
            Polled::Nothing => {}
            Polled::Changed => {
                if self.cur.is_none() && self.folder.current().is_some() {
                    self.show_current();
                } else {
                    self.loader.preload(&self.folder.neighbors(self.settings.preload as usize));
                }
                ctx.request_repaint();
            }
            // 当前图被外部删除或移走：和在这里删除一样显示下一张
            Polled::CurrentGone => {
                self.view.xf = Default::default();
                self.show_toast(tr().err_not_found);
                self.show_current();
            }
        }
    }

    /// 手动重新读取文件列表和资源管理器顺序。正在扫描时复用本轮结果。
    pub(crate) fn refresh_folder(&mut self, ctx: &egui::Context) {
        if !self.folder.scanning() {
            self.folder.rescan(self.settings.order(), Some(ctx.clone()));
        }
    }

    pub(super) fn remember_save(&mut self, path: &Path, stamp: Option<FileStamp>) {
        self.self_saved.retain(|(p, _, t)| t.elapsed() < SAVE_NOTICE_WINDOW && !same_path(p, path));
        if let Some(stamp) = stamp {
            self.self_saved.push((path.to_path_buf(), stamp, Instant::now()));
        }
    }

    /// Windows 只改大小写时，旧名和新名可能一起送达。只过滤同一批、版本仍匹配的通知。
    fn filter_own_changes(&mut self, paths: &mut Vec<PathBuf>) {
        self.self_saved.retain(|(path, stamp, at)| {
            if at.elapsed() >= SAVE_NOTICE_WINDOW {
                return false;
            }
            if !paths.iter().any(|p| same_path(p, path)) {
                return true;
            }
            if FileStamp::read(path) == Some(*stamp) {
                paths.retain(|p| !same_path(p, path));
            }
            false
        });
    }

    /// 监听当前文件夹：列表变化时重新扫描；图片被外部修改后丢掉缓存，当前图重新载入
    pub(crate) fn poll_watch(&mut self, ctx: &egui::Context) {
        if self.rotation_save.is_some() {
            return;
        }
        let dir = self.cur.as_ref().filter(|c| !c.clipboard).and_then(|_| self.folder.dir()).map(PathBuf::from);
        if dir != self.watch_dir {
            self.thumbnails.clear();
            self.watch = dir.as_deref().and_then(|d| crate::viewer::watch::Watch::new(d, ctx.clone()));
            self.watch_dir = dir;
        }
        let Some(mut changes) = self.watch.as_mut().and_then(|w| w.poll(ctx)) else { return };
        self.filter_own_changes(&mut changes.paths);
        for p in &changes.paths {
            self.thumbnails.invalidate(p);
            self.loader.forget(p);
        }
        if changes.list {
            self.folder.rescan(self.settings.order(), Some(ctx.clone()));
        }
        let reload = self.cur.as_ref().is_some_and(|c| !c.clipboard && changes.paths.iter().any(|p| same_path(p, &c.path)) && c.path.exists());
        if reload && !self.needs_rotation_prompt() {
            log::info!("当前图被外部修改，重新载入");
            self.reload_current();
        }
    }

    /// 重新解码当前图（文件被修改、保存之后）
    pub(crate) fn reload_current(&mut self) {
        self.reduced.reset();
        let Some(c) = &mut self.cur else { return };
        let path = c.path.clone();
        self.loader.forget(&path);
        self.thumbnails.invalidate(&path);
        c.loaded = None;
        c.preview = None;
        if let Some(ed) = &mut self.editor {
            ed.doc.viewer_replaced();
        }
        c.since = Instant::now();
        self.full_requested = false;
        self.settle_since = None;
        self.loader.request(&path);
        self.sync_current();
    }

    /// 开始显示另一张图：复位旋转、播放。「锁定缩放」时保持缩放比例（同样尺寸的图连位置也保持，方便对比；
    /// 尺寸不同时放在中间）；正「适应窗口」着的照样适应新图
    fn begin_show(&mut self, shown: Shown) {
        self.info = None;
        self.view.xf = self.rotation_save.as_ref().map_or_else(Default::default, |save| save.remaining(self.view.xf));
        self.play = None;
        let before = self.shown.replace(shown);
        let same = before.is_some_and(|b| (b.width, b.height) == (shown.width, shown.height));
        if !self.settings.lock_zoom || self.view.fitted || before.is_none() {
            self.pending_reset = true;
        } else {
            self.view.settle(self.canvas);
            if !same {
                self.view.offset = egui::Vec2::ZERO;
            }
        }
        if self.settings.fit_window {
            self.pending_window_fit = true;
        }
    }

    /// 切到预读的图：先显示缩略图，原图解完后 `on_upgrade`
    fn on_preview(&mut self, p: Arc<Preview>) {
        let Some(cur) = &mut self.cur else { return };
        log::debug!("先显示缩略图 {}", cur.path.display());
        cur.preview = Some(p.clone());
        self.begin_show(Shown { width: p.info.width, height: p.info.height, has_alpha: p.info.has_alpha, translucent: p.info.translucent });
        self.tex = Tex::Still(StillTextures::preview("image", &p));
    }

    /// 显示缩略图时原图解完了：直接换上，缩放、位置、旋转都不动
    fn on_upgrade(&mut self, l: Loaded) {
        if let (Ok(d), Tex::Still(t)) = (&l, &mut self.tex)
            && let Content::Still { image, levels } = &d.content
            && self.shown.is_some_and(|s| (s.width, s.height) == (d.info.width, d.info.height))
        {
            t.upgrade(image.clone(), levels);
            if let Some(cur) = &mut self.cur {
                log::debug!("换上原图 {}", cur.path.display());
                cur.loaded = Some(l.clone());
                cur.preview = None;
            }
            return;
        }
        // 动图、打不开、或文件在这期间变了：当新图处理
        self.on_loaded(l);
    }

    /// 当前图解码完成：换纹理、重置显示
    pub(crate) fn on_loaded(&mut self, l: Loaded) {
        let Some(cur) = &mut self.cur else { return };
        cur.loaded = Some(l.clone());
        cur.preview = None;
        // 当新图处理（包括文件在外面改了、重新载入）：之前按旧内容重画的不要了
        self.sharp_svg.reset();
        match l {
            Ok(d) => {
                self.begin_show(Shown { width: d.info.width, height: d.info.height, has_alpha: d.info.has_alpha, translucent: d.info.translucent });
                match &d.content {
                    Content::Still { image, levels } => {
                        self.tex = Tex::Still(StillTextures::new("image", image.clone(), levels));
                    }
                    Content::Animation { delays, plays, .. } => {
                        let s = &self.settings;
                        let mut p = Playback::new(delays.len(), *plays, s.anim_autoplay, s.anim_always_loop);
                        p.set_speed(s.anim_speed);
                        self.play = Some(p);
                        self.tex = Tex::Anim {
                            decoded: d.clone(),
                            tex: AnimTexture::new(),
                            frames: crate::viewer::animation::AnimationFrames::new(d.clone(), self.ctx.clone()),
                        };
                    }
                }
            }
            Err(_) => {
                self.view.xf = Default::default();
                self.play = None;
                self.tex = Tex::None;
                self.shown = None;
            }
        }
    }

    pub(super) fn paste_or_prompt(&mut self, image: Box<Decoded>) {
        if self.rotation_save.is_some() || self.needs_rotation_prompt() {
            self.defer_for_rotation(After::Paste(image));
        } else {
            self.show_pasted(*image);
        }
    }

    /// 粘贴的图片（没有源文件）
    pub(crate) fn show_pasted(&mut self, d: Decoded) {
        self.reduced.reset();
        self.paste_epoch += 1;
        self.paste_seq += 1;
        self.pending_edit = None;
        self.folder = Folder::empty();
        self.loader.release();
        let path = PathBuf::from(format!("clipboard-{}.png", self.paste_seq));
        self.cur = Some(Current { path, loaded: None, preview: None, since: Instant::now(), clipboard: true });
        self.full_requested = false;
        self.settle_since = None;
        self.pending_action = None;
        self.on_loaded(Ok(Arc::new(d)));
    }

    /// 正在显示的解码结果（只显示缩略图时是 None，要像素时先 `want_full`）
    pub(crate) fn decoded(&self) -> Option<&Arc<Decoded>> {
        self.cur.as_ref()?.loaded.as_ref()?.as_ref().ok()
    }

    /// 有图可以操作（原图，或按窗口缩好的缩略图）
    pub(crate) fn has_image(&self) -> bool {
        self.decoded().is_some() || self.cur.as_ref().is_some_and(|c| c.preview.is_some())
    }

    pub(crate) fn is_animated(&self) -> bool {
        self.decoded().is_some_and(|d| d.is_animated())
    }

    /// 打印对话框开着（快捷键都不处理）
    pub(crate) fn printing(&self) -> bool {
        #[cfg(windows)]
        {
            self.print.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    /// 开着对话框（确认框、设置、重命名、打印）：查看模式的快捷键和浮动工具栏都不出来
    pub(crate) fn modal_open(&self) -> bool {
        self.dialog.is_some() || self.settings_modal() || self.rename.is_some() || self.printing()
    }

    /// 设置画在图片窗口里（盖住图片、挡住快捷键）：其它系统都这样；Windows 上开在单独的窗口里，建不起来时才这样
    pub(crate) fn settings_modal(&self) -> bool {
        self.settings_page.is_some() && (!cfg!(windows) || self.settings_window_failed)
    }

    /// 打开设置（Ctrl+,、右键菜单）；已经开着时换到 page（None = 不换页），单独的设置窗口拿到最前面
    pub(crate) fn open_settings(&mut self, page: Option<super::settings_ui::Page>) {
        match (&mut self.settings_page, page) {
            (Some(cur), Some(p)) => *cur = p,
            (Some(_), None) => {}
            (none, p) => *none = Some(p.unwrap_or_default()),
        }
        self.settings_focus = true;
    }

    /// 图片窗口里的对话框：窗口为它变大着时放在图片那块的中间、只压暗图片（窗口其余地方透明，压暗会是一大块灰）
    pub(crate) fn modal(&self, id: egui::Id, ctx: &egui::Context) -> egui::Modal {
        let m = egui::Modal::new(id);
        match self.grown_box {
            Some(b) => m
                .backdrop_color(egui::Color32::TRANSPARENT)
                .area(egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, b.center() - ctx.content_rect().center())),
            None => m,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{App, Shown};
    use crate::settings::Settings;
    use crate::viewer::loader::Loader;

    fn app(lock: bool) -> App {
        let settings = Settings { ask_default_app: false, lock_zoom: lock, ..Default::default() };
        App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &egui::Context::default())
    }

    #[test]
    fn only_the_matching_save_notification_is_ignored() {
        let mut app = app(false);
        let path = std::env::temp_dir().join(format!("liteview-saved-{}.jpg", std::process::id()));
        std::fs::write(&path, b"first").unwrap();
        app.remember_save(&path, super::FileStamp::read(&path));
        let mut paths = vec![path.clone(), "other.jpg".into()];
        #[cfg(windows)]
        paths.push(path.with_extension("JPG"));
        app.filter_own_changes(&mut paths);
        assert_eq!(paths, vec![std::path::PathBuf::from("other.jpg")]);
        let mut paths = vec![path.clone()];
        app.filter_own_changes(&mut paths);
        assert_eq!(paths, std::slice::from_ref(&path));
        app.remember_save(&path, super::FileStamp::read(&path));
        std::fs::write(&path, b"external change").unwrap();
        app.filter_own_changes(&mut paths);
        assert_eq!(paths, std::slice::from_ref(&path));
        app.remember_save(&path, super::FileStamp::read(&path));
        std::fs::remove_file(&path).unwrap();
        app.filter_own_changes(&mut paths);
        assert_eq!(paths, std::slice::from_ref(&path));
    }

    #[test]
    fn lock_zoom_keeps_the_zoom_for_any_size_and_the_position_only_for_the_same_size() {
        let shown = |width, height| Shown { width, height, has_alpha: false, translucent: false };
        let mut a = app(true);
        a.canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        a.begin_show(shown(4000, 3000));
        a.pending_reset = false;
        // 放大到 50%、挪了位置
        (a.view.zoom, a.view.fitted, a.view.offset) = (0.5, false, egui::vec2(30.0, -20.0));
        // 同样尺寸：缩放、位置都保持
        a.begin_show(shown(4000, 3000));
        assert!(!a.pending_reset);
        assert_eq!((a.view.zoom, a.view.offset), (0.5, egui::vec2(30.0, -20.0)));
        // 尺寸不同：缩放保持，放在中间（以前这里会重新适应窗口）
        a.begin_show(shown(1200, 1600));
        assert!(!a.pending_reset);
        assert_eq!((a.view.zoom, a.view.offset), (0.5, egui::Vec2::ZERO));
        // 正「适应窗口」着：照样适应新图
        a.view.fitted = true;
        a.begin_show(shown(640, 480));
        assert!(a.pending_reset);
        // 不锁：每张都重新适应
        let mut b = app(false);
        b.begin_show(shown(4000, 3000));
        (b.pending_reset, b.view.fitted) = (false, false);
        b.begin_show(shown(4000, 3000));
        assert!(b.pending_reset);
    }
}
