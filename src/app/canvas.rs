//! 画布：背景、棋盘格、图片；拖动平移（带惯性）、滚轮缩放、双击切换；空状态 / 出错 / 加载中。

use crate::shortcuts::Action;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CursorIcon, FontId, Rect, Sense, Vec2, vec2};

use super::frameless::SeeThrough;
use super::{App, Tex};
use crate::decode::Error;
use crate::i18n::tr;
use crate::settings::{Background, DoubleClick, FitMode, WheelAction};
use crate::ui::{icons, theme, widgets};
use crate::viewer::loader::Target;
use crate::viewer::texture::paint_checker;
use crate::viewer::view::{View, WHEEL_STEP, snap, wheel_lines};

/// 微软商店：HEIF 图像扩展、AV1 视频扩展、VP9 视频扩展（WebM 表情包）
const STORE_HEIF: &str = "ms-windows-store://pdp/?ProductId=9PMMSR1CGPWG";
const STORE_AV1: &str = "ms-windows-store://pdp/?ProductId=9MVZQVXJBQ9V";
const STORE_VP9: &str = "ms-windows-store://pdp/?ProductId=9N4D0MSMP0PT";

fn paint_margins(painter: &egui::Painter, canvas: Rect, image: Rect, color: Color32) {
    let visible = image.intersect(canvas);
    if !visible.is_positive() {
        painter.rect_filled(canvas, 0.0, color);
        return;
    }
    let band = canvas.with_min_y(visible.top()).with_max_y(visible.bottom());
    for margin in [canvas.with_max_y(visible.top()), canvas.with_min_y(visible.bottom()), band.with_max_x(visible.left()), band.with_min_x(visible.right())] {
        if margin.is_positive() {
            painter.with_clip_rect(margin).rect_filled(canvas, 0.0, color);
        }
    }
}

impl App {
    pub(super) fn viewer_background(&self, theme_canvas: Color32) -> Color32 {
        match self.settings.background {
            Background::Theme | Background::Checker => theme_canvas,
            Background::Black => Color32::BLACK,
            Background::White => Color32::WHITE,
            Background::Custom => {
                let [red, green, blue] = self.settings.background_rgb;
                Color32::from_rgb(red, green, blue)
            }
        }
    }

    /// 预读的缩略图按新打开时的显示方式缩小（画布 = 查看时的整个窗口），切过去时就是要显示的样子。
    /// 在收取解码结果之前调用，第一帧就排上的预读也知道窗口大小
    pub(crate) fn update_target(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx();
        let max_side = ctx.input(|i| i.max_texture_side) as u32;
        self.loader.set_target(Target { fit: self.settings.fit_mode, canvas: ui.max_rect().size(), ppp: ctx.pixels_per_point(), max_side });
    }

