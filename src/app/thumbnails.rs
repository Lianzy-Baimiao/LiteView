//! 按需显示的同目录缩略图条。只布局可见项，图片缓存与主图预读分开。

use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use egui::{Align2, Area, Color32, FontId, Id, Order, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::App;
use super::chrome::{BAR_GAP, BAR_H, DOCK_ROOM};
use crate::i18n::tr;
use crate::ui::{theme, widgets};

const IMAGE: Vec2 = vec2(96.0, 72.0);
const ITEM_WIDTH: f32 = 104.0;
const CONTENT_HEIGHT: f32 = 80.0;
const STRIP_HEIGHT: f32 = 104.0;
const MAX_WIDTH: f32 = 900.0;
const LOAD_DELAY: f64 = 0.2;

#[derive(Default)]
pub(crate) struct StripState {
    directory: Option<PathBuf>,
    current: Option<PathBuf>,
    index: usize,
    offset: f32,
    shown: bool,
    hover_since: Option<f64>,
    pointer_captured: bool,
}

fn visible_indices(viewport: Rect, count: usize) -> Range<usize> {
    let start = ((viewport.left().max(0.0) / ITEM_WIDTH).floor() as usize).min(count);
    let end = ((viewport.right().max(0.0) / ITEM_WIDTH).ceil() as usize).min(count);
    start..end.max(start)
}

impl App {
    /// 工具栏和设置页共用：立即保存；关闭时释放缓存并停止后台任务。
    pub(super) fn set_thumbnail_strip(&mut self, enabled: bool) {
        self.settings.thumbnail_strip = enabled;
        if !enabled {
            self.thumbnail_ui = StripState::default();
            self.thumbnails.clear();
        }
        self.update_thumbnail_performance_toast();
        self.save_settings();
        self.ctx.request_repaint();
    }

    pub(super) fn update_thumbnail_performance_toast(&mut self) {
        if !self.settings.single_instance && self.settings.thumbnail_strip {
            self.show_toast(tr().thumbnail_multi_toast);
        } else if self.toast.as_ref().is_some_and(|(text, _)| {
            text == crate::i18n::ZH.thumbnail_multi_toast || text == crate::i18n::EN.thumbnail_multi_toast
        }) {
            self.toast = None;
        }
    }

    /// 与 chrome 使用同一位置；画布先处理输入时也能知道即将出现的浮层边界。
    pub(super) fn thumbnail_strip_rect(&self) -> Option<Rect> {
        if !self.settings.thumbnail_strip || self.editor.is_some() || self.folder.len() < 2 || self.cur.as_ref().is_none_or(|cur| cur.clipboard) {
            return None;
        }
        let canvas = self.canvas;
        let docked = self.frameless() && self.settings.window.toolbar_outside && canvas.width() < self.toolbar_w[self.bar_kind()] + DOCK_ROOM;
        let bars = if self.is_animated() { 2.0 } else { 1.0 };
        let bottom = if docked { canvas.bottom() - 8.0 } else { canvas.bottom() - BAR_GAP - bars * (BAR_H + 8.0) };
        let height = STRIP_HEIGHT.min(bottom - canvas.top() - 8.0);
        let width = MAX_WIDTH.min(canvas.width() - 16.0).min(self.folder.len() as f32 * ITEM_WIDTH + 14.0);
        if height < 40.0 || width < 40.0 {
            return None;
        }
        Some(Rect::from_min_size(pos2(canvas.center().x - width / 2.0, bottom - height), vec2(width, height)))
    }

    fn thumbnail_gesture_blocked(&self, ctx: &egui::Context) -> bool {
        self.window_op || ctx.input(|input| {
            input.pointer.any_down() && !self.thumbnail_ui.pointer_captured
                && input.pointer.press_origin().is_some_and(|origin| self.thumbnail_strip_rect().is_none_or(|rect| !rect.contains(origin)))
        })
    }

    pub(super) fn thumbnail_strip_shown_rect(&self) -> Option<Rect> {
        if self.thumbnail_ui.shown { self.thumbnail_strip_rect() } else { None }
    }

    pub(super) fn thumbnail_strip_hovered(&self, ctx: &egui::Context) -> bool {
        !self.modal_open() && !self.menu_open && !self.menu_pending && !super::popup_open(ctx)
            && self.thumbnail_strip_rect().is_some_and(|rect| !self.thumbnail_gesture_blocked(ctx) && ctx.input(|input| {
                input.pointer.hover_pos().is_some_and(|at| rect.contains(at)) || self.thumbnail_ui.pointer_captured && input.pointer.any_down()
            }))
    }

    pub(super) fn thumbnail_strip_blocks_pointer(&mut self, ctx: &egui::Context) -> bool {
        let hovered = self.thumbnail_strip_hovered(ctx);
        let (pressed, down) = ctx.input(|input| (input.pointer.any_pressed(), input.pointer.any_down()));
        if hovered && pressed {
            self.thumbnail_ui.pointer_captured = true;
        }
        let captured = self.thumbnail_ui.pointer_captured;
        if !down && !pressed {
            self.thumbnail_ui.pointer_captured = false;
        }
        hovered || captured
    }

    pub(super) fn thumbnail_strip_ui(&mut self, ctx: &egui::Context, toolbar_shown: bool) {
        let rect = self.thumbnail_strip_rect();
        // 其它区域按下时保留已显示的条和滚动位置，但拖动画布经过底部时不弹出、不接管手势。
        let show = toolbar_shown && rect.is_some()
            && (self.thumbnail_ui.shown || !self.thumbnail_gesture_blocked(ctx));
        if !show {
            self.thumbnail_ui.shown = false;
            self.thumbnail_ui.hover_since = None;
            self.thumbnails.hide(ctx);
            return;
        }
        let rect = rect.expect("visible strip has a rectangle");
        let now = ctx.input(|input| input.time);
        let since = *self.thumbnail_ui.hover_since.get_or_insert(now);
        let ready = now - since >= LOAD_DELAY;
        if !ready {
            ctx.request_repaint_after(Duration::from_secs_f64((LOAD_DELAY - (now - since)).max(0.0)));
        }
        let directory = self.folder.dir().map(PathBuf::from);
        let current = self.folder.current().map(PathBuf::from);
        let recenter = !self.thumbnail_ui.shown || self.thumbnail_ui.directory != directory || self.thumbnail_ui.current != current || self.thumbnail_ui.index != self.folder.index;
        self.thumbnail_ui.shown = true;
        self.thumbnail_ui.directory = directory;
        self.thumbnail_ui.current = current;
        self.thumbnail_ui.index = self.folder.index;
        if recenter {
            self.thumbnail_ui.offset = (self.folder.index as f32 * ITEM_WIDTH - (rect.width() - 14.0 - ITEM_WIDTH) / 2.0).max(0.0);
        }
        let allow_decode = ready && self.cur.as_ref().is_some_and(|cur| cur.loaded.is_some() || cur.preview.is_some());
        let ppp = ctx.pixels_per_point().clamp(1.0, 2.0);
        let size = [(IMAGE.x * ppp).round() as u32, (IMAGE.y * ppp).round() as u32];
        let count = self.folder.len();
        let palette = theme::palette(ctx);
        let mut clicked = None;
        // 工具栏的下拉菜单可以盖在缩略图上，关闭菜单的点击不能同时翻图。
        let interactive = !super::popup_open(ctx);
        Area::new(Id::new("thumbnail-strip"))
            .order(Order::Foreground)
            .interactable(interactive)
            .fixed_pos(rect.min)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_width(rect.width());
                ui.set_clip_rect(rect);
                widgets::floating_frame(palette).show(ui, |ui| {
                    ui.set_width((rect.width() - 14.0).max(1.0));
                    ui.set_height((rect.height() - 14.0).max(1.0));
                    ui.style_mut().always_scroll_the_only_direction = true;
                    let height = CONTENT_HEIGHT.min(rect.height() - 24.0).max(12.0);
                    let output = egui::ScrollArea::horizontal()
                        .id_salt("folder-thumbnails")
                        .max_height(height + 10.0)
                        .auto_shrink([false, false])
                        .content_margin(egui::Margin::ZERO)
                        .scroll_source(egui::scroll_area::ScrollSource::ALL)
                        .wheel_scroll_multiplier(Vec2::splat(if self.settings.reverse_thumbnail_scroll { -1.0 } else { 1.0 }))
                        .horizontal_scroll_offset(self.thumbnail_ui.offset)
                        .show_viewport(ui, |ui, viewport| {
                            ui.set_width(count as f32 * ITEM_WIDTH);
                            ui.set_height(height);
                            let origin = ui.min_rect().min;
                            let visible = visible_indices(viewport, count);
                            // 屏内先于两侧缓冲：慢盘也先补用户正看到的图片。
                            let requested: Vec<_> = visible.clone()
                                .chain(visible.start.saturating_sub(2)..visible.start)
                                .chain(visible.end..visible.end.saturating_add(2).min(count))
                                .map(|index| self.folder.files[index].clone()).collect();
                            self.thumbnails.set_visible(&requested, size, ctx, allow_decode);
                            for index in visible {
                                let path = &self.folder.files[index];
                                let cell = Rect::from_min_size(origin + vec2(index as f32 * ITEM_WIDTH, 0.0), vec2(ITEM_WIDTH - 4.0, height));
                                let response = ui.interact(cell, Id::new("folder-thumbnail").with(path), Sense::click());
                                let selected = index == self.folder.index;
                                ui.painter().rect_filled(cell, 5.0, if response.hovered() { palette.hover } else { palette.surface });
                                let texture = self.thumbnails.texture(path);
                                let hint = texture.is_none().then(|| if self.thumbnails.pending(path) || !ready { tr().thumbnail_loading } else { tr().thumbnail_unavailable });
                                if let Some(texture) = texture {
                                    let available = Rect::from_center_size(cell.center(), vec2(IMAGE.x.min(cell.width() - 4.0), IMAGE.y.min(cell.height() - 8.0)));
                                    let dimensions = texture.size_vec2();
                                    let scale = (available.width() / dimensions.x).min(available.height() / dimensions.y);
                                    let image = Rect::from_center_size(available.center(), dimensions * scale);
                                    ui.painter().image(texture.id(), image, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                } else {
                                    let text = if self.thumbnails.pending(path) || !ready { "…" } else { "—" };
                                    ui.painter().text(cell.center(), Align2::CENTER_CENTER, text, FontId::proportional(18.0), palette.text_weak);
                                }
                                if selected || response.has_focus() {
                                    ui.painter().rect_stroke(cell, 5.0, Stroke::new(2.0, palette.accent), egui::StrokeKind::Inside);
                                }
                                let name = crate::natsort::file_name(path);
                                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &name));
                                if interactive && response.clicked() {
                                    clicked = Some(index);
                                }
                                response.on_hover_text(if let Some(hint) = hint { format!("{name}\n{hint}") } else { name });
                            }
                        });
                    self.thumbnail_ui.offset = output.state.offset.x;
                });
            });
        if let Some(index) = clicked {
            self.go(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, WheelAction};
    use crate::viewer::loader::Loader;
    use egui::{Event, Modifiers, PointerButton, RawInput};

    fn app(ctx: &egui::Context, enabled: bool, count: usize) -> App {
        let settings = Settings { ask_default_app: false, thumbnail_strip: enabled, smooth_zoom: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), ctx);
        app.folder.files = (0..count).map(|index| PathBuf::from(format!("/thumbnails/{index}.png"))).collect();
        app.cur = Some(super::super::Current { path: app.folder.files[0].clone(), loaded: None, preview: None, since: std::time::Instant::now(), clipboard: false });
        app.shown = Some(super::super::Shown { width: 400, height: 300, has_alpha: false, translucent: false });
        app
    }

    fn frame(app: &mut App, ctx: &egui::Context, time: &mut f64, events: Vec<Event>) {
        *time += 0.05;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))), time: Some(*time), events, ..Default::default() };
        crate::ui::test_frame(ctx, input, |ui| {
            app.canvas_ui(ui);
            app.chrome(ui.ctx());
        });
    }

    #[test]
    fn absent_setting_stays_off_and_enabled_setting_round_trips() {
        assert!(!Settings::default().thumbnail_strip);
        assert!(!Settings::parse("{}").unwrap().0.thumbnail_strip);
        let settings = Settings { thumbnail_strip: true, ..Default::default() };
        assert!(Settings::parse(&serde_json::to_string(&settings).unwrap()).unwrap().0.thumbnail_strip);
    }

    fn control_rect(output: &egui::FullOutput, role: egui::accesskit::Role, label: &str) -> Rect {
        let bounds = output.platform_output.accesskit_update.as_ref().unwrap().nodes.iter()
            .find(|(_, node)| node.role() == role && node.label() == Some(label))
            .and_then(|(_, node)| node.bounds()).unwrap_or_else(|| panic!("missing control: {label}"));
        Rect::from_min_max(pos2(bounds.x0 as f32, bounds.y0 as f32), pos2(bounds.x1 as f32, bounds.y1 as f32))
    }

    fn click(at: egui::Pos2) -> Vec<Event> {
        vec![Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]
    }

    fn toolbar_frame(app: &mut App, ctx: &egui::Context, size: Vec2, time: &mut f64, outside: bool, events: Vec<Event>) -> egui::FullOutput {
        *time += 0.05;
        crate::ui::test_frame(ctx, RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(*time), events, ..Default::default() }, |ui| {
            #[cfg(windows)]
            if outside {
                app.dock_ui(ui.ctx(), Some((pos2(16.0, 16.0), Align2::LEFT_TOP)));
                return;
            }
            let _ = outside;
            app.canvas_ui(ui);
            app.chrome(ui.ctx());
        })
    }

    #[test]
    fn thumbnail_toolbar_button_toggles_saves_and_highlights_in_each_layout() {
        for (size, outside, single) in [(vec2(1000.0, 700.0), false), (vec2(600.0, 700.0), false), (vec2(520.0, 360.0), false), (vec2(900.0, 420.0), cfg!(windows))]
            .into_iter().flat_map(|(size, outside)| [true, false].map(|single| (size, outside, single))) {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut app = app(&ctx, false, 20);
            app.settings.single_instance = single;
            app.canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 200.0));
            let mut time = 0.0;
            for _ in 0..6 {
                toolbar_frame(&mut app, &ctx, size, &mut time, outside, vec![Event::PointerMoved(pos2(size.x / 2.0, size.y - 20.0))]);
            }
            let output = toolbar_frame(&mut app, &ctx, size, &mut time, outside, vec![]);
            let button = control_rect(&output, egui::accesskit::Role::Button, tr().thumbnails_on);
            let info = control_rect(&output, egui::accesskit::Role::Button, tr().info);
            assert!(button.right() <= info.left() && Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(button));
            for enabled in [true, false, true, false] {
                toolbar_frame(&mut app, &ctx, size, &mut time, outside, click(button.center()));
                assert_eq!(app.settings.thumbnail_strip, enabled);
                assert_eq!(app.toast.as_ref().map(|(text, _)| text.as_str()), (enabled && !single).then_some(tr().thumbnail_multi_toast));
                assert_eq!(app.saved_settings.thumbnail_strip, enabled, "toggle must save immediately");
                let output = toolbar_frame(&mut app, &ctx, size, &mut time, outside, vec![]);
                let tip = if enabled { tr().thumbnails_off } else { tr().thumbnails_on };
                assert_eq!(control_rect(&output, egui::accesskit::Role::Button, tip), button, "toggle must stay in place");
                let highlighted = output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                    if rect.rect == button && rect.fill == theme::palette(&ctx).accent.gamma_multiply(0.18)));
                assert_eq!(highlighted, enabled, "selected state must be visible");
                if !outside {
                    assert_eq!(app.thumbnail_ui.shown, enabled);
                }
            }
            assert_eq!(app.thumbnails.stats().workers_started, 0, "unloaded main image must not start background thumbnail work");
        }
    }

    #[cfg(windows)]
    #[test]
    fn thumbnail_setting_and_toolbar_share_state_across_contexts() {
        let main = egui::Context::default();
        main.enable_accesskit();
        let settings = egui::Context::default();
        settings.enable_accesskit();
        let mut app = app(&main, true, 20);
        app.open_settings(Some(super::super::settings_ui::Page::View));
        let settings_frame = |app: &mut App, events| {
            crate::ui::test_frame(&settings, RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(780.0, 900.0))), events, ..Default::default()
            }, |ui| { app.settings_window_ui(ui.ctx()); })
        };
        for _ in 0..4 { settings_frame(&mut app, vec![]); }
        let output = settings_frame(&mut app, vec![]);
        let checkbox = control_rect(&output, egui::accesskit::Role::CheckBox, tr().s_thumbnail_strip);
        settings_frame(&mut app, click(checkbox.center()));
        assert!(!app.settings.thumbnail_strip && !app.saved_settings.thumbnail_strip);
        app.close_settings();
        let size = vec2(1000.0, 700.0);
        let mut time = 0.0;
        for _ in 0..6 {
            toolbar_frame(&mut app, &main, size, &mut time, false, vec![Event::PointerMoved(pos2(500.0, 680.0))]);
        }
        let output = toolbar_frame(&mut app, &main, size, &mut time, false, vec![]);
        let button = control_rect(&output, egui::accesskit::Role::Button, tr().thumbnails_on);
        toolbar_frame(&mut app, &main, size, &mut time, false, click(button.center()));
        app.open_settings(Some(super::super::settings_ui::Page::View));
        let output = settings_frame(&mut app, vec![]);
        let checkbox = output.platform_output.accesskit_update.as_ref().unwrap().nodes.iter()
            .find(|(_, node)| node.role() == egui::accesskit::Role::CheckBox && node.label() == Some(tr().s_thumbnail_strip)).unwrap();
        assert_eq!(checkbox.1.toggled(), Some(egui::accesskit::Toggled::True));
    }

    #[test]
    fn disabling_thumbnails_from_settings_clears_the_retained_cache_immediately() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 2);
        let path = std::env::temp_dir().join(format!("liteview-toggle-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(20, 10, image::Rgba([20, 80, 180, 255])).save(&path).unwrap();
        app.thumbnails.set_allowed(true);
        let start = std::time::Instant::now();
        while app.thumbnails.stats().bytes == 0 {
            app.thumbnails.set_visible(std::slice::from_ref(&path), [96, 72], &ctx, true);
            app.thumbnails.poll(&ctx);
            assert!(start.elapsed() < Duration::from_secs(10), "thumbnail did not complete");
            std::thread::sleep(Duration::from_millis(2));
        }
        app.thumbnails.hide(&ctx);
        assert!(app.thumbnails.stats().bytes > 0, "hiding retains the cache");
        app.thumbnail_ui.shown = true;
        app.thumbnail_ui.pointer_captured = true;
        let before = app.settings.clone();
        app.settings.thumbnail_strip = false;
        app.apply_settings(&ctx, &before);
        assert_eq!(app.thumbnails.stats().bytes, 0);
        assert_eq!(app.thumbnails.stats().entries, 0);
        assert_eq!(app.thumbnails.stats().pending, 0);
        assert!(!app.thumbnail_ui.shown && !app.thumbnail_ui.pointer_captured);
        assert!(!app.saved_settings.thumbnail_strip);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn bottom_hover_only_shows_an_enabled_unblocked_folder_strip() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, false, 20);
        let mut time = 0.0;
        let at = pos2(500.0, 690.0);
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(at)]);
        assert!(!app.thumbnail_ui.shown);
        assert_eq!(app.thumbnails.stats().workers_started, 0);
        assert_eq!(app.thumbnails.stats().decoded, 0);
        app.settings.thumbnail_strip = true;
        frame(&mut app, &ctx, &mut time, vec![]);
        assert!(app.thumbnail_ui.shown);
        let canvas = app.canvas;
        let at = app.thumbnail_strip_rect().unwrap().center();
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(at)]);
        assert!(app.thumbnail_ui.shown && app.bar_shown);
        assert_eq!(app.canvas, canvas);
        app.settings_page = Some(Default::default());
        app.settings_window_failed = true;
        frame(&mut app, &ctx, &mut time, vec![]);
        assert!(!app.thumbnail_ui.shown);
        app.settings_page = None;
        app.cur.as_mut().unwrap().clipboard = true;
        frame(&mut app, &ctx, &mut time, vec![]);
        assert!(!app.thumbnail_ui.shown);
    }

    #[test]
    fn issue15_pinned_toolbar_keeps_thumbnails_visible_away_from_bottom() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        app.settings.toolbar_pinned = true;
        let mut time = 0.0;
        for _ in 0..8 {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos2(500.0, 300.0))]);
        }
        assert!(app.bar_shown);
        assert!(app.thumbnail_ui.shown);
        app.fullscreen = true;
        app.settings.hide_toolbar_fullscreen = true;
        frame(&mut app, &ctx, &mut time, vec![]);
        assert!(!app.bar_shown && !app.thumbnail_ui.shown);
        app.settings.hide_toolbar_fullscreen = false;
        frame(&mut app, &ctx, &mut time, vec![]);
        assert!(app.bar_shown && app.thumbnail_ui.shown);
    }

    #[test]
    fn issue15_canvas_click_does_not_flash_the_strip() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        app.settings.toolbar_pinned = true;
        let mut time = 0.0;
        for _ in 0..8 {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos2(500.0, 690.0))]);
        }
        assert!(app.thumbnail_ui.shown);
        app.thumbnail_ui.offset = 300.0;
        let pos = pos2(500.0, 300.0);
        for pressed in [true, false] {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos), Event::PointerButton {
                pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
            }]);
            assert!(app.thumbnail_ui.shown, "pressed={pressed}");
            assert_eq!(app.thumbnail_ui.offset, 300.0);
        }
    }

    #[test]
    fn toolbar_popup_keeps_the_strip_visible_and_blocks_click_through() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = app(&ctx, true, 20);
        app.settings.toolbar_pinned = true;
        let mut time = 0.0;
        let size = vec2(1000.0, 700.0);
        for _ in 0..8 { frame(&mut app, &ctx, &mut time, vec![]); }
        let toolbar = toolbar_frame(&mut app, &ctx, size, &mut time, false, vec![]);
        let zoom = control_rect(&toolbar, egui::accesskit::Role::Button, "100%");
        frame(&mut app, &ctx, &mut time, click(zoom.center()));
        for _ in 0..3 { frame(&mut app, &ctx, &mut time, vec![]); }
        assert!(ctx.any_popup_open() && app.thumbnail_ui.shown);
        let strip = app.thumbnail_strip_rect().unwrap();
        let at = pos2(strip.right() - 90.0, strip.center().y);
        frame(&mut app, &ctx, &mut time, click(at));
        assert!(!egui::Popup::is_any_open(&ctx));
        for _ in 0..3 { frame(&mut app, &ctx, &mut time, vec![]); }
        assert!(!ctx.any_popup_open());
        assert!(app.thumbnail_ui.shown);
        assert_eq!(app.folder.index, 0);
    }

    #[test]
    fn issue15_toast_stays_put_as_bottom_controls_appear() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        let mut time = 0.0;
        app.show_toast("test");
        let mut at = |y| {
            for _ in 0..6 {
                time += 0.04;
                let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0))), time: Some(time), events: vec![Event::PointerMoved(pos2(500.0, y))], ..Default::default() };
                crate::ui::test_frame(&ctx, input, |ui| {
                    app.canvas_ui(ui);
                    app.chrome(ui.ctx());
                    app.toast_ui(ui.ctx());
                });
            }
            ctx.memory(|m| m.area_rect(egui::Id::new("toast"))).unwrap()
        };
        assert_eq!(at(300.0), at(690.0));
    }

    #[test]
    fn issue15_repeated_right_clicks_reopen_the_menu() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        let mut time = 0.0;
        for x in [150.0, 720.0, 150.0, 720.0] {
            let pos = pos2(x, 120.0);
            frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(&mut app, &ctx, &mut time, vec![Event::PointerButton {
                    pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE,
                }]);
            }
            for _ in 0..3 { frame(&mut app, &ctx, &mut time, vec![]); }
            assert!(app.menu_open && ctx.any_popup_open(), "menu at x={x}");
            assert_eq!(app.menu_at, Some(pos - app.canvas.min));
        }
        frame(&mut app, &ctx, &mut time, click(pos2(50.0, 130.0)));
        frame(&mut app, &ctx, &mut time, vec![]);
        assert!(!app.menu_open && !ctx.any_popup_open());
    }

    #[test]
    fn thumbnail_wheel_direction_is_independent_of_main_navigation() {
        for reverse in [true, false] {
            let ctx = egui::Context::default();
            let mut app = app(&ctx, true, 100);
            app.settings.reverse_thumbnail_scroll = reverse;
            app.settings.reverse_navigation = !reverse;
            app.folder.index = 50;
            let mut time = 0.0;
            for _ in 0..5 {
                frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos2(500.0, 600.0))]);
            }
            let before = app.thumbnail_ui.offset;
            frame(&mut app, &ctx, &mut time, vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -3.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE,
            }]);
            for _ in 0..5 { frame(&mut app, &ctx, &mut time, vec![]); }
            assert!((app.thumbnail_ui.offset - before) * (if reverse { -1.0 } else { 1.0 }) > 0.0);
            assert_eq!(app.folder.index, 50);
        }
    }

    #[test]
    fn scrolling_and_middle_click_do_not_change_the_picture() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 100);
        let mut time = 0.0;
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos2(500.0, 690.0))]);
        let at = app.thumbnail_strip_rect().unwrap().center();
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(at)]);
        let zoom = app.view.zoom;
        let offset = app.thumbnail_ui.offset;
        frame(&mut app, &ctx, &mut time, vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -240.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE }]);
        for _ in 0..8 {
            frame(&mut app, &ctx, &mut time, vec![]);
        }
        assert!(app.thumbnail_ui.offset > offset);
        assert_eq!(app.view.zoom, zoom);
        assert_eq!(app.folder.index, 0);
        for pressed in [true, false] {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerButton { pos: at, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE }]);
        }
        assert_eq!(app.settings.wheel, WheelAction::Zoom);
    }

    #[test]
    fn clicking_a_thumbnail_uses_the_existing_navigation() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 3);
        let mut time = 0.0;
        for _ in 0..3 {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos2(500.0, 690.0))]);
        }
        let strip = app.thumbnail_strip_rect().unwrap();
        let at = pos2(strip.left() + 7.0 + ITEM_WIDTH * 1.5, strip.top() + 7.0 + CONTENT_HEIGHT / 2.0);
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        assert_eq!(app.folder.index, 1);
        assert_eq!(app.cur.as_ref().unwrap().path, app.folder.files[1]);
    }

    #[test]
    fn dragging_from_the_strip_does_not_pan_or_move_the_window() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 100);
        let mut time = 0.0;
        for _ in 0..3 {
            frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(pos2(500.0, 690.0))]);
        }
        let at = app.thumbnail_strip_rect().unwrap().center();
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(at)]);
        let offset = app.view.offset;
        frame(&mut app, &ctx, &mut time, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
        let away = at - vec2(180.0, 200.0);
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(away)]);
        assert!(app.thumbnail_ui.shown);
        assert!(!app.window_op);
        assert_eq!(app.view.offset, offset);
        frame(&mut app, &ctx, &mut time, vec![Event::PointerButton { pos: away, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        assert_eq!(app.folder.index, 0);
    }

    #[test]
    fn panning_from_the_canvas_keeps_moving_through_the_strip_region() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        app.shown = Some(super::super::Shown { width: 4000, height: 3000, has_alpha: false, translucent: false });
        app.settings.drag_inertia = false;
        let mut time = 0.0;
        let start = pos2(500.0, 300.0);
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(start)]);
        app.view.zoom = 1.0;
        app.view.fitted = false;
        frame(&mut app, &ctx, &mut time, vec![Event::PointerButton { pos: start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
        let middle = start + vec2(20.0, 40.0);
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(middle)]);
        assert_eq!(app.view.offset, middle - start);
        let inside = app.thumbnail_strip_rect().unwrap().center();
        frame(&mut app, &ctx, &mut time, vec![Event::PointerMoved(inside)]);
        assert_eq!(app.view.offset, inside - start, "an ongoing canvas pan must retain its pointer gesture");
        assert!(!app.thumbnail_ui.shown, "hover controls must not appear under an ongoing canvas drag");
        frame(&mut app, &ctx, &mut time, vec![Event::PointerButton { pos: inside, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        assert_eq!(app.folder.index, 0);
    }

    #[test]
    fn thumbnail_click_in_a_short_window_is_not_covered_by_edge_navigation() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        app.folder.index = 3;
        app.cur.as_mut().unwrap().path = app.folder.files[3].clone();
        let mut time = 0.0;
        let mut frame = |app: &mut App, events| {
            time += 0.05;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(520.0, 300.0))), time: Some(time), events, ..Default::default() };
            crate::ui::test_frame(&ctx, input, |ui| {
                app.canvas_ui(ui);
                app.chrome(ui.ctx());
                app.flip_tick(ui.ctx());
            });
        };
        // At this height the existing left arrow's center falls inside thumbnail 1.
        let at = pos2(36.0, 150.0);
        for _ in 0..8 {
            frame(&mut app, vec![Event::PointerMoved(at)]);
        }
        assert!(app.thumbnail_ui.shown);
        assert!(app.thumbnail_strip_rect().unwrap().contains(at));
        for pressed in [true, false] {
            frame(&mut app, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        assert_eq!(app.folder.index, 1, "the thumbnail should receive the click, not the previous-image arrow");
    }

    #[test]
    fn narrow_borderless_strip_stays_inside_the_main_canvas() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx, true, 20);
        app.settings.window.borderless = true;
        app.canvas = Rect::from_min_size(pos2(10.0, 20.0), vec2(180.0, 120.0));
        let strip = app.thumbnail_strip_rect().unwrap();
        assert!(app.canvas.contains_rect(strip));
        assert_eq!(strip.width(), 164.0);
        assert!(strip.height() <= STRIP_HEIGHT);
    }

    #[test]
    fn layout_cost_is_bounded_by_the_viewport() {
        for count in [100, 1_000, 10_000] {
            let viewport = Rect::from_min_size(pos2(1040.0, 0.0), vec2(MAX_WIDTH, CONTENT_HEIGHT));
            let indices = visible_indices(viewport, count);
            assert_eq!(indices.start, 10);
            assert!(indices.len() <= 10);
        }
    }
}
