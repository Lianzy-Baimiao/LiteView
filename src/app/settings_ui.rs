//! 设置窗口：左侧分类、右侧内容，修改立即生效（没有「应用」按钮）。Ctrl+, 或右键菜单打开。

use egui::{RichText, Ui};

use super::App;
use crate::i18n::{fill, tr};
use crate::settings::{Background, DoubleClick, FitMode, FrameCap, Language, RedactEffect, RedactMode, Settings, SortKey, ThemeMode, WheelAction};
use crate::ui::{theme, widgets};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Page {
    #[default]
    General,
    View,
    Anim,
    Edit,
    Assoc,
    Keys,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ColorTarget {
    Background,
    Accent,
    Redact,
}

/// 一行：左边说明，右边控件
fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    row_with_label_width(ui, label, 170.0, add);
}

fn row_with_label_width(ui: &mut Ui, label: &str, label_width: f32, add: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(label_width, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(label_width);
            ui.label(RichText::new(label).color(p.text));
        });
        add(ui);
    });
    ui.add_space(4.0);
}

/// 排序：「跟随资源管理器」（只有 Windows）放在最前；选了它就不看「降序」，换成一行说明
fn sort_rows(ui: &mut Ui, s: &mut Settings) {
    let t = tr();
    let explorer = cfg!(windows);
    // None = 跟随资源管理器
    let mut choice = if explorer && s.sort_explorer { None } else { Some(s.sort) };
    let mut items = Vec::with_capacity(5);
    if explorer {
        items.push((None, t.s_sort_explorer));
    }
    items.extend([(Some(SortKey::Name), t.s_sort_name), (Some(SortKey::Modified), t.s_sort_time), (Some(SortKey::Size), t.s_sort_size), (Some(SortKey::Type), t.s_sort_type)]);
    row(ui, t.s_sort, |ui| choose(ui, &mut choice, &items));
    match choice {
        None => {
            s.sort_explorer = true;
            // 和「省电模式」的说明一样：整页宽、自动换行
            let key = s.shortcuts.view(crate::shortcuts::Action::RefreshFolder);
            let mut hint = t.s_sort_explorer_hint.to_owned();
            if !key.is_empty() {
                hint.push(' ');
                hint.push_str(&fill(t.s_sort_refresh, &[&key]));
            }
            ui.label(RichText::new(hint).size(12.0).color(theme::palette(ui.ctx()).text_weak));
            ui.add_space(6.0);
        }
        Some(key) => {
            s.sort_explorer = false;
            s.sort = key;
            row(ui, "", |ui| {
                widgets::checkbox(ui, &mut s.sort_desc, t.s_sort_desc);
            });
        }
    }
}

/// 分段按钮选枚举值
pub(super) fn choose<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) {
    let names: Vec<&str> = items.iter().map(|(_, n)| *n).collect();
    let cur = items.iter().position(|(v, _)| v == value).unwrap_or(0);
    if let Some(i) = widgets::segmented(ui, &names, cur) {
        *value = items[i].0;
    }
}

fn number(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<f32>) {
    let mut v = *value as f32;
    widgets::slider(ui, &mut v, range, 200.0);
    *value = v as u32;
    ui.label(RichText::new(value.to_string()).size(13.0));
}

pub(super) fn choose_redact_effect(ui: &mut Ui, effect: &mut RedactEffect) {
    let t = tr();
    choose(ui, effect, &[
        (RedactEffect::Mosaic, t.p_mosaic),
        (RedactEffect::Blur, t.p_blur),
        (RedactEffect::Smear, t.p_smear),
        (RedactEffect::Solid, t.p_solid),
    ]);
}

pub(super) fn follow_primary(ui: &mut Ui, settings: &mut Settings) {
    let mut follow = settings.redact_override.is_none();
    if widgets::checkbox(ui, &mut follow, tr().p_follow_primary).changed() {
        settings.redact_override = (!follow).then(|| settings.redact_rgb());
    }
}

pub(super) fn color_swatch(ui: &mut Ui, rgb: [u8; 3], label: &str) -> egui::Response {
    let [red, green, blue] = rgb;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, 26.0), egui::Sense::click());
    let palette = theme::palette(ui.ctx());
    ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(red, green, blue));
    ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, if response.hovered() || response.has_focus() { palette.accent } else { palette.divider }), egui::StrokeKind::Inside);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, ui.is_enabled(), label));
    response.on_hover_text(label)
}

