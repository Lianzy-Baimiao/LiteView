//! 浮动工具栏（鼠标移到窗口底部时淡入，移开后淡出）、动图播放条、左右切换按钮、轻提示。

use crate::shortcuts::Action;
use std::time::Duration;

use egui::containers::menu::MenuButton;
use egui::{Align2, Area, CornerRadius, Id, Order, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::App;
use crate::i18n::tr;
use crate::ui::icons::{self, Icon};
use crate::ui::{theme, widgets};
use crate::viewer::playback::SPEEDS;

pub(super) const BAR_H: f32 = 44.0;
/// 工具栏距窗口底边
pub(super) const BAR_GAP: f32 = 16.0;
/// 底部感应区比工具栏（动图时连同播放条）再高出这么多
const ZONE_MARGIN: f32 = 32.0;
/// 鼠标离开浮动工具栏的小窗口后过这么久才收起（从图片移过去要经过中间的缝）
const DOCK_GRACE: std::time::Duration = std::time::Duration::from_millis(500);
/// 工具栏两边至少留这么多（点），窗口再窄就放到下面的小窗口里
pub(super) const DOCK_ROOM: f32 = 16.0;

impl App {
    pub(crate) fn chrome(&mut self, ctx: &egui::Context) {
        // 开着对话框、右键菜单时都不出来：重新出现的浮层会排到它们上面，盖住按钮、抢走点击。
        let blocked = self.modal_open() || self.menu_open || self.menu_pending;
        let inside = !blocked && ctx.input(|i| i.pointer.has_pointer());
        // 无边框、窗口比工具栏还窄时，工具栏和播放条放到图片下面的小窗口里（`dock_ui`，窗口循环去画），不在窗口里截断
        // 按这个窗口宽度下会画的那种工具栏（窄时没有「适应窗口」「原始大小」，动图另有播放条）比，放得下就留在窗口里
        // 右键菜单「窗口 → 工具栏放不下时放到图片下面」开着才这样（默认开）
        self.docked = self.frameless() && self.settings.window.toolbar_outside && self.canvas.width() < self.toolbar_w[self.bar_kind()] + DOCK_ROOM;
        if !self.docked && !ctx.input(|i| i.pointer.primary_down()) {
            self.flip.button = None;
        }
        // 按原画布定位和感应：信息面板开关不推走按钮；无边框临时扩窗时仍贴着原来的图片。
        let canvas = self.canvas;
        let bars = if self.is_animated() { 2.0 } else { 1.0 };
        let zone = BAR_GAP + bars * (BAR_H + 8.0) + ZONE_MARGIN;
        let near = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|q| canvas.contains(q) && q.y >= canvas.bottom() - zone) || self.thumbnail_strip_hovered(ctx);
        // 小窗口：鼠标在它上面、它的弹出菜单开着、刚离开图片底部或小窗口不到半秒（中间隔着一条缝）时都不收起
        if self.docked && (near || self.dock_hover) {
            self.dock_seen = Some(std::time::Instant::now());
        }
        let on_dock = self.docked && (self.dock_hover || self.dock_popup || self.dock_seen.is_some_and(|t| t.elapsed() < DOCK_GRACE));
        // 菜单这时还没画：`ctx.any_popup_open()` 算不上它（见 `popup_open`）
        let pinned = self.settings.toolbar_pinned && !(self.fullscreen && self.settings.hide_toolbar_fullscreen);
        // 矮窗口里的错误页需要滚动。避免浮层盖住预览、安装解码器等操作，外置栏仍可用。
        let covers_error = !self.docked && canvas.height() < 380.0 && self.cur.as_ref().is_some_and(|c| matches!(c.loaded, Some(Err(_))));
        let show = self.cur.is_some() && !blocked && !covers_error && (pinned || near || on_dock || (self.bar_shown && super::popup_open(ctx)));
        self.bar_shown = show;
        self.thumbnail_strip_ui(ctx, show);
        if self.docked {
            if show && !pinned {
                // 鼠标在小窗口上时这个窗口收不到移动，过一会儿再看一次
                ctx.request_repaint_after(DOCK_GRACE / 4);
            }
            return;
        }
        let o = ctx.animate_bool_with_time(Id::new("toolbar-shown"), show, 0.15);
        let p = theme::palette(ctx);
        if o > 0.0 {
            let bar = Area::new(Id::new("toolbar")).order(Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(canvas.center_bottom() - vec2(0.0, BAR_GAP)).interactable(o > 0.5).show(ctx, |ui| {
                ui.set_opacity(o);
                widgets::floating_frame(p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.toolbar_contents(ui);
                    });
                });
            });
            self.toolbar_w[self.bar_kind()] = bar.response.rect.width();
        }
        let paused = self.play.as_ref().is_some_and(|pl| !pl.playing);
        let oa = ctx.animate_bool_with_time(Id::new("animbar-shown"), self.is_animated() && (show || paused && inside), 0.15);
        if oa > 0.0 {
            let anim = Area::new(Id::new("animbar")).order(Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(canvas.center_bottom() - vec2(0.0, BAR_GAP + BAR_H + 8.0)).interactable(oa > 0.5).show(
                ctx,
                |ui| {
                    ui.set_opacity(oa);
                    widgets::floating_frame(p).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            self.anim_contents(ui);
                        });
                    });
                },
            );
            // 动图：播放条和工具栏取宽的那个
            let k = self.bar_kind();
            self.toolbar_w[k] = self.toolbar_w[k].max(anim.response.rect.width());
        }
        self.edge_arrows(ctx);
    }

    /// 浮动工具栏的小窗口里画什么（窗口循环在它自己的 egui 里调）：动图的播放条和工具栏。返回工具栏占的地方
    /// （提示、弹出菜单另外占的不算：小窗口按工具栏放，工具栏不跟着它们跑）。
    /// `float` = 小窗口是透明的：工具栏画成和窗口里一样的圆角条，放在给的位置（位置指的是工具栏的哪个角），四周留给
    /// 提示和弹出菜单。没有（系统合成用不了）= 小窗口不透明、只有画出来的那么大，工具栏铺在左上角
    #[cfg(windows)]
    pub(crate) fn dock_ui(&mut self, ctx: &egui::Context, float: Option<(egui::Pos2, Align2)>) -> egui::Rect {
        let info_was_open = self.info_open;
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.flip.button = None;
        }
        let p = theme::palette(ctx);
        let kind = self.bar_kind();
        let (pos, pivot) = float.unwrap_or((egui::Pos2::ZERO, Align2::LEFT_TOP));
        let frame = match float {
            // 不要阴影：阴影也算小窗口的地方，会盖住图片窗口底边那一圈、挡住从那里拖动改大小
            Some(_) => widgets::floating_frame(p).shadow(egui::Shadow::NONE),
            None => egui::Frame::new().fill(p.floating).inner_margin(egui::Margin::symmetric(6, 6)),
        };
        let area = Area::new(Id::new("dock")).order(Order::Foreground).pivot(pivot).fixed_pos(pos).show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.vertical(|ui| {
                    if self.is_animated() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            self.anim_contents(ui);
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.toolbar_contents(ui);
                    });
                });
            });
        });
        // 和窗口里那条比：不透明的小窗口里那条没有 1 点的边框
        self.toolbar_w[kind] = area.response.rect.width() + if float.is_some() { 0.0 } else { 2.0 };
        self.dock_popup = ctx.any_popup_open();
        // 外置工具栏也在信息面板外；点其它按钮时顺手收起，打开信息的那一下除外。
        if info_was_open && ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)) {
            self.info_open = false;
        }
        area.response.rect
    }

    /// 工具栏的样子：0 / 1 = 窄（没有「适应窗口」「原始大小」），2 / 3 = 宽；单数 = 动图（多一条播放条）
    pub(crate) fn bar_kind(&self) -> usize {
        usize::from(self.canvas.width() >= 640.0) * 2 + usize::from(self.is_animated())
    }

    /// 窗口循环问：小窗口还要不要留着（关掉了这个选项或无边框时连它的显卡设备一起放掉）
    #[cfg(windows)]
    pub(crate) fn dock_allowed(&self) -> bool {
        self.settings.window.borderless && self.settings.window.toolbar_outside
    }

    /// 窗口循环问：要不要显示浮动工具栏的小窗口
    #[cfg(windows)]
    pub(crate) fn dock_wanted(&self) -> bool {
        self.docked && self.bar_shown && !self.window_op && !self.fullscreen
    }

    /// 信息面板给固定的工具栏、播放条留出底部空间，不随鼠标悬停改变高度。
    pub(super) fn info_bottom(&self, full: Rect) -> f32 {
        if let Some(strip) = self.thumbnail_strip_rect() {
            strip.top().max(full.top() + 100.0).min(full.bottom())
        } else if self.docked {
            full.bottom()
        } else {
            let bars = if self.is_animated() { 2.0 } else { 1.0 };
            (self.canvas.bottom() - BAR_GAP - bars * (BAR_H + 8.0)).max(full.top() + 100.0).min(full.bottom())
        }
    }

    /// 窗口循环告诉界面鼠标在不在小窗口上
    #[cfg(windows)]
    pub(crate) fn set_dock_hover(&mut self, on: bool) {
        self.dock_hover = on;
    }

    fn toolbar_contents(&mut self, ui: &mut egui::Ui) {
        let t = tr();
        let many = self.folder.len() > 1;
        let has = self.shown.is_some();
        let prev = widgets::icon_button(ui, Icon::Prev, t.prev, &self.settings.shortcuts.view(Action::Previous), many);
        self.flip_button(&prev, -1, many);
        let pos = if self.folder.is_empty() { String::new() } else { format!("{} / {}", self.folder.index + 1, self.folder.len()) };
        // 窄窗口留出旋转下拉按钮的位置。
        let compact = self.canvas.width() < 640.0;
        let counter_width = if compact { 58.0 } else { 76.0 };
        ui.add_sized([counter_width, 32.0], egui::Label::new(egui::RichText::new(pos).size(13.0)));
        let next = widgets::icon_button(ui, Icon::Next, t.next, &self.settings.shortcuts.view(Action::Next), many);
        self.flip_button(&next, 1, many);
        widgets::separator(ui);
        if widgets::icon_button(ui, Icon::ZoomOut, t.zoom_out, &self.settings.shortcuts.view(Action::ZoomOut), has).clicked() {
            self.zoom_step(false);
        }
        let pct = format!("{:.0}%", self.view.zoom * 100.0);
        let button = egui::Button::new(egui::RichText::new(pct).size(13.0)).min_size(vec2(if compact { 48.0 } else { 58.0 }, 32.0)).frame_when_inactive(false);
        // 点菜单里面不关（默认点哪儿都关：点输入框菜单就没了，打的字变成快捷键），点外面、回车、选预设才关
        let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let menu = MenuButton::from_button(button).config(config).ui(ui, |ui| {
            // 输入比例（回车生效），或选预设
            ui.horizontal(|ui| {
                let out = egui::TextEdit::singleline(&mut self.zoom_text).desired_width(56.0).hint_text("100").show(ui);
                let r = out.response;
                // 刚打开：光标放进去、现在的比例全选，直接打字就换掉
                if std::mem::take(&mut self.zoom_focus) {
                    r.request_focus();
                    let mut state = out.state;
                    let n = self.zoom_text.chars().count();
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                    state.store(ui.ctx(), r.id);
                }
                ui.label("%");
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Ok(v) = self.zoom_text.trim().trim_end_matches('%').parse::<f32>()
                        && v > 0.0
                    {
                        self.zoom_set(v / 100.0);
                    }
                    ui.close();
                }
            });
            ui.separator();
            for z in [0.25f32, 0.5, 1.0, 2.0, 4.0] {
                if ui.button(format!("{:.0}%", z * 100.0)).clicked() {
                    self.zoom_set(z);
                    ui.close();
                }
            }
        });
        if menu.0.clicked() {
            self.zoom_text = format!("{:.0}", self.view.zoom * 100.0);
            self.zoom_focus = true;
        }
        if widgets::icon_button(ui, Icon::ZoomIn, t.zoom_in, &self.settings.shortcuts.view(Action::ZoomIn), has).clicked() {
            self.zoom_step(true);
        }
        // 窗口窄时不放「适应窗口」「原始大小」按钮（Ctrl+0 / Ctrl+1、双击还在）
        if !compact {
            if widgets::icon_button(ui, Icon::Fit, t.fit, &self.settings.shortcuts.view(Action::Fit), has).clicked() {
                self.zoom_fit_shown();
            }
            if widgets::icon_button(ui, Icon::Actual, t.actual, &self.settings.shortcuts.view(Action::Actual), has).clicked() {
                self.zoom_actual();
            }
        }
        // 锁定缩放：窗口窄时也留着（没有快捷键）
        if widgets::icon_button_ex(ui, Icon::Lock, t.lock_zoom, "", true, self.settings.lock_zoom, None).clicked() {
            self.settings.lock_zoom = !self.settings.lock_zoom;
            self.save_settings();
        }
        widgets::separator(ui);
        if widgets::icon_button(ui, Icon::RotateCw, t.rotate_cw, &self.settings.shortcuts.view(Action::RotateCw), has).clicked() {
            self.rotate(true);
        }
        // 只显示着缩略图时也能编辑：点了先解码原图，到了再进入
        let editable = has && self.has_image() && !self.is_animated();
        let more = widgets::dropdown_button(ui, has, t.rotation_options);
        egui::Popup::menu(&more).show(|ui| {
            ui.set_min_width(200.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            for (action, label) in [(Action::RotateCw, t.rotate_cw), (Action::RotateCcw, t.rotate_ccw)] {
                let shortcut = self.settings.shortcuts.view(action);
                if ui.add(egui::Button::new(format!("{label} 90°")).shortcut_text(shortcut)).clicked() {
                    self.rotate(action == Action::RotateCw);
                    ui.close();
                }
            }
            if ui.button(t.rotate_180).clicked() {
                self.rotate(true);
                self.rotate(true);
                ui.close();
            }
            ui.separator();
            if ui.add_enabled(editable, egui::Button::new(t.straighten_photo)).on_disabled_hover_text(t.anim_no_edit).clicked() {
                ui.close();
                self.enter_edit(super::edit::Tool::Crop);
            }
        });
        let tip = if self.is_animated() { t.anim_no_edit } else { t.edit };
        if widgets::icon_button(ui, Icon::Edit, tip, &self.settings.shortcuts.view(Action::Edit), editable).clicked() {
            self.enter_edit(super::edit::Tool::Select);
        }
        let deletable = self.cur.as_ref().is_some_and(|c| !c.clipboard);
        let del = widgets::icon_button_ex(ui, Icon::Delete, t.delete, &self.settings.shortcuts.view(Action::DeleteFile), deletable, false, None);
        if del.hovered() && deletable {
            // 悬停变红
            let r = Rect::from_center_size(del.rect.center(), Vec2::splat(widgets::ICON));
            icons::paint(ui, Icon::Delete, r, theme::palette(ui.ctx()).danger);
        }
        if del.clicked() {
            self.request_delete(false);
        }
        let tip = if self.settings.thumbnail_strip { t.thumbnails_off } else { t.thumbnails_on };
        let mut thumbnails = widgets::icon_button_ex(ui, Icon::Thumbnails, tip, "", true, self.settings.thumbnail_strip, None);
        if !self.settings.single_instance && self.settings.thumbnail_strip {
            thumbnails = thumbnails.on_hover_text(t.s_thumbnail_multi_hint);
        }
        if thumbnails.clicked() {
            self.set_thumbnail_strip(!self.settings.thumbnail_strip);
        }
        if widgets::icon_button_ex(ui, Icon::Info, t.info, &self.settings.shortcuts.view(Action::Info), has, self.info_open, None).clicked() {
            self.info_open = !self.info_open;
        }
    }

    fn anim_contents(&mut self, ui: &mut egui::Ui) {
        let t = tr();
        let gif = self.decoded().is_some_and(|d| d.info.format == "GIF");
        let delay = self.decoded().and_then(|d| match &d.content {
            crate::decode::Content::Animation { delays, .. } => self.play.as_ref().and_then(|p| delays.get(p.index).copied()),
            _ => None,
        });
        let Some(play) = &mut self.play else { return };
        let (icon, tip) = if play.playing { (Icon::Pause, t.pause) } else { (Icon::Play, t.play) };
        if widgets::icon_button(ui, icon, tip, &self.settings.shortcuts.view(Action::Play), true).clicked() {
            play.toggle();
        }
        if widgets::icon_button(ui, Icon::FramePrev, t.frame_prev, &self.settings.shortcuts.view(Action::FramePrev), true).clicked() {
            play.step(-1);
        }
        if widgets::icon_button(ui, Icon::FrameNext, t.frame_next, &self.settings.shortcuts.view(Action::FrameNext), true).clicked() {
            play.step(1);
        }
        let capture = gif && {
            let tip = if play.playing { t.pause_to_capture } else { t.capture_frame };
            widgets::icon_button(ui, Icon::Camera, tip, "", !play.playing).clicked()
        };
        let n = play.count();
        let width = if gif && self.canvas.width() < 640.0 { 166.0 } else { 200.0 };
        if let Some(i) = scrubber(ui, play.index, n, width) {
            play.seek(i);
            play.playing = false;
        }
        ui.add_sized([84.0, 32.0], egui::Label::new(egui::RichText::new(format!("{} / {}", play.index + 1, n)).size(13.0)));
        if let Some(d) = delay {
            ui.add_sized([56.0, 32.0], egui::Label::new(egui::RichText::new(format!("{} ms", d.as_millis())).size(13.0)));
        }
        let button = egui::Button::new(egui::RichText::new(format!("{}×", play.speed)).size(13.0)).min_size(vec2(48.0, 32.0)).frame_when_inactive(false);
        MenuButton::from_button(button).ui(ui, |ui| {
            for s in SPEEDS {
                if ui.button(format!("{s}×")).clicked() {
                    play.set_speed(s);
                    ui.close();
                }
            }
        });
        if capture {
            self.save_as();
        }
    }

    /// 翻页按钮：按下就翻一张，按住连续翻（`flip`）；键盘 / 读屏软件的「点击」也翻一张
    fn flip_button(&mut self, resp: &egui::Response, d: isize, enabled: bool) {
        if !enabled {
            return;
        }
        let (pressed, down, released, on) = resp.ctx.input(|i| {
            let p = &i.pointer;
            (p.primary_pressed(), p.primary_down(), p.primary_released(), p.latest_pos().is_some_and(|q| resp.interact_rect.contains(q)))
        });
        if pressed && resp.is_pointer_button_down_on() {
            self.flip.pressed = Some(d);
            self.flip.button = Some(resp.id);
        }
        if down && on && self.flip.button == Some(resp.id) {
            self.flip.held = Some(d);
        } else if resp.clicked() && !down && (pressed || !released) {
            // 同一帧里按下又松开，或者键盘 / 读屏软件的点击（鼠标的普通点击在按下时已经翻过）
            self.flip.pressed = Some(d);
        }
    }

    /// 画布去掉图片信息面板占的地方（左右按钮和提示避开它，工具栏位置固定）
    pub(crate) fn free_rect(&self, ctx: &egui::Context) -> Rect {
        let mut r = self.canvas;
        r.min.x = (r.min.x + self.info_width(ctx)).min(r.max.x);
        r
    }

    fn edge_arrows(&mut self, ctx: &egui::Context) {
        if self.folder.len() < 2 || self.modal_open() || self.menu_open || self.menu_pending {
            return;
        }
        let pos = ctx.input(|i| i.pointer.hover_pos());
        let r = self.free_rect(ctx);
        let strip = self.thumbnail_strip_shown_rect();
        let zone = (r.width() * 0.15).clamp(60.0, 160.0);
        let p = theme::palette(ctx);
        for (left, icon, d, tip) in [(true, Icon::Prev, -1, tr().prev), (false, Icon::Next, 1, tr().next)] {
            let center = pos2(if left { r.left() + 36.0 } else { r.right() - 36.0 }, r.center().y);
            // 矮窗口里缩略条可能跨过画布中线；不能让翻页按钮盖住可点击的小图。
            if strip.is_some_and(|strip| strip.intersects(Rect::from_center_size(center, Vec2::splat(40.0)))) {
                continue;
            }
            // 在图片信息面板上时不算靠近左边
            let near = pos.is_some_and(|q| q.x >= r.left() && if left { q.x < r.left() + zone } else { q.x > r.right() - zone });
            let a = ctx.animate_bool_with_time(Id::new(("edge", left)), near, 0.15);
            if a <= 0.0 {
                continue;
            }
            Area::new(Id::new(("edge-area", left))).order(Order::Foreground).fixed_pos(center - Vec2::splat(20.0)).interactable(a > 0.5).show(ctx, |ui| {
                ui.set_opacity(a);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                let fill = if resp.hovered() { p.surface } else { p.floating };
                ui.painter().circle(rect.center(), 20.0, fill, Stroke::new(1.0, p.divider));
                icons::paint(ui, icon, Rect::from_center_size(rect.center(), Vec2::splat(20.0)), p.text);
                let resp = resp.on_hover_text(tip);
                self.flip_button(&resp, d, true);
            });
        }
    }

    /// 用户缩放了（滚轮、双击、快捷键、工具栏）：在图片下面显示一下比例
    pub(crate) fn show_zoom(&mut self) {
        self.zoom_osd = Some(std::time::Instant::now());
    }

    /// 缩放比例：图片下边居中，小字、半透明的底，一下就出来，停一会儿后淡出；浮动工具栏显示着时不出（上面有比例）。
    /// 停着时不画，淡出 50 ms 画一次（省电：缩放停下后只多画几帧）
    pub(crate) fn zoom_osd_ui(&mut self, ctx: &egui::Context) {
        let Some(last) = self.zoom_osd else { return };
        let since = last.elapsed().as_secs_f32();
        if since > ZOOM_HOLD + ZOOM_FADE || self.modal_open() || self.cur.is_none() || self.bar_shown && self.editor.is_none() {
            self.zoom_osd = None;
            return;
        }
        let o = ((ZOOM_HOLD + ZOOM_FADE - since) / ZOOM_FADE).min(1.0);
        // egui 会从延时里减去预计的一帧时间（提前醒）：加回去，淡出时才真是 50 ms 画一次，不是每帧都画
        let early = ctx.input(|i| i.predicted_dt);
        ctx.request_repaint_after(Duration::from_secs_f32(if since < ZOOM_HOLD { ZOOM_HOLD - since } else { ZOOM_STEP } + early));
        let r = if self.editor.is_some() { self.canvas } else { self.free_rect(ctx) };
        let text = zoom_text(self.view.target_zoom());
        // 编辑时在状态栏上面
        let lift = if self.editor.is_some() { 12.0 } else { 18.0 };
        Area::new(Id::new("zoom-osd"))
            .order(Order::Tooltip)
            // 一下就出来：不用 Area 自己的淡入（那要多画十来帧）
            .fade_in(false)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(r.center().x, r.bottom() - lift))
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_opacity(o);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                egui::Frame::new()
                    .fill(egui::Color32::from_black_alpha(130))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(9, 3))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(text).size(12.0).color(egui::Color32::from_white_alpha(235)));
                    });
            });
    }

    pub(crate) fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((text, at)) = &self.toast else { return };
        let age = at.elapsed().as_secs_f32();
        if age > 2.0 {
            self.toast = None;
            return;
        }
        let o = if age > 1.7 { (2.0 - age) / 0.3 } else { 1.0 };
        ctx.request_repaint_after(Duration::from_secs_f32(if age < 1.7 { 1.7 - age } else { 0.03 }));
        let p = theme::palette(ctx);
        let text = text.clone();
        let free = if self.editor.is_some() { self.canvas } else { self.free_rect(ctx) };
        // 和信息面板一样预留底部空间，鼠标移入或移出时提示不跳动。
        let mut bottom = if self.editor.is_none() && self.cur.is_some() { self.info_bottom(free) } else { free.bottom() };
        if self.zoom_osd.is_some() {
            bottom = bottom.min(free.bottom() - 42.0);
        }
        let id = Id::new("toast");
        Area::new(id)
            .order(Order::Tooltip)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(pos2(free.left() + 12.0, bottom - 12.0))
            .fade_in(false)
            .interactable(false)
            .sizing_pass(text_changed(ctx, id, &text))
            .show(ctx, |ui| {
                ui.set_max_width((free.width() - 24.0).max(32.0));
                ui.set_opacity(o);
                egui::Frame::new()
                    .fill(p.text.gamma_multiply(0.94))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(text).size(14.0).color(p.canvas));
                    });
            });
    }
}