    pub(crate) fn canvas_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = theme::palette(&ctx);
        // 窗口为了菜单、对话框、图片信息变大着：画布只占图片那块（在屏幕上没动），其余透明
        let full = ui.max_rect();
        let rect = self.grown_box.unwrap_or(full);
        let image = self.shown.map(|shown| {
            let size = self.view.shown_size(shown.width, shown.height);
            (shown, self.update_view(&ctx, rect, size, self.settings.fit_mode))
        });
        if image.is_none() {
            self.canvas = rect;
        }
        let floating_image = image.is_some() && self.floating_frameless(&ctx) && !self.modal_open();
        if image.is_some() {
            self.advance_animation(&ctx);
        }
        let image_wanted = floating_image && match &mut self.tex {
            Tex::Anim { frames, .. } => frames.translucent(),
            _ => self.shown.is_some_and(|shown| shown.translucent),
        };
        let opacity = self.settings.background_opacity.filter(|_| floating_image && self.settings.background == Background::Custom);
        let margin_wanted = opacity.is_some_and(|percent| percent < 100) && image.is_some_and(|(_, bounds)| !bounds.contains_rect(rect));
        let can = self.see_through_avail == SeeThrough::Yes;
        // 变大着的窗口图片那块以外都透明（不能透明的窗口照旧整个铺背景）
        let outside_clear = self.grown.is_some() && can;
        self.see_through = can && (image_wanted || margin_wanted || self.grown.is_some());
        let image_clear = image_wanted && can;
        // 等别的提示（Ctrl+B 的「无边框」说明）显示完再提示
        if (image_wanted || margin_wanted) && self.see_through_avail == SeeThrough::Restart && !self.see_through_hint && self.toast.is_none() {
            self.see_through_hint = true;
            self.show_toast(if margin_wanted { tr().s_opacity_restart } else { tr().see_through_restart });
        }
        let matte = opacity.filter(|_| can).map(|percent| {
            let [red, green, blue] = self.settings.background_rgb;
            let alpha = ((u16::from(percent.min(100)) * 255 + 50) / 100) as u8;
            Color32::from_rgba_unmultiplied(red, green, blue, alpha)
        });
        if image_clear {
            if let (Some(color), Some((_, bounds))) = (matte.filter(|color| color.a() > 0), image) {
                paint_margins(ui.painter(), rect, bounds, color);
            }
        } else {
            let fill = if outside_clear { rect } else { full };
            ui.painter().rect_filled(fill, 0.0, matte.unwrap_or_else(|| self.viewer_background(p.canvas)));
            if self.settings.background == Background::Checker {
                paint_checker(&ctx, ui.painter(), fill, p.checker);
            }
        }
        if let Some((s, img_rect)) = image {
            let painter = ui.painter_at(rect);
            if s.has_alpha && self.settings.background != Background::Checker && !image_clear {
                paint_checker(&ctx, &painter, img_rect, p.checker);
            }
            self.paint_image(&ctx, &painter, img_rect);
        }
        // 开着对话框：只压暗图片那块（egui 的对话框压暗整个窗口，变大着时那是一大块灰）
        if self.grown_box.is_some() && self.modal_open() {
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(100));
        }
        let resp = ui.interact(rect, ui.id().with("canvas"), Sense::click_and_drag());
        let handled = self.pointer(&ctx, &resp);
        self.menu_open = !handled && self.context_menu(&resp);
        match &self.cur {
            None => self.empty_state(ui, rect),
            Some(c) => match &c.loaded {
                None if self.shown.is_none() && c.since.elapsed().as_millis() > 300 => {
                    let name = crate::natsort::file_name(&c.path);
                    ui.put(Rect::from_center_size(rect.center(), Vec2::splat(28.0)), egui::Spinner::new().size(28.0));
                    ui.painter().text(rect.center() + vec2(0.0, 32.0), Align2::CENTER_TOP, name, FontId::proportional(13.0), p.text_weak);
                }
                None if self.shown.is_none() => ctx.request_repaint_after(std::time::Duration::from_millis(320)),
                Some(Err(e)) => {
                    let e = e.clone();
                    self.error_state(ui, rect, &e);
                }
                _ => {}
            },
        }
    }

    /// 画布变成 rect、图片（旋转后）尺寸 size：按需重新适应，推进缩放动画与惯性，限制平移；返回图片在屏幕上的矩形。
    /// fit_mode = 新图片时的显示方式（编辑时总是适应窗口）
    pub(crate) fn update_view(&mut self, ctx: &egui::Context, rect: Rect, size: Vec2, fit_mode: FitMode) -> Rect {
        let ppp = ctx.pixels_per_point();
        // 拖到缩放比例不同的显示器上：窗口按逻辑大小保持不变、物理像素变了，zoom（按物理像素算）也要重新适应
        let dpi_changed = self.canvas_ppp != ppp && self.canvas_ppp > 0.0;
        let resized = self.canvas.size() != rect.size() || self.canvas_ppp != ppp;
        let old_ppp = self.canvas_ppp;
        self.canvas = rect;
        self.canvas_ppp = ppp;
        // 无边框（窗口就是图片）换到缩放不同的屏：按逻辑大小不变换算缩放（最多 100%、不超过那块屏的九成），
        // 不按系统给的窗口重新适应。不然 1:1 的图到 150% 的屏上还是 100%、窗口变小，回到 125% 的屏时
        // 按变小的窗口适应成 83%，来回一次窗口小一圈
        #[cfg(windows)]
        if dpi_changed && !self.pending_reset && self.follows_image() {
            let logical = self.dpi_zoom.filter(|d| (d.1 - self.view.zoom).abs() < 1e-5).map_or(self.view.zoom / old_ppp, |d| d.0);
            self.view.zoom = self.dpi_zoom_for(logical * ppp, size, ppp);
            self.dpi_zoom = Some((logical, self.view.zoom));
            log::debug!("换屏：缩放 {old_ppp} → {ppp}，图片缩放 {:.4}（逻辑 {logical:.4}），画布 {:?}，fitted {}", self.view.zoom, rect.size(), self.view.fitted);
            return self.finish_view(ctx, rect, size);
        }
        let _ = (dpi_changed, old_ppp);
        if self.pending_reset || (resized && self.view.fitted) {
            let mode = if self.pending_reset { fit_mode } else { FitMode::Fit };
            // 无边框时新图按工作区的九成适应，窗口再跟着它变（只按现在的窗口适应的话，窗口会越换越小）
            let area = if self.pending_reset { self.fit_area() } else { rect.size() };
            self.view.reset(mode, area, ppp, size);
            self.pending_reset = false;
        }
        // 记下现在的缩放折成逻辑点是多少（换屏时按它算；用户改了缩放就跟着改）
        if self.dpi_zoom.is_none_or(|d| (d.1 - self.view.zoom).abs() >= 1e-5) {
            self.dpi_zoom = Some((self.view.zoom / ppp, self.view.zoom));
        }
        self.finish_view(ctx, rect, size)
    }

    /// 缩放动画、惯性、限制平移；返回图片在屏幕上的矩形
    fn finish_view(&mut self, ctx: &egui::Context, rect: Rect, size: Vec2) -> Rect {
        let ppp = ctx.pixels_per_point();
        if self.view.tick(rect) {
            ctx.request_repaint();
        }
        if self.fling.length() > 0.5 && !ctx.input(|i| i.pointer.any_down()) {
            self.view.offset += self.fling * ctx.input(|i| i.stable_dt).min(0.05);
            self.fling *= 0.88;
            ctx.request_repaint();
        }
        self.view.clamp(rect, ppp, size);
        self.view.image_rect(rect, ppp, size)
    }

    /// 正在看的是 SVG（原图或缩略图里记着格式）
    fn svg_format(&self) -> bool {
        let Some(c) = &self.cur else { return false };
        let format = match (&c.loaded, &c.preview) {
            (Some(Ok(d)), _) => d.info.format,
            (_, Some(p)) => p.info.format,
            _ => return false,
        };
        format == "SVG"
    }

    // 绘制背景之前决定这一帧，流式解码没跟上时仍用屏幕上的帧。
    fn advance_animation(&mut self, ctx: &egui::Context) {
        let Tex::Anim { decoded, frames, .. } = &mut self.tex else { return };
        let crate::decode::Content::Animation { delays, .. } = &decoded.content else { return };
        let result = (|| {
            if let Some(play) = &mut self.play {
                if frames.request(play.index, play.playing)?
                    && let Some(wait) = play.tick(Instant::now(), |i| delays[i])
                {
                    // egui 会从延时里减去预计的一帧时间（提前醒），醒来时离换帧还差一截，就要多画一次旧帧；
                    // 先加回去，到点才醒
                    let early = Duration::try_from_secs_f32(ctx.input(|i| i.predicted_dt)).unwrap_or_default();
                    ctx.request_repaint_after(wait + early);
                }
                if !frames.request(play.index, play.playing)? {
                    play.buffering();
                }
            }
            Ok::<_, crate::decode::Error>(())
        })();
        if let Err(e) = result {
            if let Some(play) = &mut self.play {
                play.playing = false;
            }
            log::warn!("动图解码失败：{e:?}");
            // 只提示一次；后续保留最后一张已解出的画面。
            self.show_toast(tr().err_corrupt);
        }
    }

    fn paint_image(&mut self, ctx: &egui::Context, painter: &egui::Painter, img_rect: Rect) {
        let (xf, zoom, settled) = (self.view.xf, self.view.zoom, !self.view.animating());
        let nearest = self.settings.nearest_above as f32 / 100.0;
        // 只有缩略图、这个比例下不够清楚：要原图（先拉伸缩略图，原图解完换上）
        if let Tex::Still(t) = &self.tex
            && t.wants_source(zoom)
        {
            self.want_full();
        }
        // 放大看 SVG：看得见的那块按屏幕重画后叠上去；盖住整块时底下发虚的栅格不画
        let svg = match (&self.tex, &self.cur, self.shown) {
            (Tex::Still(_), Some(c), Some(s)) if zoom > 1.0 && !c.clipboard && self.svg_format() => Some((c.path.clone(), (s.width, s.height))),
            _ => None,
        };
        let sharp = match &svg {
            Some((path, size)) => self.sharp_svg.overlay(ctx, painter.clip_rect(), path, img_rect, xf, *size, zoom, settled),
            None => {
                self.sharp_svg.drop_overlay();
                None
            }
        };
        let covered = sharp.as_ref().is_some_and(|s| s.1);
        match &mut self.tex {
            Tex::None => {}
            Tex::Still(_) if covered => {}
            Tex::Still(t) => t.paint(ctx, painter, img_rect, zoom, xf, nearest, settled),
            Tex::Anim { tex, frames, .. } => {
                let (index, image) = frames.displayed();
                tex.paint(painter, img_rect, xf, index, image, zoom >= nearest);
            }
        }
        if let Some((mesh, _)) = sharp {
            painter.add(mesh);
        }
        if !self.first_paint_logged {
            self.first_paint_logged = true;
            log::info!("启动 {:.0} ms：第一张图显示，内存 {:.0} MB", crate::platform::ms_since_process_start(), crate::platform::memory_mb());
        }
    }

    /// 返回本次点击是否已交给缩略图或自定义快捷键。
    fn pointer(&mut self, ctx: &egui::Context, resp: &egui::Response) -> bool {
        // 画布先于浮层处理输入；连缩略图条刚出现的一帧也不能透传滚轮、点击或拖动。
        if self.thumbnail_strip_blocks_pointer(ctx) {
            self.fling = Vec2::ZERO;
            return true;
        }
        // 这次按下已经交给系统移动 / 改大小窗口：松开之前不平移、不算点击
        if self.window_op {
            return false;
        }
        let moves = self.drag_moves_window(ctx, self.shown.map(|s| self.view.shown_size(s.width, s.height)));
        if resp.drag_started_by(egui::PointerButton::Primary) {
            log::debug!("开始拖：{}，缩放 {:.4}，画布 {:?}，fitted {}", if moves { "移动窗口" } else { "平移" }, self.view.zoom, self.canvas.size(), self.view.fitted);
            if moves {
                self.start_window_drag(ctx);
                return false;
            }
        }
        let ppp = ctx.pixels_per_point();
        let rect = self.canvas;
        let size = self.shown.map(|s| self.view.shown_size(s.width, s.height));
        if size.is_some() && resp.dragged_by(egui::PointerButton::Primary) {
            self.view.offset += resp.drag_delta();
            self.view.fitted = false;
            self.fling = if self.settings.drag_inertia { ctx.input(|i| i.pointer.velocity()) } else { Vec2::ZERO };
        }
        if resp.drag_stopped() && ctx.input(|i| i.pointer.velocity().length()) < 50.0 {
            self.fling = Vec2::ZERO;
        }
        let interactive = !self.modal_open() && !self.menu_open && !self.menu_pending && !super::popup_open(ctx);
        if interactive && !ctx.egui_wants_keyboard_input()
            && let Some(action) = self.settings.shortcuts.mouse_action(crate::shortcuts::Mode::View, resp)
        {
            self.view_actions(ctx, [action]);
            return true;
        }
        if interactive && resp.double_clicked() && let Some(size) = size {
            match self.settings.double_click {
                DoubleClick::Fullscreen => self.toggle_fullscreen(ctx),
                // 和 Esc、Ctrl+W 一样走关闭窗口（旋转了没保存时先问）
                DoubleClick::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                DoubleClick::ToggleFit => {
                    let fit = View::fit_zoom(FitMode::Fit, rect.size(), ppp, size);
                    if (self.view.zoom - 1.0).abs() < 1e-3 && fit < 1.0 {
                        self.view.reset(FitMode::Fit, rect.size(), ppp, size);
                    } else if let Some(pos) = resp.interact_pointer_pos() {
                        self.view.zoom_to(1.0, pos, self.settings.smooth_zoom, rect);
                    }
                    self.show_zoom();
                }
            }
        }
        if resp.hovered() && interactive {
            let (mut factor, mut nav) = (1.0f32, 0.0f32);
            let navigate = self.settings.wheel == WheelAction::Navigate;
            ctx.input(|i| {
                for e in &i.events {
                    match e {
                        egui::Event::MouseWheel { unit, delta, modifiers, .. } => {
                            if navigate && !modifiers.command {
                                nav += wheel_lines(*unit, delta.y, self.settings.reverse_navigation);
                            } else {
                                factor *= WHEEL_STEP.powf(wheel_lines(*unit, delta.y, self.settings.reverse_zoom));
                            }
                        }
                        egui::Event::Zoom(z) => factor *= z,
                        _ => {}
                    }
                }
            });
            if (factor - 1.0).abs() > 1e-4 && let Some(size) = size {
                let anchor = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
                let fit = View::fit_zoom(FitMode::Fit, self.fit_area(), ppp, size);
                let from = self.view.target_zoom();
                let to = snap(from, from * factor, &[1.0, fit]);
                self.view.zoom_to(to, anchor, self.settings.smooth_zoom, rect);
                self.show_zoom();
                ctx.request_repaint();
            }
            self.wheel_acc += nav;
            if self.wheel_acc.abs() >= 1.0 {
                let d = if self.wheel_acc < 0.0 { 1 } else { -1 };
                self.wheel_acc = 0.0;
                self.navigate(d);
            }
        }
        if resp.hovered() && interactive && let Some(size) = size {
            let s_pts = size * self.view.zoom / ppp;
            let can_drag = moves || s_pts.x > rect.width() + 0.5 || s_pts.y > rect.height() + 0.5;
            if resp.dragged() && can_drag {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            } else if self.settings.wheel == WheelAction::Zoom || ctx.input(|i| i.modifiers.command) {
                // winit 在 Windows 上将 ZoomIn 映射成默认箭头，改用系统手形。
                ctx.set_cursor_icon(if cfg!(windows) { CursorIcon::PointingHand } else { CursorIcon::ZoomIn });
            } else if can_drag {
                ctx.set_cursor_icon(CursorIcon::Grab);
            }
        }
        false
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let p = theme::palette(ui.ctx());
        let t = tr();
        let block = Rect::from_center_size(rect.center(), vec2(320.0, 170.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(block).layout(egui::Layout::top_down(egui::Align::Center)));
        let (icon_rect, _) = child.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        let tex = crate::ui::icons::texture(child.ctx(), icons::Icon::Image, 64.0);
        child.painter().image(tex.id(), icon_rect, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), p.text_weak.gamma_multiply(0.6));
        child.add_space(16.0);
        if widgets::accent_button(&mut child, t.open, false).clicked() {
            self.open_dialog(ui.ctx());
        }
        child.add_space(10.0);
        child.label(egui::RichText::new(crate::i18n::fill(t.empty_hint, &[&self.settings.shortcuts.view(Action::Paste)])).color(p.text_weak).size(13.0));
    }

    fn error_state(&mut self, ui: &mut egui::Ui, rect: Rect, e: &Error) {
        let p = theme::palette(ui.ctx());
        let t = tr();
        let reason = match e {
            Error::Unsupported => t.err_unsupported,
            Error::Corrupt(_) => t.err_corrupt,
            Error::MissingCodec(crate::decode::Kind::Heif) => t.err_codec_heic,
            Error::MissingCodec(crate::decode::Kind::Webm) => t.err_codec_vp9,
            Error::MissingCodec(_) => t.err_codec,
            Error::Denied => t.err_denied,
            Error::NotFound => t.err_not_found,
            Error::TooLarge { .. } => t.err_too_large,
        };
        let reduced = if let Error::TooLarge { width, height } = *e
            && let Some(cur) = &self.cur
            && self.loader.can_preview(&cur.path)
        {
            if self.reduced.paint(ui, rect, width, height) {
                return;
            }
            true
        } else {
            false
        };
        let compact = rect.height() < 260.0;
        let width = (rect.width() - 12.0).clamp(1.0, 520.0);
        let height = (rect.height() - 8.0).clamp(1.0, if compact { 180.0 } else { 240.0 });
        let block = Rect::from_center_size(rect.center(), vec2(width, height));
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(block).layout(egui::Layout::top_down(egui::Align::Center)));
        let path = self.cur.as_ref().map(|c| c.path.clone());
        egui::ScrollArea::vertical().id_salt(("image-error", &path)).max_height(height).auto_shrink([false, true]).show(&mut panel, |c| {
            if !compact {
                let (icon_rect, _) = c.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                icons::paint(c, icons::Icon::ImageOff, icon_rect, p.text_weak);
                c.add_space(12.0);
            }
            c.label(egui::RichText::new(t.cannot_open).size(16.0).color(p.text));
            c.add_space(4.0);
            c.label(egui::RichText::new(reason).color(p.text_weak));
            if let Error::TooLarge { width, height } = e
                && *width > 0
            {
                c.label(egui::RichText::new(format!("{width} × {height}")).color(p.text_weak).size(12.0));
            }
            c.add_space(if compact { 2.0 } else { 14.0 });
            if reduced && let Some(path) = &path {
                self.reduced.controls(c, path);
            }
            let store = match e {
                Error::MissingCodec(crate::decode::Kind::Heif) if cfg!(windows) => Some(STORE_HEIF),
                Error::MissingCodec(crate::decode::Kind::Avif) if cfg!(windows) => Some(STORE_AV1),
                Error::MissingCodec(crate::decode::Kind::Webm) if cfg!(windows) => Some(STORE_VP9),
                _ => None,
            };
            let labels = [store.map(|_| t.get_from_store), crate::platform::has_open_with().then_some(t.open_other), Some(folder_label())];
            let font = egui::TextStyle::Button.resolve(c.style());
            let mut min_width = 0.0;
            for label in labels.into_iter().flatten() {
                if min_width > 0.0 {
                    min_width += c.spacing().item_spacing.x;
                }
                let text = c.painter().layout_no_wrap(label.to_owned(), font.clone(), p.text);
                min_width += (text.size().x + c.spacing().button_padding.x * 2.0).max(88.0);
            }
            let actions = |ui: &mut egui::Ui| {
                if let Some(url) = store
                    && widgets::accent_button(ui, t.get_from_store, false).clicked()
                {
                    crate::platform::open_url(url);
                }
                if let Some(path) = &path {
                    if crate::platform::has_open_with() && widgets::plain_button(ui, t.open_other).clicked() {
                        crate::platform::open_with(path);
                    }
                    if widgets::plain_button(ui, folder_label()).clicked() {
                        crate::platform::show_in_folder(path);
                    }
                }
            };
            if c.available_width() < min_width {
                actions(c);
            } else {
                c.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - min_width) / 2.0).max(0.0));
                    actions(ui);
                });
            }
        });
    }
}