fn background_rows(ui: &mut Ui, settings: &mut Settings, automatic: u8, capability: super::frameless::SeeThrough) -> bool {
    let text = tr();
    let mut pick = false;
    let visible = ui.available_rect_before_wrap().intersect(ui.clip_rect()).width().max(1.0);
    let label_width = if visible < 420.0 { 112.0 } else { 170.0 };
    let choices = [(Background::Theme, text.s_bg_theme), (Background::Black, text.s_bg_black), (Background::White, text.s_bg_white),
        (Background::Checker, text.s_bg_checker), (Background::Custom, text.s_bg_custom)];
    row_with_label_width(ui, text.s_background, label_width, |ui| {
        if visible - label_width - ui.spacing().item_spacing.x >= 360.0 {
            choose(ui, &mut settings.background, &choices);
        } else {
            let selected = choices.iter().find(|(mode, _)| *mode == settings.background).map_or(text.s_bg_theme, |(_, label)| *label);
            egui::ComboBox::from_id_salt("view-background").selected_text(selected).show_ui(ui, |ui| {
                for (mode, label) in choices {
                    ui.selectable_value(&mut settings.background, mode, label);
                }
            });
        }
    });
    if settings.background == Background::Custom {
        row_with_label_width(ui, text.custom_color, label_width, |ui| {
            let swatch = color_swatch(ui, settings.background_rgb, text.custom_color);
            let [red, green, blue] = settings.background_rgb;
            let label = ui.monospace(format!("#{red:02X}{green:02X}{blue:02X}"));
            pick = swatch.labelled_by(label.id).clicked();
        });
        if super::frameless::SUPPORTED {
            row_with_label_width(ui, text.s_margin_opacity, label_width, |ui| {
                let initial = settings.background_opacity.unwrap_or(automatic);
                let mut value = f32::from(initial);
                let button_width = |label: &str, style: &egui::TextStyle| {
                    let galley = ui.painter().layout_no_wrap(label.to_owned(), style.resolve(ui.style()), egui::Color32::WHITE);
                    (galley.size().x + 2.0 * ui.spacing().button_padding.x).ceil().max(ui.spacing().interact_size.x)
                };
                let percent_width = button_width("100%", &ui.style().drag_value_text_style);
                let auto_width = button_width(text.s_opacity_auto, &egui::TextStyle::Button);
                let available = ui.available_rect_before_wrap().intersect(ui.clip_rect()).width();
                let width = (available - percent_width - auto_width - 3.0 * ui.spacing().item_spacing.x).clamp(48.0, 180.0);
                let slider = widgets::slider(ui, &mut value, 0.0..=100.0, width);
                let mut percent = value as u8;
                if slider.has_focus() {
                    ui.input_mut(|input| {
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) { percent = percent.saturating_sub(1); }
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) { percent = percent.saturating_add(1).min(100); }
                    });
                }
                slider.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(percent), text.s_margin_opacity));
                let number = ui.add_sized([percent_width, ui.spacing().interact_size.y], egui::DragValue::new(&mut percent).range(0..=100).suffix("%"));
                if percent != initial || slider.clicked() || number.changed() {
                    settings.background_opacity = Some(percent);
                }
                if ui.add_enabled(settings.background_opacity.is_some(), egui::Button::new(text.s_opacity_auto)).on_hover_text(text.s_opacity_auto_tip).clicked() {
                    settings.background_opacity = None;
                }
            });
            let hint = match capability {
                super::frameless::SeeThrough::Restart if settings.background_opacity.is_some_and(|percent| percent < 100) => text.s_opacity_restart,
                super::frameless::SeeThrough::No => text.s_opacity_unavailable,
                _ => text.s_opacity_hint,
            };
            ui.scope(|ui| {
                ui.set_width(visible);
                ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(theme::palette(ui.ctx()).text_weak)).wrap());
            });
            ui.add_space(6.0);
        }
    }
    pick
}

#[cfg(windows)]
fn assoc_page(ui: &mut Ui, s: &mut Settings) -> Option<String> {
    super::assoc_ui::show(ui, s)
}

#[cfg(not(windows))]
fn assoc_page(ui: &mut Ui, _s: &mut Settings) -> Option<String> {
    ui.label(RichText::new(tr().a_windows_only).color(theme::palette(ui.ctx()).text_weak));
    None
}