/// 缩放比例提示停多久、淡出多久、淡出时多久画一次（秒）
const ZOOM_HOLD: f32 = 0.7;
const ZOOM_FADE: f32 = 0.3;
const ZOOM_STEP: f32 = 0.05;

/// 「100%」；小于 10% 时留一位小数（0.5% 不显示成 0%）
pub(crate) fn zoom_text(zoom: f32) -> String {
    let pct = zoom * 100.0;
    if pct < 9.95 { format!("{pct:.1}%") } else { format!("{pct:.0}%") }
}

/// 提示的文字变了：要重新量大小。Area 记着上一次的大小，不重新量的话长提示按上一条短提示的宽度换行，排成一竖条
fn text_changed(ctx: &egui::Context, id: Id, text: &str) -> bool {
    ctx.data_mut(|d| {
        let last = d.get_temp_mut_or_default::<String>(id.with("text"));
        let changed = last.as_str() != text;
        if changed {
            text.clone_into(last);
        }
        changed
    })
}

/// 帧进度条：返回拖到的帧
fn scrubber(ui: &mut egui::Ui, index: usize, n: usize, width: f32) -> Option<usize> {
    let p = theme::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 14.0, 4.0));
    let frac = if n > 1 { index as f32 / (n - 1) as f32 } else { 0.0 };
    let x = track.left() + frac * track.width();
    ui.painter().rect_filled(track, CornerRadius::same(2), p.divider);
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), CornerRadius::same(2), p.accent);
    let r = if resp.hovered() || resp.dragged() { 7.0 } else { 6.0 };
    ui.painter().circle_filled(pos2(x, rect.center().y), r, p.accent);
    if (resp.dragged() || resp.clicked())
        && n > 1
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let f = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        return Some((f * (n - 1) as f32).round() as usize);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::viewer::loader::Loader;

    /// 鼠标停在窗口底部画一帧，返回工具栏是否显示
    fn hover_bottom(app: &mut App, ctx: &egui::Context) -> bool {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))), ..Default::default() };
        input.events.push(egui::Event::PointerMoved(pos2(500.0, 690.0)));
        crate::ui::test_frame(ctx, input, |ui| {
            app.canvas = ui.max_rect();
            app.chrome(ui.ctx());
        });
        app.bar_shown
    }

    #[test]
    fn a_short_error_page_keeps_its_buttons_reachable() {
        let ctx = egui::Context::default();
        let settings = Settings { toolbar_pinned: true, ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let error = crate::decode::Error::TooLarge { width: 24192, height: 32256 };
        app.cur = Some(crate::app::Current { path: "a.png".into(), loaded: Some(Err(error)), preview: None, since: std::time::Instant::now(), clipboard: false });
        crate::ui::test_frame(&ctx, Default::default(), |ui| {
            app.canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(255.0, 150.0));
            app.chrome(ui.ctx());
        });
        assert!(!app.bar_shown);
        assert!(hover_bottom(&mut app, &ctx));
    }

    #[test]
    fn pinned_bar_respects_fullscreen_and_menu_visibility() {
        let ctx = egui::Context::default();
        let settings = Settings { toolbar_pinned: true, ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        play_gif(&mut app);
        let visible = |app: &mut App| {
            crate::ui::test_frame(&ctx, Default::default(), |ui| {
                app.canvas = ui.max_rect();
                app.chrome(ui.ctx());
            });
            app.bar_shown
        };
        assert!(visible(&mut app));
        app.fullscreen = true;
        assert!(!visible(&mut app));
        app.settings.hide_toolbar_fullscreen = false;
        assert!(visible(&mut app));
        app.menu_open = true;
        assert!(!visible(&mut app));
    }

    #[test]
    fn the_bottom_toolbar_stays_hidden_while_a_dialog_is_open() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        app.cur = Some(crate::app::Current { path: "a.png".into(), loaded: None, preview: None, since: std::time::Instant::now(), clipboard: false });
        assert!(hover_bottom(&mut app, &ctx));
        // 设置画在图片窗口里时（Windows 上平时在单独的窗口里，不挡）
        app.settings_page = Some(Default::default());
        app.settings_window_failed = true;
        assert!(!hover_bottom(&mut app, &ctx));
        app.settings_page = None;
        assert!(hover_bottom(&mut app, &ctx));
        // 右键菜单开着时也不出来（菜单靠近底部时会被它盖住）
        app.menu_open = true;
        assert!(!hover_bottom(&mut app, &ctx));
        app.menu_open = false;
        assert!(hover_bottom(&mut app, &ctx));
    }

    /// 一张三帧的动图在播放
    fn play_gif(app: &mut App) {
        let info = crate::decode::Info { format: "GIF", width: 400, height: 300, bits: 8, channels: 4, has_alpha: false, translucent: false, file_size: 0, jpeg_quality: None, exif: None, icc: None };
        let content = crate::decode::Content::Animation { frames: Vec::new(), delays: vec![Duration::from_millis(40); 3], plays: None, source: None };
        let decoded = std::sync::Arc::new(crate::decode::Decoded { info, content });
        app.cur = Some(crate::app::Current { path: "a.gif".into(), loaded: Some(Ok(decoded)), preview: None, since: std::time::Instant::now(), clipboard: false });
        app.play = Some(crate::viewer::playback::Playback::new(3, None, true, false));
    }

    #[test]
    fn gif_capture_button_tracks_playback_without_moving_the_timeline() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        play_gif(&mut app);
        let mut capture = |playing| {
            app.play.as_mut().unwrap().playing = playing;
            let output = crate::ui::test_frame(&ctx, Default::default(), |ui| { ui.horizontal(|ui| app.anim_contents(ui)); });
            let label = if playing { tr().pause_to_capture } else { tr().capture_frame };
            let tree = output.platform_output.accesskit_update.unwrap();
            let (_, button) = tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).unwrap();
            assert_eq!(button.is_disabled(), playing);
            button.bounds().unwrap()
        };
        assert_eq!(capture(true), capture(false));
    }

    /// 问题 #9：点信息按钮后鼠标留在原位，再点一次就能关闭；面板不能推走或挡住工具栏。
    #[test]
    fn the_info_button_stays_in_place_and_can_close_the_panel() {
        for (width, height, animated, fullscreen) in [(1000.0, 700.0, false, false), (600.0, 700.0, true, false), (520.0, 360.0, true, true)] {
            let ctx = egui::Context::default();
            let settings = Settings { ask_default_app: false, ..Default::default() };
            let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
            play_gif(&mut app);
            if !animated {
                app.cur.as_mut().unwrap().loaded = Some(Ok(std::sync::Arc::new(crate::decode::from_rgba(image::RgbaImage::new(400, 300), "PNG"))));
                app.play = None;
            }
            app.fullscreen = fullscreen;
            app.shown = Some(super::super::Shown { width: 400, height: 300, has_alpha: false, translucent: false });
            let mut time = 0.0;
            let mut frame = |app: &mut App, events: Vec<egui::Event>| {
                time += 0.05;
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))), time: Some(time), events, ..Default::default() };
                crate::ui::test_frame(&ctx, input, |ui| {
                    let info_was_open = app.info_open;
                    app.canvas_ui(ui);
                    app.chrome(ui.ctx());
                    app.info_panel(ui.ctx(), info_was_open);
                });
            };
            for _ in 0..6 {
                frame(&mut app, vec![egui::Event::PointerMoved(pos2(width / 2.0, height - 20.0))]);
            }
            let before = ctx.memory(|m| m.area_rect(Id::new("toolbar"))).unwrap();
            let at = pos2(before.right() - 23.0, before.center().y);
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            frame(&mut app, vec![egui::Event::PointerMoved(at)]);
            frame(&mut app, vec![button(true)]);
            frame(&mut app, vec![button(false)]);
            assert!(app.info_open, "info button opens the panel at width {width}");
            for _ in 0..6 {
                frame(&mut app, vec![]);
            }
            let after = ctx.memory(|m| m.area_rect(Id::new("toolbar"))).unwrap();
            assert_eq!(before, after, "opening info must not move the toolbar at width {width}");
            let info = ctx.memory(|m| m.area_rect(Id::new("info"))).unwrap();
            assert!(!info.intersects(after), "info must not cover the toolbar");
            if animated {
                let anim = ctx.memory(|m| m.area_rect(Id::new("animbar"))).unwrap();
                assert!(!info.intersects(anim), "info must not cover the playback controls");
                assert!((anim.center().x - after.center().x).abs() < 1.0);
            }
            frame(&mut app, vec![button(true)]);
            frame(&mut app, vec![button(false)]);
            assert!(!app.info_open, "clicking the same position closes info at width {width}");
            // 面板内部、图片/留白、工具栏上的其它按钮：内部不关，外部的普通单击关掉。
            let click = |at| vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
                egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
            ];
            for outside in [pos2(width - 40.0, 80.0), pos2(width - 40.0, height / 2.0), pos2(15.0, height - 20.0), pos2(before.left() + 190.0, before.center().y)] {
                app.info_open = true;
                for _ in 0..6 {
                    frame(&mut app, vec![]);
                }
                frame(&mut app, click(pos2(50.0, 60.0)));
                assert!(app.info_open, "clicking inside the info panel must keep it open");
                frame(&mut app, click(outside));
                assert!(!app.info_open, "clicking outside at {outside:?} closes info at width {width}");
            }
            app.info_open = true;
            let start = pos2(width - 40.0, height / 2.0);
            let end = start - vec2(30.0, 30.0);
            frame(&mut app, vec![egui::Event::PointerMoved(start)]);
            frame(&mut app, vec![egui::Event::PointerButton { pos: start, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
            frame(&mut app, vec![egui::Event::PointerMoved(end)]);
            frame(&mut app, vec![egui::Event::PointerButton { pos: end, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
            assert!(app.info_open, "dragging outside the panel keeps info open");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_outside_toolbar_stays_available_when_info_grows_the_window() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        play_gif(&mut app);
        app.settings.window.borderless = true;
        app.info_open = true;
        app.dock_hover = true;
        app.grown = Some(super::super::frameless::Grown { home: (500, 300, 800, 500), image: (500, 300, 800, 500), asked: (200, 120, 800, 680), shrinking: false, idle: 0, waited: 0 });
        crate::ui::test_frame(&ctx, egui::RawInput::default(), |ui| {
            app.canvas = Rect::from_min_size(pos2(300.0, 180.0), vec2(300.0, 200.0));
            app.chrome(ui.ctx());
        });
        assert!(app.dock_wanted(), "the info toggle in the outside toolbar must stay available");
        app.menu_open = true;
        crate::ui::test_frame(&ctx, egui::RawInput::default(), |ui| app.chrome(ui.ctx()));
        assert!(!app.dock_wanted(), "a context menu still hides the toolbar");
    }

    #[cfg(windows)]
    #[test]
    fn the_outside_info_button_toggles_on_each_click() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        play_gif(&mut app);
        app.cur.as_mut().unwrap().loaded = Some(Ok(std::sync::Arc::new(crate::decode::from_rgba(image::RgbaImage::new(400, 300), "PNG"))));
        app.play = None;
        app.shown = Some(super::super::Shown { width: 400, height: 300, has_alpha: false, translucent: false });
        app.canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 200.0));
        let mut time = 0.0;
        let mut frame = |app: &mut App, events| {
            time += 0.05;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 420.0))), time: Some(time), events, ..Default::default() };
            let mut bar = Rect::NOTHING;
            crate::ui::test_frame(&ctx, input, |_| bar = app.dock_ui(&ctx, Some((pos2(16.0, 16.0), Align2::LEFT_TOP))));
            bar
        };
        frame(&mut app, vec![]);
        let bar = frame(&mut app, vec![]);
        let at = pos2(bar.right() - 23.0, bar.bottom() - 23.0);
        for expected in [true, false, true, false] {
            frame(&mut app, vec![egui::Event::PointerMoved(at)]);
            frame(&mut app, vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
            frame(&mut app, vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
            assert_eq!(app.info_open, expected, "toolbar {bar:?}, click {at:?}");
        }
    }

    /// 窗口里的一帧，过 50 ms；和 `App::frame` 一样先处理按键、再画工具栏。返回这一帧的窗口命令
    fn pass(app: &mut App, ctx: &egui::Context, t: &mut f64, events: Vec<egui::Event>) -> Vec<egui::ViewportCommand> {
        *t += 0.05;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))), time: Some(*t), events, ..Default::default() };
        let mut out = crate::ui::test_frame(ctx, input, |ui| {
            app.canvas = ui.max_rect();
            app.keyboard(ui.ctx());
            app.chrome(ui.ctx());
        });
        out.viewport_output.remove(&egui::ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
    }

    /// 鼠标移到窗口底部、等播放条出来，点它最右边的播放速度按钮；返回按钮的位置
    fn open_speed_menu(app: &mut App, ctx: &egui::Context, t: &mut f64) -> egui::Pos2 {
        for _ in 0..6 {
            pass(app, ctx, t, vec![egui::Event::PointerMoved(pos2(500.0, 690.0))]);
        }
        let bar = ctx.memory(|m| m.area_rect(Id::new("animbar"))).expect("play bar shown");
        // 边框 1、内边距 6，按钮宽 48
        let at = pos2(bar.right() - 31.0, bar.center().y);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(app, ctx, t, vec![egui::Event::PointerMoved(at)]);
        pass(app, ctx, t, vec![button(true)]);
        pass(app, ctx, t, vec![button(false)]);
        assert!(egui::Popup::is_any_open(ctx), "speed menu open");
        at
    }

    /// 问题 #7：播放时点开播放速度菜单，鼠标往上移到菜单项上（离开了底部的感应区），菜单和工具栏都还在
    #[test]
    fn the_speed_menu_of_a_playing_gif_stays_open_while_the_pointer_moves_up_into_it() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        play_gif(&mut app);
        let mut t = 0.0;
        let at = open_speed_menu(&mut app, &ctx, &mut t);
        // 菜单在按钮上面；停在那儿比工具栏淡出（0.15 秒）久
        for y in [at.y - 40.0, at.y - 80.0, 300.0, 300.0, 300.0, 300.0, 300.0, 300.0] {
            pass(&mut app, &ctx, &mut t, vec![egui::Event::PointerMoved(pos2(at.x, y))]);
        }
        assert!(egui::Popup::is_any_open(&ctx), "menu still open");
        assert!(app.bar_shown);
        assert!(app.play.as_ref().is_some_and(|p| p.playing));
        // 菜单关了（选了一项），鼠标不在底部：收起
        egui::Popup::close_all(&ctx);
        pass(&mut app, &ctx, &mut t, vec![egui::Event::PointerMoved(pos2(at.x, 300.0))]);
        assert!(!app.bar_shown);
    }

    /// 工具栏上的菜单开着按 Esc：只关菜单，不关程序（按键在工具栏画出来之前处理）
    #[test]
    fn esc_closes_an_open_toolbar_menu_and_not_the_window() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        play_gif(&mut app);
        let mut t = 0.0;
        open_speed_menu(&mut app, &ctx, &mut t);
        let esc = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        let cmds = pass(&mut app, &ctx, &mut t, vec![esc(true), esc(false)]);
        assert!(!cmds.contains(&egui::ViewportCommand::Close));
        assert!(!egui::Popup::is_any_open(&ctx), "Esc closed the menu");
        // 没有菜单开着：Esc 照旧关程序
        assert!(pass(&mut app, &ctx, &mut t, vec![esc(true), esc(false)]).contains(&egui::ViewportCommand::Close));
    }

    /// 先显示一条短提示，再显示一条长的：长的按自己的宽度排，不按上一条的宽度换行
    #[test]
    fn a_long_toast_after_a_short_one_keeps_its_own_width() {
        let size = |first: Option<&str>| {
            let ctx = egui::Context::default();
            let settings = Settings { ask_default_app: false, ..Default::default() };
            let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
            let frame = |app: &mut App| {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))), ..Default::default() };
                crate::ui::test_frame(&ctx, input, |ui| {
                    app.canvas = ui.max_rect();
                    app.toast_ui(ui.ctx());
                });
            };
            if let Some(t) = first {
                app.show_toast(t);
                for _ in 0..3 {
                    frame(&mut app);
                }
            }
            app.show_toast("一条长一点的提示：二十来个字，应该排在一行里");
            for _ in 0..3 {
                frame(&mut app);
            }
            let rect = ctx.memory(|m| m.area_rect(Id::new("toast"))).unwrap();
            assert!(rect.left() < 20.0 && rect.bottom() > 670.0);
            rect.size()
        };
        assert_eq!(size(Some("好")), size(None));
    }
}