pub(crate) fn folder_label() -> &'static str {
    let t = tr();
    if cfg!(target_os = "macos") {
        t.show_in_folder_mac
    } else if cfg!(windows) {
        t.show_in_folder
    } else {
        t.show_in_folder_linux
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::viewer::loader::Loader;

    /// 在缩放比例为 ppp 的显示器上画一帧（窗口逻辑大小不变），返回此时的 zoom
    fn frame(app: &mut App, ctx: &egui::Context, ppp: f32, zoom: Option<f32>) -> f32 {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
        crate::ui::test_frame(ctx, input, |ui| {
            let rect = ui.max_rect();
            if let Some(z) = zoom {
                app.view.zoom_to(z, rect.center(), false, rect);
            }
            app.update_view(ui.ctx(), rect, vec2(4000.0, 3000.0), FitMode::Fit);
        });
        app.view.zoom
    }

    #[test]
    fn custom_background_paints_the_margin_but_not_the_transparency_checker_or_desktop() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, background: Background::Custom, background_rgb: [46, 83, 112], ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        app.shown = Some(crate::app::Shown { width: 60, height: 40, has_alpha: true, translucent: true });
        let color = Color32::from_rgb(46, 83, 112);
        let paint = |app: &mut App| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(480.0, 360.0))), ..Default::default() };
            let out = crate::ui::test_frame(&ctx, raw, |ui| app.canvas_ui(ui));
            let colors = theme::palette(&ctx).checker;
            let checker_id = egui::Id::new(("checker", colors[0].to_array(), colors[1].to_array()));
            let checker = ctx.data(|data| data.get_temp::<egui::TextureHandle>(checker_id)).map(|texture| texture.id());
            let margin = out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == app.canvas && rect.fill == color));
            let checkered = out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if Some(mesh.texture_id) == checker));
            (margin, checkered)
        };
        assert_eq!(app.background(), color.to_normalized_gamma_f32());
        assert_eq!(paint(&mut app), (true, true));
        #[cfg(windows)]
        {
            app.settings.window.borderless = true;
            app.see_through_avail = SeeThrough::Yes;
            assert_eq!(paint(&mut app), (false, false));
            assert!(app.see_through);
        }
    }

    #[test]
    fn fixed_borderless_refits_to_the_canvas_but_preserves_manual_zoom_across_dpi_changes() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        app.settings.window.borderless = true;
        app.settings.window.borderless_keep_size = true;
        app.hug_area = Some(vec2(2000.0, 1600.0));
        app.pending_reset = true;
        assert_eq!(frame(&mut app, &ctx, 1.0, None), 700.0 / 3000.0);
        assert_eq!(frame(&mut app, &ctx, 1.0, Some(2.0)), 2.0);
        assert_eq!(frame(&mut app, &ctx, 1.5, None), 2.0);
    }

    #[test]
    fn moving_to_a_screen_with_another_scale_refits_a_fitted_image() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        app.pending_reset = true;
        // 1000×700 点：150% 时 1500×1050 物理像素，100% 时 1000×700
        assert_eq!(frame(&mut app, &ctx, 1.5, None), View::fit_zoom(FitMode::Fit, vec2(1000.0, 700.0), 1.5, vec2(4000.0, 3000.0)));
        assert_eq!(frame(&mut app, &ctx, 1.0, None), View::fit_zoom(FitMode::Fit, vec2(1000.0, 700.0), 1.0, vec2(4000.0, 3000.0)));
        assert_eq!(frame(&mut app, &ctx, 1.5, None), View::fit_zoom(FitMode::Fit, vec2(1000.0, 700.0), 1.5, vec2(4000.0, 3000.0)));
        // 手动缩放过的（例如 100%）：zoom 按物理像素算，换显示器后照旧
        assert_eq!(frame(&mut app, &ctx, 1.5, Some(1.0)), 1.0);
        assert_eq!(frame(&mut app, &ctx, 1.0, None), 1.0);
    }
}