impl App {
    /// 设置画在图片窗口里（其它系统；Windows 上单独的设置窗口建不起来时）
    pub(crate) fn settings_ui(&mut self, ctx: &egui::Context) {
        if !self.settings_modal() {
            return;
        }
        if !self.overlay_ready(ctx, super::frameless::Need::Centered(super::frameless::SETTINGS_ROOM)) {
            ctx.request_repaint();
            return;
        }
        let Some(mut page) = self.settings_page else { return };
        let before = self.settings.clone();
        let picking = self.settings_color.is_some() || self.shortcut_ui.recording();
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(0)).corner_radius(egui::CornerRadius::same(8));
        // 窗口小时设置窗口跟着缩小（右边内容可滚动）
        let screen = ctx.content_rect().size();
        let (w, h) = ((screen.x - 24.0).clamp(480.0, 780.0), (screen.y - 24.0).clamp(300.0, 460.0));
        let modal = self.modal(egui::Id::new("settings"), ctx).frame(frame).show(ctx, |ui| self.settings_body(ui, &mut page, w, h));
        self.settings_page = Some(page);
        if !picking && self.settings_color.is_none() && modal.should_close() && !ctx.any_popup_open() {
            self.close_settings();
        }
        if self.settings != before {
            self.apply_settings(ctx, &before);
        }
    }

    /// 单独的设置窗口里画什么（窗口循环在它自己的 egui 里调；`win` 是这个窗口的）。返回 true = 要关掉（按了 Esc）
    #[cfg(windows)]
    pub(crate) fn settings_window_ui(&mut self, win: &egui::Context) -> bool {
        let Some(mut page) = self.settings_page else { return true };
        let before = self.settings.clone();
        let picking = self.settings_color.is_some() || self.shortcut_ui.recording();
        let size = win.content_rect().size();
        egui::Area::new(egui::Id::new("settings-window")).fixed_pos(egui::Pos2::ZERO).show(win, |ui| self.settings_body(ui, &mut page, size.x, size.y));
        self.settings_page = Some(page);
        if self.settings != before {
            // 主题、强调色、背景……都是给图片窗口的；设置窗口自己的主题由窗口循环跟着图片窗口换
            let main = self.ctx.clone();
            self.apply_settings(&main, &before);
            main.request_repaint();
        }
        !picking && self.settings_color.is_none() && win.input(|i| i.key_pressed(egui::Key::Escape)) && !win.any_popup_open() && !win.egui_wants_keyboard_input()
    }

    /// 关掉设置：存一次
    pub(crate) fn close_settings(&mut self) {
        self.settings_color = None;
        self.shortcut_ui.cancel();
        self.settings_page = None;
        self.save_settings();
    }

    /// 左边分类、右边内容（可滚动），w × h 点
    fn settings_body(&mut self, ui: &mut Ui, page: &mut Page, w: f32, h: f32) {
        let recording = self.shortcut_ui.recording();
        if *page == Page::Keys {
            self.shortcut_ui.capture(ui.ctx(), &mut self.settings.shortcuts);
        } else {
            self.shortcut_ui.cancel();
        }
        ui.scope(|ui| {
            // 录入鼠标左键时，不能同时点击下方的重置、换页或另一个快捷键。
            if self.settings_color.is_some() {
                ui.disable();
            } else if recording && ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released()) {
                let opacity = ui.opacity();
                ui.disable();
                ui.set_opacity(opacity);
            }
            self.settings_columns(ui, page, w, h);
        });
        self.settings_color_dialog(ui.ctx());
    }

    fn settings_color_dialog(&mut self, ctx: &egui::Context) {
        let Some(target) = self.settings_color else { return };
        let text = tr();
        let mut cover = self.settings.redact_rgb();
        let (title, rgb) = match target {
            ColorTarget::Background => (text.custom_color, &mut self.settings.background_rgb),
            ColorTarget::Redact => (text.p_redact_color, &mut cover),
            ColorTarget::Accent => {
                let Some(accent) = self.settings.accent.as_mut() else { self.settings_color = None; return };
                (text.s_accent, accent)
            }
        };
        let side = (ctx.content_rect().height() - 232.0).clamp(72.0, 240.0);
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(12));
        let modal = egui::Modal::new(egui::Id::new("settings-color-picker")).frame(frame).backdrop_color(egui::Color32::from_black_alpha(40)).show(ctx, |ui| {
            ui.set_width(side.max(240.0));
            ui.spacing_mut().slider_width = side;
            ui.label(RichText::new(title).size(16.0));
            let [red, green, blue] = *rgb;
            let mut color = egui::Color32::from_rgb(red, green, blue);
            if egui::color_picker::color_picker_color32(ui, &mut color, egui::color_picker::Alpha::Opaque) {
                *rgb = [color.r(), color.g(), color.b()];
            }
            ui.separator();
            ui.horizontal(|ui| {
                let [red, green, blue] = *rgb;
                ui.monospace(format!("#{red:02X}{green:02X}{blue:02X}"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| widgets::accent_button(ui, text.done, false).clicked()).inner
            }).inner
        });
        if target == ColorTarget::Redact && cover != self.settings.redact_rgb() {
            self.settings.redact_override = Some(cover);
        }
        if modal.inner || modal.should_close() {
            self.settings_color = None;
        }
    }

    fn settings_columns(&mut self, ui: &mut Ui, page: &mut Page, w: f32, h: f32) {
        let p = theme::palette(ui.ctx());
        let (nav, inner) = (if w < 620.0 { 120.0 } else { 150.0 }, h - 20.0);
        ui.set_width(w);
        ui.set_height(h);
        ui.horizontal_top(|ui| {
            egui::Frame::new().fill(p.canvas).inner_margin(egui::Margin::same(10)).show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(nav);
                ui.set_min_height(inner);
                ui.spacing_mut().item_spacing.y = 2.0;
                let t = tr();
                for (pg, name) in [
                    (Page::General, t.s_general),
                    (Page::View, t.s_view),
                    (Page::Anim, t.s_anim),
                    (Page::Edit, t.s_edit),
                    (Page::Assoc, t.s_assoc),
                    (Page::Keys, t.s_keys),
                    (Page::About, t.s_about),
                ] {
                    let on = *page == pg;
                    let b = egui::Button::new(RichText::new(name).color(if on { p.text } else { p.text_weak }))
                        .fill(if on { p.hover } else { egui::Color32::TRANSPARENT })
                        .min_size(egui::vec2(nav, 32.0));
                    if ui.add(b).clicked() {
                        self.shortcut_ui.cancel();
                        *page = pg;
                    }
                }
            }));
            egui::Frame::new().inner_margin(egui::Margin::same(20)).show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(w - nav - 20.0 - 40.0);
                egui::ScrollArea::both().max_height(h - 40.0).show(ui, |ui| self.settings_page_ui(ui, *page));
            }));
        });
    }

    fn settings_page_ui(&mut self, ui: &mut Ui, page: Page) {
        let t = tr();
        let mut toast = None;
        let automatic = if self.see_through_avail == super::frameless::SeeThrough::Yes && self.floating_frameless(&self.ctx) && self.shown.is_some_and(|shown| shown.translucent) { 0 } else { 100 };
        let s = &mut self.settings;
        ui.label(RichText::new(match page {
            Page::General => t.s_general,
            Page::View => t.s_view,
            Page::Anim => t.s_anim,
            Page::Edit => t.s_edit,
            Page::Assoc => t.s_assoc,
            Page::Keys => t.s_keys,
            Page::About => t.s_about,
        }).size(20.0));
        ui.add_space(14.0);
        match page {
            Page::General => {
                row(ui, t.s_language, |ui| choose(ui, &mut s.language, &[(Language::Auto, t.s_follow_system), (Language::ZhCn, "简体中文"), (Language::En, "English")]));
                row(ui, t.s_theme, |ui| choose(ui, &mut s.theme, &[(ThemeMode::System, t.s_follow_system), (ThemeMode::Light, t.s_light), (ThemeMode::Dark, t.s_dark)]));
                row(ui, t.s_accent, |ui| {
                    let mut custom = s.accent.is_some();
                    choose(ui, &mut custom, &[(false, t.s_follow_system), (true, t.s_custom)]);
                    if custom != s.accent.is_some() {
                        s.accent = custom.then(|| crate::platform::system_accent().unwrap_or([0x0A, 0x6C, 0xFF]));
                    }
                    if let Some(accent) = s.accent && color_swatch(ui, accent, t.s_accent).clicked() {
                        self.settings_color = Some(ColorTarget::Accent);
                    }
                });
                row(ui, t.s_frame_cap, |ui| {
                    choose(ui, &mut s.frame_cap, &[(FrameCap::Auto, t.s_frame_cap_auto), (FrameCap::Hz60, t.s_frame_cap_60), (FrameCap::Unlimited, t.s_frame_cap_off)])
                });
                ui.label(RichText::new(t.s_frame_cap_hint).size(12.0).color(theme::palette(ui.ctx()).text_weak));
                ui.add_space(6.0);
                widgets::checkbox(ui, &mut s.confirm_delete, t.s_confirm_delete);
                widgets::checkbox(ui, &mut s.wrap_around, t.s_wrap);
                let mut multi = !s.single_instance;
                widgets::checkbox(ui, &mut multi, t.s_multi_window);
                s.single_instance = !multi;
                ui.label(RichText::new(t.s_multi_window_hint).size(12.0).color(theme::palette(ui.ctx()).text_weak));
                thumbnail_performance_hint(ui, s);
            }
            Page::View => {
                row(ui, t.s_fit, |ui| choose(ui, &mut s.fit_mode, &[(FitMode::Fit, t.s_fit_fit), (FitMode::Actual, t.s_fit_actual), (FitMode::FitWidth, t.s_fit_width)]));
                row(ui, t.s_double, |ui| {
                    choose(ui, &mut s.double_click, &[(DoubleClick::ToggleFit, t.s_double_fit), (DoubleClick::Fullscreen, t.s_double_full), (DoubleClick::Close, t.s_double_close)])
                });
                if background_rows(ui, s, automatic, self.see_through_avail) {
                    self.settings_color = Some(ColorTarget::Background);
                }
                row(ui, t.s_wheel, |ui| choose(ui, &mut s.wheel, &[(WheelAction::Zoom, t.s_wheel_zoom), (WheelAction::Navigate, t.s_wheel_nav)]));
                let switch = s.shortcuts.view(crate::shortcuts::Action::ToggleWheel);
                ui.label(RichText::new(crate::i18n::fill(t.s_wheel_hint, &[&switch])).size(12.0).color(theme::palette(ui.ctx()).text_weak));
                widgets::checkbox(ui, &mut s.reverse_zoom, t.s_reverse_zoom);
                widgets::checkbox(ui, &mut s.reverse_navigation, t.s_reverse_navigation);
                widgets::checkbox(ui, &mut s.reverse_thumbnail_scroll, t.s_reverse_thumbnail_scroll);
                row(ui, t.s_flip_interval, |ui| number(ui, &mut s.flip_interval_ms, 100.0..=2000.0));
                sort_rows(ui, s);
                row(ui, t.s_preload, |ui| number(ui, &mut s.preload, 0.0..=3.0));
                row(ui, t.s_cache, |ui| number(ui, &mut s.cache_mb, 128.0..=4096.0));
                widgets::checkbox(ui, &mut s.toolbar_pinned, t.s_toolbar_pinned);
                if s.toolbar_pinned {
                    widgets::checkbox(ui, &mut s.hide_toolbar_fullscreen, t.s_hide_toolbar_fullscreen);
                }
                widgets::checkbox(ui, &mut s.thumbnail_strip, t.s_thumbnail_strip);
                ui.label(RichText::new(t.s_thumbnail_strip_hint).size(12.0).color(theme::palette(ui.ctx()).text_weak));
                thumbnail_performance_hint(ui, s);
                ui.add_space(6.0);
                row(ui, t.s_nearest, |ui| number(ui, &mut s.nearest_above, 100.0..=1600.0));
                widgets::checkbox(ui, &mut s.smooth_zoom, t.s_smooth);
                widgets::checkbox(ui, &mut s.drag_inertia, t.s_inertia);
                widgets::checkbox(ui, &mut s.fit_window, t.s_fit_window);
            }
            Page::Anim => {
                widgets::checkbox(ui, &mut s.anim_autoplay, t.s_autoplay);
                widgets::checkbox(ui, &mut s.anim_always_loop, t.s_always_loop);
                ui.add_space(6.0);
                row(ui, t.speed, |ui| {
                    let names: Vec<String> = crate::viewer::playback::SPEEDS.iter().map(|v| format!("{v}×")).collect();
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    let cur = crate::viewer::playback::SPEEDS.iter().position(|v| (*v - s.anim_speed).abs() < 1e-3).unwrap_or(2);
                    if let Some(i) = widgets::segmented(ui, &refs, cur) {
                        s.anim_speed = crate::viewer::playback::SPEEDS[i];
                    }
                });
                row(ui, t.s_anim_cache, |ui| number(ui, &mut s.anim_cache_mb, 64.0..=2048.0));
            }
            Page::Edit => {
                widgets::checkbox(ui, &mut s.confirm_overwrite, t.s_confirm_overwrite);
                widgets::checkbox(ui, &mut s.keep_metadata, t.s_keep_meta);
                ui.add_space(6.0);
                let mut q = u32::from(s.jpeg_quality);
                row(ui, t.s_jpeg_quality, |ui| number(ui, &mut q, 1.0..=100.0));
                s.jpeg_quality = q as u8;
                widgets::checkbox(ui, &mut s.webp_lossless, t.webp_lossless);
                if !s.webp_lossless {
                    let mut q = u32::from(s.webp_quality);
                    row(ui, t.webp_quality, |ui| number(ui, &mut q, 1.0..=100.0));
                    s.webp_quality = q as u8;
                }
                row(ui, t.s_undo_steps, |ui| number(ui, &mut s.undo_steps, 50.0..=500.0));
                row(ui, t.s_undo_mb, |ui| number(ui, &mut s.undo_mb, 128.0..=4096.0));
                row(ui, t.s_redact_default, |ui| {
                    choose(ui, &mut s.redact_mode, &[(RedactMode::Brush, t.p_brush), (RedactMode::Rect, t.p_rect)]);
                });
                row(ui, t.s_redact_effect, |ui| choose_redact_effect(ui, &mut s.redact_effect));
                if s.redact_effect == RedactEffect::Solid {
                    row(ui, t.p_redact_color, |ui| {
                        if color_swatch(ui, s.redact_rgb(), t.p_redact_color).clicked() {
                            self.settings_color = Some(ColorTarget::Redact);
                        }
                        follow_primary(ui, s);
                    });
                }
            }
            Page::Assoc => {
                if let Some(m) = assoc_page(ui, s) {
                    toast = Some(m);
                }
            }
            Page::Keys => self.shortcut_ui.show(ui, &mut s.shortcuts),
            Page::About => {
                let p = theme::palette(ui.ctx());
                ui.label(RichText::new(format!("{}  {}", t.app_name, fill(t.s_version, &[&env!("CARGO_PKG_VERSION")]))).size(16.0));
                ui.add_space(6.0);
                ui.label(RichText::new(t.s_license).color(p.text_weak));
                // 反馈问题时能直接截图：用的哪个显卡接口、跳过了哪些、上次崩在哪里
                let gpu = crate::startup::info();
                if !gpu.backend.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(fill(t.s_gpu, &[&gpu.backend])).color(p.text_weak));
                }
                if !gpu.failed.is_empty() {
                    ui.label(RichText::new(fill(t.s_gpu_skipped, &[&gpu.failed.join(", ")])).color(p.text_weak));
                }
                if let Some(problem) = &gpu.last_failure {
                    ui.label(RichText::new(fill(t.s_last_problem, &[problem])).color(p.text_weak));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if widgets::plain_button(ui, t.s_homepage).clicked() {
                        crate::platform::open_url(env!("CARGO_PKG_REPOSITORY"));
                    }
                    if widgets::plain_button(ui, t.s_open_config).clicked() {
                        let dir = crate::settings::config_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        crate::platform::open_url(&dir.to_string_lossy());
                    }
                });
            }
        }
        self.settings_toast(toast);
    }

    fn settings_toast(&mut self, toast: Option<String>) {
        if let Some(m) = toast {
            self.show_toast(m);
        }
    }

    /// 让改过的设置立即生效
    pub(crate) fn apply_settings(&mut self, ctx: &egui::Context, before: &Settings) {
        let s = &self.settings;
        if s.wheel != before.wheel || s.reverse_navigation != before.reverse_navigation {
            self.wheel_acc = 0.0;
        }
        if s.theme != before.theme {
            ctx.set_theme(match s.theme {
                ThemeMode::System => egui::ThemePreference::System,
                ThemeMode::Light => egui::ThemePreference::Light,
                ThemeMode::Dark => egui::ThemePreference::Dark,
            });
        }
        if s.language != before.language {
            crate::i18n::set_language(s.language);
            self.title.clear();
            self.info = None;
        }
        if s.accent != before.accent {
            theme::set_accent(s.accent.or_else(crate::platform::system_accent));
            theme::install(ctx);
        }
        if s.cache_mb != before.cache_mb {
            self.loader.set_budget(s.cache_mb as usize * 1048576);
        }
        if s.anim_cache_mb != before.anim_cache_mb {
            self.loader.set_options(super::decode_options(s));
        }
        let order = s.order();
        if order != before.order() && (self.folder.scanning() || self.folder.len() > 1) {
            // 扫描中要替换旧任务，否则它返回时会覆盖新排序。文件列表齐全时可就地重排。
            if order.explorer || self.folder.scanning() {
                self.folder.rescan(order, Some(ctx.clone()));
            } else {
                self.folder.resort(order);
            }
        }
        if s.preload != before.preload || s.cache_mb != before.cache_mb || (order != before.order() && !order.explorer) {
            self.loader.preload(&self.folder.neighbors(s.preload as usize));
        }
        if self.settings.thumbnail_strip != before.thumbnail_strip {
            self.set_thumbnail_strip(self.settings.thumbnail_strip);
        }
        if self.settings.single_instance != before.single_instance {
            // 之后打开的图片是新进程按文件里的设置决定开不开新窗口：马上存，不等关掉设置
            self.save_settings();
            // 换回单窗口：没有别的窗口在接收，就由这个窗口接收
            if self.settings.single_instance {
                self.serve_others(ctx, true);
            }
            self.update_thumbnail_performance_toast();
        }
    }
}