#[cfg(all(test, windows))]
mod drag_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, ViewportCommand, ViewportId, pos2};
    use crate::settings::Settings;
    use crate::viewer::loader::Loader;

    /// 用真实 egui 按下、移动事件驱动画布入口，检查发出的窗口命令及图片偏移。
    struct Canvas {
        app: App,
        ctx: egui::Context,
        input: RawInput,
        modifiers: Modifiers,
        cursor: CursorIcon,
    }

    impl Canvas {
        fn new(width: u32, height: u32, zoom: f32) -> Self {
            let ctx = egui::Context::default();
            let settings = Settings { ask_default_app: false, drag_inertia: false, ..Default::default() };
            let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
            app.shown = Some(crate::app::Shown { width, height, has_alpha: false, translucent: false });
            app.view.zoom = zoom;
            let mut input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 800.0))), time: Some(0.0), ..Default::default() };
            input.viewports.entry(ViewportId::ROOT).or_default().outer_rect = Some(Rect::from_min_size(pos2(100.0, 100.0), vec2(1220.0, 840.0)));
            Self { app, ctx, input, modifiers: Modifiers::NONE, cursor: CursorIcon::Default }
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<ViewportCommand> {
            *self.input.time.as_mut().unwrap() += 0.02;
            let mut input = self.input.clone();
            input.events = vec![Event::ModifiersChanged(self.modifiers)];
            input.events.extend(events);
            let mut out = crate::ui::test_frame(&self.ctx, input, |ui| {
                self.app.canvas = ui.max_rect();
                let resp = ui.interact(ui.max_rect(), ui.id().with("canvas"), Sense::click_and_drag());
                self.app.pointer(ui.ctx(), &resp);
            });
            self.cursor = out.platform_output.cursor_icon;
            out.viewport_output.remove(&ViewportId::ROOT).unwrap().commands
        }

        fn button(&mut self, pressed: bool) -> Vec<ViewportCommand> {
            self.frame(vec![Event::PointerButton { pos: pos2(300.0, 300.0), button: PointerButton::Primary, pressed, modifiers: self.modifiers }])
        }

        fn drag(&mut self) -> Vec<ViewportCommand> {
            assert!(!self.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]).contains(&ViewportCommand::StartDrag));
            assert!(!self.button(true).contains(&ViewportCommand::StartDrag));
            self.frame(vec![Event::PointerMoved(pos2(380.0, 360.0))])
        }
    }

    #[test]
    fn zoom_cursor_tracks_mode_ctrl_and_dragging() {
        let mut c = Canvas::new(6000, 4000, 1.0);
        c.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
        c.frame(vec![]);
        assert_eq!(c.cursor, CursorIcon::PointingHand);
        c.app.settings.wheel = WheelAction::Navigate;
        c.frame(vec![]);
        assert_eq!(c.cursor, CursorIcon::Grab);
        c.modifiers = Modifiers::COMMAND;
        c.frame(vec![]);
        assert_eq!(c.cursor, CursorIcon::PointingHand);
        c.modifiers = Modifiers::NONE;
        c.app.settings.wheel = WheelAction::Zoom;
        c.drag();
        assert_eq!(c.cursor, CursorIcon::Grabbing);
    }

    #[test]
    fn middle_click_switches_wheel_mode_and_ctrl_wheel_still_zooms() {
        let mut c = Canvas::new(6000, 4000, 1.0);
        c.app.settings.smooth_zoom = false;
        let at = pos2(300.0, 300.0);
        let click = |c: &mut Canvas| {
            c.frame(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                c.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE }]);
            }
        };
        let wheel = |modifiers| Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 0.4), phase: egui::TouchPhase::Move, modifiers };
        c.app.wheel_acc = -0.8;
        click(&mut c);
        assert_eq!(c.app.settings.wheel, WheelAction::Navigate);
        assert_eq!(c.app.wheel_acc, 0.0);
        assert_eq!(c.app.toast.as_ref().map(|t| t.0.as_str()), Some(tr().wheel_nav));
        c.frame(vec![wheel(Modifiers::NONE)]);
        assert_eq!(c.app.view.zoom, 1.0);
        assert_eq!(c.app.wheel_acc, 0.4);
        c.modifiers = Modifiers::COMMAND;
        c.frame(vec![wheel(Modifiers::COMMAND)]);
        assert!(c.app.view.zoom > 1.0, "Ctrl+wheel zooms even in navigation mode");
        c.modifiers = Modifiers::NONE;
        click(&mut c);
        assert_eq!(c.app.settings.wheel, WheelAction::Zoom);
        assert_eq!(c.app.wheel_acc, 0.0);
        let before = c.app.view.zoom;
        c.frame(vec![wheel(Modifiers::NONE)]);
        assert!(c.app.view.zoom > before);
    }

    #[test]
    fn mouse_shortcuts_replace_side_navigation_and_right_click_without_double_firing() {
        use crate::shortcuts::{Chord, Mode};
        let mut c = Canvas::new(400, 300, 1.0);
        let pos = pos2(300.0, 300.0);
        let click = |c: &mut Canvas, button| {
            c.frame(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                c.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: c.modifiers }]);
            }
        };
        for (button, dir) in [(PointerButton::Extra1, -1), (PointerButton::Extra2, 1)] {
            click(&mut c, button);
            assert_eq!(c.app.flip.pressed.take(), Some(dir));
        }
        c.app.settings.shortcuts.assign(Mode::View, Action::ToggleWheel, Some(Chord::plain(egui::Key::J))).unwrap();
        click(&mut c, PointerButton::Middle);
        assert_eq!(c.app.settings.wheel, WheelAction::Zoom);
        for button in [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle, PointerButton::Extra1, PointerButton::Extra2] {
            c.app.settings.shortcuts.assign(Mode::View, Action::Info, Some(Chord::mouse(button))).unwrap();
            c.app.info_open = false;
            click(&mut c, button);
            assert!(c.app.info_open, "{button:?}");
            assert!(c.app.flip.pressed.is_none());
            assert_eq!(c.app.settings.wheel, WheelAction::Zoom);
        }
        c.app.settings.shortcuts.assign(Mode::View, Action::ToggleWheel, Some(Chord::pointer(PointerButton::Secondary, Modifiers::SHIFT))).unwrap();
        let mut frame = |events| {
            let mut input = c.input.clone();
            input.events = events;
            crate::ui::test_frame(&c.ctx, input, |ui| {
                c.app.canvas_ui(ui);
                c.app.keyboard(ui.ctx());
            });
        };
        frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let modifiers = if pressed { Modifiers::SHIFT } else { Modifiers::NONE };
            frame(vec![Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers }]);
        }
        assert_eq!(c.app.settings.wheel, WheelAction::Navigate);
        assert!(!c.app.menu_open && !c.ctx.any_popup_open());
    }

    #[test]
    fn navigation_mouse_inputs_can_leave_an_error_page() {
        let mut c = Canvas::new(400, 300, 1.0);
        c.app.shown = None;
        c.app.folder.files = vec!["broken.png".into(), "next.png".into()];
        c.app.show_current();
        c.app.cur.as_mut().unwrap().loaded = Some(Err(Error::Unsupported));
        c.app.settings.wheel = WheelAction::Navigate;
        let pos = pos2(300.0, 300.0);
        c.frame(vec![Event::PointerMoved(pos)]);
        c.frame(vec![Event::PointerButton { pos, button: PointerButton::Extra2, pressed: true, modifiers: Modifiers::NONE }]);
        assert_eq!(c.app.flip.pressed.take(), Some(1));
        c.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -1.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE }]);
        assert_eq!(c.app.folder.index, 1);
    }

    #[test]
    fn reversed_wheel_actions_are_independent_and_pinch_keeps_its_direction() {
        for reverse_zoom in [true, false] {
            for reverse_navigation in [true, false] {
                let mut c = Canvas::new(6000, 4000, 1.0);
                c.app.settings.smooth_zoom = false;
                c.app.settings.wheel = WheelAction::Navigate;
                c.app.settings.reverse_zoom = reverse_zoom;
                c.app.settings.reverse_navigation = reverse_navigation;
                let wheel = |modifiers| Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 0.4), phase: egui::TouchPhase::Move, modifiers };
                c.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
                c.frame(vec![wheel(Modifiers::NONE)]);
                assert_eq!(c.app.wheel_acc, if reverse_navigation { -0.4 } else { 0.4 });
                c.frame(vec![wheel(Modifiers::COMMAND)]);
                assert_eq!(c.app.view.zoom < 1.0, reverse_zoom);
                let before = c.app.view.zoom;
                c.frame(vec![Event::Zoom(1.5)]);
                assert!(c.app.view.zoom > before);
            }
        }
    }

    #[test]
    fn middle_drag_and_middle_click_behind_a_menu_or_dialog_do_not_switch_modes() {
        let at = pos2(300.0, 300.0);
        for blocked in 0..4 {
            let mut c = Canvas::new(6000, 4000, 1.0);
            match blocked {
                1 => c.app.menu_open = true,
                2 => c.app.menu_pending = true,
                3 => {
                    c.app.settings_page = Some(crate::app::settings_ui::Page::General);
                    c.app.settings_window_failed = true;
                }
                _ => {}
            }
            c.frame(vec![Event::PointerMoved(at)]);
            c.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Middle, pressed: true, modifiers: Modifiers::NONE }]);
            let end = if blocked == 0 { pos2(380.0, 360.0) } else { at };
            c.frame(vec![Event::PointerMoved(end)]);
            c.frame(vec![Event::PointerButton { pos: end, button: PointerButton::Middle, pressed: false, modifiers: Modifiers::NONE }]);
            assert_eq!(c.app.settings.wheel, WheelAction::Zoom, "blocked case {blocked}");
        }
    }

    #[test]
    fn dragging_uses_visible_size_including_dpi_and_rotation_not_zoom_percentage() {
        for (w, h, zoom, ppp, rotation, moves) in [
            (6000, 4000, 0.5, 1.0, 0, false), // 不到 100% 仍要平移
            (300, 200, 2.0, 1.0, 0, true),   // 超过 100% 仍完整可见
            (1200, 800, 1.0, 1.0, 0, true), // 刚好放下
            (1201, 800, 1.0, 1.0, 0, false),
            (1800, 1200, 1.0, 1.5, 0, true), // 150% DPI 下刚好放下
            (1800, 1200, 1.0, 1.0, 0, false),
            (600, 1100, 1.0, 1.0, 0, false), // 长图只有竖向超出也须平移
            (600, 1100, 1.0, 1.0, 1, true),  // 旋转后完整可见
        ] {
            let mut c = Canvas::new(w, h, zoom);
            c.input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(ppp);
            c.app.view.xf.rotation = rotation;
            let cmds = c.drag();
            assert_eq!(cmds.contains(&ViewportCommand::StartDrag), moves, "{w}×{h}, zoom {zoom}, DPI {ppp}, rotation {rotation}");
            assert_eq!(c.app.window_op, moves);
            assert_eq!(c.app.view.offset, if moves { Vec2::ZERO } else { vec2(80.0, 60.0) });
        }
    }

    #[test]
    fn shift_drag_moves_the_window_once_without_panning_or_inertia() {
        let mut c = Canvas::new(6000, 4000, 1.0);
        c.modifiers = Modifiers::SHIFT;
        c.app.fling = vec2(200.0, 100.0);
        let cmds = c.drag();
        assert!(cmds.contains(&ViewportCommand::StartDrag));
        assert!(cmds.contains(&ViewportCommand::OuterPosition(pos2(180.0, 160.0))));
        assert_eq!(c.app.view.offset, Vec2::ZERO);
        assert_eq!(c.app.fling, Vec2::ZERO);
        // 松开 Shift 继续拖也不会重新启动系统拖窗或改成平移。
        c.modifiers = Modifiers::NONE;
        assert!(!c.frame(vec![Event::PointerMoved(pos2(450.0, 400.0))]).contains(&ViewportCommand::StartDrag));
        assert_eq!(c.app.view.offset, Vec2::ZERO);
    }

    #[test]
    fn starting_a_pan_then_pressing_shift_does_not_switch_to_window_drag() {
        let mut c = Canvas::new(6000, 4000, 0.5);
        assert!(!c.drag().contains(&ViewportCommand::StartDrag));
        c.modifiers = Modifiers::SHIFT;
        assert!(!c.frame(vec![Event::PointerMoved(pos2(450.0, 400.0))]).contains(&ViewportCommand::StartDrag));
        assert_eq!(c.app.view.offset, vec2(150.0, 100.0));
    }

    #[test]
    fn maximized_normal_windows_fullscreen_and_dialogs_do_not_start_window_drag() {
        for borderless in [false, true] {
            let mut c = Canvas::new(300, 200, 1.0);
            c.app.settings.window.borderless = borderless;
            c.modifiers = Modifiers::SHIFT;
            c.input.viewports.get_mut(&ViewportId::ROOT).unwrap().maximized = Some(true);
            let cmds = c.drag();
            assert_eq!(cmds.contains(&ViewportCommand::StartDrag), borderless);
            assert!(!cmds.iter().any(|c| matches!(c, ViewportCommand::OuterPosition(_))));

            let mut c = Canvas::new(300, 200, 1.0);
            c.app.settings.window.borderless = borderless;
            c.app.fullscreen = true;
            c.modifiers = Modifiers::SHIFT;
            assert!(!c.drag().contains(&ViewportCommand::StartDrag));
        }
        // 设置画在图片窗口里时（其它系统；Windows 上单独的设置窗口建不起来时）
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.settings_page = Some(crate::app::settings_ui::Page::General);
        c.app.settings_window_failed = true;
        assert!(!c.drag().contains(&ViewportCommand::StartDrag));
        // Windows：设置在单独的窗口里，图片窗口照常能拖
        #[cfg(windows)]
        {
            let mut c = Canvas::new(300, 200, 1.0);
            c.app.settings_page = Some(crate::app::settings_ui::Page::General);
            assert!(c.drag().contains(&ViewportCommand::StartDrag));
        }
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.menu_open = true;
        assert!(!c.drag().contains(&ViewportCommand::StartDrag));
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.shown = None;
        assert!(!c.drag().contains(&ViewportCommand::StartDrag));
    }

    #[test]
    fn right_click_opens_the_menu_where_it_was_clicked() {
        let mut c = Canvas::new(300, 200, 1.0);
        let at = pos2(260.0, 180.0);
        let frame = |c: &mut Canvas, events: Vec<Event>| {
            *c.input.time.as_mut().unwrap() += 0.02;
            let mut input = c.input.clone();
            input.events = events;
            crate::ui::test_frame(&c.ctx, input, |ui| c.app.canvas_ui(ui));
        };
        frame(&mut c, vec![Event::PointerMoved(at)]);
        frame(&mut c, vec![Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE }]);
        frame(&mut c, vec![Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE }]);
        frame(&mut c, vec![]);
        assert!(c.app.menu_open, "menu open");
        assert!(!c.app.menu_pending);
        assert!(c.ctx.any_popup_open());
        // 左键点一下关掉
        frame(&mut c, vec![Event::PointerButton { pos: pos2(40.0, 40.0), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
        frame(&mut c, vec![Event::PointerButton { pos: pos2(40.0, 40.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        frame(&mut c, vec![]);
        assert!(!c.app.menu_open);
    }

    #[test]
    fn double_click_still_changes_zoom_without_dragging_the_window() {
        let mut c = Canvas::new(300, 200, 2.0);
        c.app.settings.double_click = DoubleClick::ToggleFit;
        c.app.settings.smooth_zoom = false;
        c.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
        for _ in 0..2 {
            assert!(!c.button(true).contains(&ViewportCommand::StartDrag));
            assert!(!c.button(false).contains(&ViewportCommand::StartDrag));
        }
        assert_eq!(c.app.view.zoom, 1.0);
        assert!(!c.app.window_op);
    }

    /// 画布那一帧：透出桌面了没有、有没有提示「重新打开」
    fn see_through_after_frame(c: &mut Canvas) -> bool {
        let input = c.input.clone();
        crate::ui::test_frame(&c.ctx, input, |ui| c.app.canvas_ui(ui));
        c.app.see_through
    }

    fn painted_outline(canvas: &mut Canvas) -> Option<egui::Stroke> {
        let out = crate::ui::test_frame(&canvas.ctx, canvas.input.clone(), |ui| {
            canvas.app.canvas_ui(ui);
            canvas.app.window_outline(ui);
        });
        out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect == canvas.app.canvas && rect.stroke.width > 0.0 && rect.stroke_kind == egui::StrokeKind::Inside => Some(rect.stroke),
            _ => None,
        })
    }

    #[test]
    fn custom_margin_opacity_uses_composition_only_in_a_floating_viewer_and_excludes_transparent_image_pixels() {
        let mut canvas = Canvas::new(300, 200, 1.0);
        canvas.app.settings.window.borderless = true;
        canvas.app.settings.background = Background::Custom;
        canvas.app.settings.background_rgb = [46, 83, 112];
        canvas.app.see_through_avail = SeeThrough::Yes;
        let paint = |canvas: &mut Canvas| crate::ui::test_frame(&canvas.ctx, canvas.input.clone(), |ui| canvas.app.canvas_ui(ui));
        for (percent, alpha) in [(0, 0), (50, 128), (100, 255)] {
            canvas.app.settings.background_opacity = Some(percent);
            let out = paint(&mut canvas);
            assert_eq!(canvas.app.see_through, percent < 100);
            if alpha > 0 {
                let color = Color32::from_rgba_unmultiplied(46, 83, 112, alpha);
                assert!(out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == canvas.app.canvas && rect.fill == color)));
            }
        }
        canvas.app.settings.background_opacity = Some(50);
        canvas.app.shown.as_mut().unwrap().translucent = true;
        let out = paint(&mut canvas);
        let area = canvas.app.canvas;
        let image = canvas.app.view.image_rect(area, canvas.app.canvas_ppp, vec2(300.0, 200.0));
        let matte = Color32::from_rgba_unmultiplied(46, 83, 112, 128);
        let clips: Vec<_> = out.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.fill == matte => Some(shape.clip_rect.intersect(area)),
            _ => None,
        }).collect();
        assert!(canvas.app.see_through && clips.len() == 4);
        assert!(clips.iter().all(|clip| !clip.intersect(image).is_positive()));
        assert!((clips.iter().map(Rect::area).sum::<f32>() + image.area() - area.area()).abs() < 1.0);
        canvas.app.fullscreen = true;
        assert!(!see_through_after_frame(&mut canvas));
        canvas.app.fullscreen = false;
        canvas.app.see_through_avail = SeeThrough::No;
        assert!(!see_through_after_frame(&mut canvas));
    }

    #[test]
    fn outline_is_one_physical_pixel_inside_the_visible_borderless_canvas() {
        let mut canvas = Canvas::new(300, 200, 1.0);
        canvas.input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(2.0);
        let divider = egui::Stroke::new(0.5, theme::palette(&canvas.ctx).divider);
        canvas.app.settings.window.borderless = true;
        assert_eq!(painted_outline(&mut canvas), None);
        canvas.app.settings.window.borderless_outline = true;
        assert_eq!(painted_outline(&mut canvas), Some(divider));
        canvas.app.settings.window.borderless_keep_size = true;
        canvas.app.grown_box = Some(Rect::from_min_size(pos2(40.0, 60.0), vec2(300.0, 200.0)));
        assert_eq!(painted_outline(&mut canvas), Some(divider));
        canvas.app.grown_box = None;
        canvas.app.fullscreen = true;
        assert_eq!(painted_outline(&mut canvas), None);
        canvas.app.fullscreen = false;
        canvas.input.viewports.get_mut(&ViewportId::ROOT).unwrap().maximized = Some(true);
        assert_eq!(painted_outline(&mut canvas), None);
        canvas.input.viewports.get_mut(&ViewportId::ROOT).unwrap().maximized = Some(false);
        canvas.app.settings.window.borderless = false;
        assert_eq!(painted_outline(&mut canvas), None);
    }

    #[test]
    fn the_canvas_never_adds_an_outline_on_top_of_the_native_one() {
        use crate::platform::windows::WindowFrame;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW};
        use windows::core::{PCWSTR, w};
        let mut canvas = Canvas::new(300, 200, 1.0);
        let window = unsafe { CreateWindowExW(Default::default(), w!("STATIC"), PCWSTR::null(), WS_OVERLAPPEDWINDOW, 10, 10, 400, 300, None, None, None, None) }.unwrap();
        canvas.app.hwnd = Some(window.0 as isize);
        canvas.app.settings.window.borderless = true;
        canvas.app.settings.window.borderless_outline = true;
        let color = theme::palette(&canvas.ctx).divider;
        let divider = egui::Stroke::new(1.0, color);
        let painted = painted_outline(&mut canvas);
        let (frame, applied) = canvas.app.native_frame.unwrap();
        assert_eq!(frame, WindowFrame::Borderless(Some([color.r(), color.g(), color.b()])));
        assert_eq!(painted, (!applied).then_some(divider));
        canvas.app.see_through_avail = SeeThrough::Yes;
        canvas.app.shown.as_mut().unwrap().translucent = true;
        assert_eq!(painted_outline(&mut canvas), Some(divider));
        assert_eq!(canvas.app.native_frame.unwrap().0, WindowFrame::Transparent);
        canvas.app.shown.as_mut().unwrap().translucent = false;
        canvas.app.settings.window.borderless_outline = false;
        assert_eq!(painted_outline(&mut canvas), None);
        assert_eq!(canvas.app.native_frame.unwrap().0, WindowFrame::Borderless(None));
        canvas.app.settings.window.borderless = false;
        assert_eq!(painted_outline(&mut canvas), None);
        assert_eq!(canvas.app.native_frame.unwrap().0, WindowFrame::System);
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn borderless_animation_tracks_the_displayed_frame_in_both_directions() {
        use crate::decode::{Content, Frame};
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.settings.window.borderless = true;
        c.app.settings.anim_autoplay = false;
        c.app.see_through_avail = SeeThrough::Yes;
        let opaque = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]));
        let mut decoded = crate::decode::from_rgba(opaque.clone(), "GIF");
        decoded.info.has_alpha = true;
        let delay = Duration::from_millis(100);
        let frames = [opaque, image::RgbaImage::new(2, 2)].into_iter().map(|image| Frame { image: image.into(), delay }).collect();
        decoded.content = Content::Animation { frames, delays: vec![delay; 2], plays: None, source: None };
        c.app.show_pasted(decoded);
        for index in [0, 1, 0, 1] {
            c.app.play.as_mut().unwrap().seek(index);
            assert_eq!(see_through_after_frame(&mut c), index == 1);
        }
    }

    #[test]
    fn borderless_shows_the_desktop_only_for_images_with_transparent_pixels() {
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.settings.window.borderless = true;
        c.app.see_through_avail = SeeThrough::Yes;
        c.app.shown = Some(crate::app::Shown { width: 300, height: 200, has_alpha: true, translucent: true });
        assert!(see_through_after_frame(&mut c));
        // 有透明通道、没有透明像素；普通窗口；最大化；开着设置
        c.app.shown = Some(crate::app::Shown { width: 300, height: 200, has_alpha: true, translucent: false });
        assert!(!see_through_after_frame(&mut c));
        c.app.shown = Some(crate::app::Shown { width: 300, height: 200, has_alpha: true, translucent: true });
        c.app.settings.window.borderless = false;
        assert!(!see_through_after_frame(&mut c));
        c.app.settings.window.borderless = true;
        c.input.viewports.get_mut(&ViewportId::ROOT).unwrap().maximized = Some(true);
        assert!(!see_through_after_frame(&mut c));
        c.input.viewports.get_mut(&ViewportId::ROOT).unwrap().maximized = Some(false);
        c.app.settings_page = Some(crate::app::settings_ui::Page::General);
        c.app.settings_window_failed = true;
        assert!(!see_through_after_frame(&mut c));
        c.app.settings_page = None;
        c.app.settings_window_failed = false;
        assert!(see_through_after_frame(&mut c));
        // 启动时不是无边框：不透，提示一次重新打开
        c.app.see_through_avail = SeeThrough::Restart;
        assert!(!see_through_after_frame(&mut c));
        assert!(c.app.toast.take().is_some_and(|t| t.0 == crate::i18n::tr().see_through_restart));
        assert!(!see_through_after_frame(&mut c));
        assert!(c.app.toast.is_none());
        // 系统合成用不了：不透，也不提示
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.settings.window.borderless = true;
        c.app.shown = Some(crate::app::Shown { width: 300, height: 200, has_alpha: true, translucent: true });
        assert!(!see_through_after_frame(&mut c));
        assert!(c.app.toast.is_none());
    }

    #[test]
    fn a_double_click_behind_a_menu_cannot_close_the_window() {
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.settings.double_click = DoubleClick::Close;
        c.app.menu_open = true;
        c.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
        for _ in 0..2 {
            c.button(true);
            assert!(!c.button(false).contains(&ViewportCommand::Close));
        }
    }

    #[test]
    fn double_click_can_close_the_window() {
        for (setting, closes) in [(DoubleClick::Close, true), (DoubleClick::ToggleFit, false), (DoubleClick::Fullscreen, false)] {
            let mut c = Canvas::new(300, 200, 1.0);
            c.app.settings.double_click = setting;
            c.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
            let mut cmds = Vec::new();
            for _ in 0..2 {
                cmds.extend(c.button(true));
                cmds.extend(c.button(false));
            }
            assert_eq!(cmds.contains(&ViewportCommand::Close), closes, "{setting:?}");
            assert!(!cmds.contains(&ViewportCommand::StartDrag), "{setting:?}");
        }
        // 单击不关
        let mut c = Canvas::new(300, 200, 1.0);
        c.app.settings.double_click = DoubleClick::Close;
        c.frame(vec![Event::PointerMoved(pos2(300.0, 300.0))]);
        let mut cmds = c.button(true);
        cmds.extend(c.button(false));
        assert!(!cmds.contains(&ViewportCommand::Close));
    }
}