fn thumbnail_performance_hint(ui: &mut Ui, settings: &Settings) {
    if !settings.single_instance && settings.thumbnail_strip {
        ui.label(RichText::new(tr().s_thumbnail_multi_hint).size(12.0).color(ui.visuals().warn_fg_color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput, Rect, accesskit::Role, pos2, vec2};

    #[test]
    fn recording_left_click_over_reset_only_changes_the_selected_shortcut() {
        use crate::shortcuts::{Action, Mode};
        use egui::{Modifiers, PointerButton};

        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let loader = crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20);
        let mut app = App::new(settings, loader, Default::default(), &ctx);
        let mut page = Page::Keys;
        let mut frame = |app: &mut App, events| {
            let size = vec2(780.0, 460.0);
            let input = RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
            crate::ui::test_frame(&ctx, input, |ui| app.settings_body(ui, &mut page, size.x, size.y))
        };
        for _ in 0..4 { frame(&mut app, vec![]); }
        let mut click = |app: &mut App, label: &str| {
            let output = frame(app, vec![]);
            let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
                _ => None,
            }).unwrap_or_else(|| panic!("missing button {label}"));
            frame(app, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(app, vec![Event::PointerButton { pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE }]);
            }
        };
        click(&mut app, tr().mouse_middle);
        assert!(app.shortcut_ui.recording());
        click(&mut app, tr().keys_reset_all);
        assert!(!app.shortcut_ui.recording());
        assert_eq!(app.settings.shortcuts.mouse_binding(Mode::View, PointerButton::Primary, Modifiers::NONE), Some(Action::ToggleWheel));
        click(&mut app, tr().keys_reset_all);
        assert_eq!(app.settings.shortcuts, Default::default());
    }

    #[test]
    fn changing_order_while_scanning_replaces_the_pending_result() {
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let settings = Settings { preload: 0, sort_explorer: false, ask_default_app: false, ..Default::default() };
        let loader = crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20);
        let mut app = App::new(settings, loader, Default::default(), &ctx);
        let dir = std::env::temp_dir().join(format!("liteview-order-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let files = [dir.join("1.png"), dir.join("2.png")];
        for file in &files {
            std::fs::write(file, []).unwrap();
        }
        app.folder = crate::viewer::folder::Folder::open(&files[0], app.settings.order(), None);
        app.view.xf.rotate(true);
        let before = app.settings.clone();
        app.settings.sort_desc = true;
        app.apply_settings(&ctx, &before);
        let deadline = Instant::now() + Duration::from_secs(3);
        while app.folder.scanning() {
            assert!(Instant::now() < deadline);
            app.poll_loader(&ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.folder.files, [files[1].clone(), files[0].clone()]);
        assert_eq!(app.folder.index, 1);
        assert_eq!(app.view.xf.rotation, 1);
        for file in files {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn changing_preload_updates_the_current_folder_immediately() {
        let ctx = egui::Context::default();
        let settings = Settings { preload: 0, ask_default_app: false, ..Default::default() };
        let loader = crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20);
        let mut app = App::new(settings, loader, Default::default(), &ctx);
        app.folder.files = vec!["a.jpg".into(), "b.jpg".into()];
        for preload in [1, 0] {
            let before = app.settings.clone();
            app.settings.preload = preload;
            app.apply_settings(&ctx, &before);
            assert_eq!(app.loader.background_idle(), preload == 0);
        }
    }

    #[test]
    fn thumbnail_performance_hint_tracks_both_options_on_both_settings_pages() {
        for page in [Page::General, Page::View] {
            let ctx = egui::Context::default();
            let settings = Settings { ask_default_app: false, ..Default::default() };
            let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
            // This UI-only test must not claim the process-wide instance marker, which lives until exit.
            // The app integration test separately verifies claiming it and receiving the next image.
            app.serving = true;
            // Both enable orders, disabling either option, and an unrelated edit while both remain enabled.
            for (single, thumbnails) in [(true, false), (false, false), (false, true), (false, true), (true, true), (false, true), (false, false)] {
                let before = app.settings.clone();
                let previous_toast = app.toast.clone();
                app.settings.single_instance = single;
                app.settings.thumbnail_strip = thumbnails;
                app.settings.preload = (app.settings.preload + 1) % 4;
                app.apply_settings(&ctx, &before);
                assert_eq!(app.toast.as_ref().map(|(text, _)| text.as_str()), (!single && thumbnails).then_some(tr().thumbnail_multi_toast));
                if single == before.single_instance && thumbnails == before.thumbnail_strip {
                    assert_eq!(app.toast, previous_toast, "unrelated edits must not repeat the reminder");
                }
                let render = |app: &mut App| crate::ui::test_frame(&ctx, RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(780.0, 1200.0))), ..Default::default()
                }, |ui| app.settings_page_ui(ui, page));
                render(&mut app);
                let output = render(&mut app);
                let shown = output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == tr().s_thumbnail_multi_hint));
                assert_eq!(shown, !single && thumbnails, "{page:?}, single={single}, thumbnails={thumbnails}");
            }
            app.show_toast(tr().copied);
            app.set_thumbnail_strip(false);
            assert_eq!(app.toast.as_ref().map(|(text, _)| text.as_str()), Some(tr().copied), "preserve unrelated reminders");
        }
    }

    fn settings_drag(open_picker: bool) -> (Option<f32>, Option<f32>) {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let settings = Settings { background: Background::Custom, ask_default_app: false, single_instance: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let mut page = Page::View;
        let mut time = 0.0;
        let mut frame = |events| {
            time += 0.05;
            let size = vec2(780.0, 360.0);
            let input = RawInput { events, time: Some(time), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
            crate::ui::test_frame(&ctx, input, |ui| app.settings_body(ui, &mut page, size.x, size.y))
        };
        let button = |pos, pressed| Event::PointerButton { pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE };
        let label_y = |out: &egui::FullOutput| out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == tr().s_background => Some(text.pos.y),
            _ => None,
        });
        for _ in 0..5 { frame(vec![]); }
        let before = frame(vec![]);
        let bounds = |role| before.platform_output.accesskit_update.as_ref().unwrap().nodes.iter()
            .filter(|(_, node)| node.role() == role).filter_map(|(_, node)| node.bounds())
            .find(|rect| role != Role::ScrollBar || rect.y1 - rect.y0 > rect.x1 - rect.x0).unwrap();
        let swatch = bounds(Role::ColorWell);
        let bar = bounds(Role::ScrollBar);
        if open_picker {
            let center = pos2(((swatch.x0 + swatch.x1) / 2.0) as f32, ((swatch.y0 + swatch.y1) / 2.0) as f32);
            frame(vec![Event::PointerMoved(center), button(center, true)]);
            frame(vec![button(center, false)]);
            frame(vec![]);
        }
        let start = pos2(((bar.x0 + bar.x1) / 2.0) as f32, bar.y0 as f32 + 25.0);
        let end = start + vec2(0.0, 85.0);
        frame(vec![Event::PointerMoved(start)]);
        frame(vec![button(start, true)]);
        frame(vec![Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        (label_y(&before), label_y(&frame(vec![])))
    }

    #[test]
    fn dragging_the_settings_scrollbar_only_moves_the_page_without_the_color_picker() {
        let (before, after) = settings_drag(false);
        assert!(before.is_some());
        assert_ne!(before, after, "the control drag must really scroll");
        let (before, after) = settings_drag(true);
        assert_eq!(before, after, "dragging the scrollbar behind the picker moved the page");
    }

    #[test]
    #[cfg(windows)]
    fn opacity_track_and_auto_button_fit_and_accept_clicks_in_a_narrow_window() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        theme::install(&ctx);
        let settings = Settings { background: Background::Custom, ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(520.0, 360.0));
        let frame = |app: &mut App, events| {
            crate::ui::test_frame(&ctx, RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| app.settings_body(ui, &mut Page::View, screen.width(), screen.height()))
        };
        for _ in 0..4 { frame(&mut app, vec![]); }
        let before = frame(&mut app, vec![]);
        let bounds = |role, label| before.platform_output.accesskit_update.as_ref().unwrap().nodes.iter()
            .find(|(_, node)| node.role() == role && node.label() == Some(label)).and_then(|(_, node)| node.bounds()).unwrap();
        let click = |app: &mut App, rect: egui::accesskit::Rect, fraction| {
            assert!(rect.x0 >= 0.0 && rect.x1 <= f64::from(screen.right() - 12.0) && rect.y1 <= f64::from(screen.bottom()), "{rect:?}");
            let pos = pos2((rect.x0 + (rect.x1 - rect.x0) * fraction) as f32, ((rect.y0 + rect.y1) * 0.5) as f32);
            let button = |pressed| Event::PointerButton { pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE };
            frame(app, vec![Event::PointerMoved(pos), button(true), button(false)]);
        };
        let slider = bounds(Role::Slider, tr().s_margin_opacity);
        click(&mut app, slider, 0.5);
        assert!(matches!(app.settings.background_opacity, Some(49..=51)));
        click(&mut app, slider, 0.02);
        assert_eq!(app.settings.background_opacity, Some(0));
        click(&mut app, slider, 0.98);
        assert_eq!(app.settings.background_opacity, Some(100));
        click(&mut app, bounds(Role::Button, tr().s_opacity_auto), 0.5);
        assert_eq!(app.settings.background_opacity, None);
    }

    #[test]
    fn color_picker_fits_small_settings_windows_and_does_not_stretch_in_large_ones() {
        for size in [vec2(480.0, 300.0), vec2(520.0, 360.0), vec2(780.0, 500.0)] {
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let settings = Settings { background: Background::Custom, ask_default_app: false, ..Default::default() };
            let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
            app.settings_color = Some(ColorTarget::Background);
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for _ in 0..4 {
                crate::ui::test_frame(&ctx, RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| app.settings_body(ui, &mut Page::View, size.x, size.y));
            }
            let picker = ctx.memory(|memory| memory.area_rect(egui::Id::new("settings-color-picker"))).unwrap();
            assert!(screen.expand(1.0).contains_rect(picker) && picker.width() < 320.0, "screen {screen:?}, picker {picker:?}");
        }
    }

    #[test]
    fn escape_dismisses_only_the_color_picker() {
        for embedded in [true, false] {
            let ctx = egui::Context::default();
            let settings = Settings { background: Background::Custom, ask_default_app: false, ..Default::default() };
            let mut app = App::new(settings, crate::viewer::loader::Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
            app.settings_window_failed = embedded;
            app.open_settings(Some(Page::View));
            app.settings_color = Some(ColorTarget::Background);
            let render = |app: &mut App, events| {
                let input = RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(780.0, 460.0))), ..Default::default() };
                crate::ui::test_frame(&ctx, input, |ui| {
                    #[cfg(windows)]
                    if !embedded {
                        assert!(!app.settings_window_ui(ui.ctx()));
                        return;
                    }
                    app.settings_ui(ui.ctx());
                });
            };
            for _ in 0..3 { render(&mut app, vec![]); }
            render(&mut app, vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
            assert!(app.settings_color.is_none());
            assert_eq!(app.settings_page, Some(Page::View));
        }
    }
}
