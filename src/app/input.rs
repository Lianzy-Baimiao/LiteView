//! 键盘与拖入文件（查看模式的快捷键见 PRD 第 8 节）。

use egui::{Key, Modifiers};

use super::App;
use crate::shortcuts::{Action, Mode};

impl App {
    pub(crate) fn keyboard(&mut self, ctx: &egui::Context) {
        let dropped: Option<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).next());
        if let Some(p) = dropped && !self.modal_open() {
            self.open_path(p, ctx);
        }
        if self.modal_open() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let actions = self.settings.shortcuts.pressed(ctx, Mode::View, false);
        for (action, dir) in [(Action::Next, 1), (Action::Previous, -1)] {
            if self.settings.shortcuts.held(ctx, action) {
                self.flip.held = Some(dir);
            }
        }
        self.view_actions(ctx, actions);
        // 菜单开着时 Esc 留给菜单（工具栏上的菜单在这之后才画，先吃掉这个键它就关不掉了）
        if !super::popup_open(ctx) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.settings_page.is_some() {
                // 设置在单独的窗口里、图片窗口在最前面时：先关设置，不关程序
                self.close_settings();
            } else if self.info_open {
                self.info_open = false;
            } else if self.fullscreen {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(super) fn view_actions(&mut self, ctx: &egui::Context, actions: impl IntoIterator<Item = Action>) {
        for action in actions {
            match action {
                Action::Previous => self.flip.pressed = Some(-1),
                Action::Next => self.flip.pressed = Some(1),
                Action::ToggleWheel => {
                    use crate::i18n::tr;
                    use crate::settings::WheelAction;
                    self.settings.wheel = match self.settings.wheel {
                        WheelAction::Zoom => WheelAction::Navigate,
                        WheelAction::Navigate => WheelAction::Zoom,
                    };
                    self.wheel_acc = 0.0;
                    self.show_toast(if self.settings.wheel == WheelAction::Zoom { tr().wheel_zoom } else { tr().wheel_nav });
                    self.save_settings();
                }
                Action::Info => self.info_open = !self.info_open,
                Action::Rename => self.start_rename(),
                Action::Settings => {
                    self.open_settings(None);
                    return;
                }
                Action::First => self.go(0),
                Action::Last => self.go(self.folder.len().saturating_sub(1)),
                Action::RefreshFolder => self.refresh_folder(ctx),
                Action::Play | Action::FramePrev | Action::FrameNext => {
                    if let Some(play) = &mut self.play {
                        if action == Action::Play {
                            play.toggle();
                        } else {
                            play.step(if action == Action::FramePrev { -1 } else { 1 });
                        }
                    }
                }
                Action::RotateCw | Action::RotateCcw => self.rotate(action == Action::RotateCw),
                Action::Fit => self.zoom_fit_shown(),
                Action::Actual => self.zoom_actual(),
                Action::ZoomIn | Action::ZoomOut => self.zoom_step(action == Action::ZoomIn),
                Action::Fullscreen => self.toggle_fullscreen(ctx),
                Action::Borderless if super::frameless::SUPPORTED => self.toggle_borderless(),
                Action::DeleteForever | Action::DeleteFile => self.request_delete(action == Action::DeleteForever),
                Action::Edit | Action::Redact => {
                    self.enter_edit(if action == Action::Edit { super::edit::Tool::Select } else { super::edit::Tool::Redact });
                    return;
                }
                Action::Open => self.open_dialog(ctx),
                #[cfg(windows)]
                Action::Print => {
                    self.open_print();
                    return;
                }
                Action::SaveAs => self.save_as(),
                Action::Save if self.rotation_save.is_some() || self.needs_rotation_prompt() => self.save_rotation(None),
                Action::Save if self.rotation_unsaved() && self.current_info().is_some() => {
                    self.show_toast(crate::i18n::tr().rotate_cannot_save);
                }
                Action::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Action::CopyPath => self.copy_path(ctx),
                Action::Copy => self.copy_image(),
                Action::Paste => self.paste(),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, Modifiers, RawInput, ViewportCommand, ViewportId};

    use crate::app::App;
    use crate::settings::Settings;
    use crate::viewer::loader::Loader;

    /// 按一下 key，返回这一帧发出的窗口命令
    fn press(app: &mut App, ctx: &egui::Context, modifiers: Modifiers, key: Key) -> Vec<ViewportCommand> {
        let events = vec![
            Event::ModifiersChanged(modifiers),
            Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers },
            Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers },
        ];
        let mut out = crate::ui::test_frame(ctx, RawInput { events, ..Default::default() }, |ui| app.keyboard(ui.ctx()));
        out.viewport_output.remove(&ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
    }

    #[test]
    fn keyboard_wheel_switch_resets_scrolling_and_saves_the_mode() {
        use crate::settings::WheelAction;
        use crate::shortcuts::{Action, Chord, Mode};
        let ctx = egui::Context::default();
        let mut settings = Settings { ask_default_app: false, ..Default::default() };
        settings.shortcuts.assign(Mode::View, Action::ToggleWheel, Some(Chord::ctrl(Key::J))).unwrap();
        let mut app = App::new(settings, Loader::new(0, Default::default(), 1 << 20), Default::default(), &ctx);
        app.wheel_acc = 0.7;
        for repeat in [false, true, true] {
            let key = Event::Key { key: Key::J, physical_key: None, pressed: true, repeat, modifiers: Modifiers::COMMAND };
            crate::ui::test_frame(&ctx, RawInput { events: vec![key], ..Default::default() }, |ui| app.keyboard(ui.ctx()));
            assert_eq!(app.settings.wheel, WheelAction::Navigate);
        }
        assert_eq!(app.saved_settings.wheel, WheelAction::Navigate);
        assert_eq!(app.wheel_acc, 0.0);
    }

    #[test]
    fn refresh_rescans_the_folder_without_changing_the_image_or_rotation() {
        use crate::viewer::folder::Folder;
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, sort_explorer: false, preload: 0, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        let dir = std::env::temp_dir().join(format!("liteview-refresh-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let first = dir.join("1.png");
        let current = dir.join("2.png");
        std::fs::write(&first, []).unwrap();
        std::fs::write(&current, []).unwrap();
        app.folder = Folder::single(current.clone());
        app.view.xf.rotate(true);
        press(&mut app, &ctx, Modifiers::NONE, Key::F5);
        let deadline = Instant::now() + Duration::from_secs(3);
        while app.folder.scanning() {
            assert!(Instant::now() < deadline);
            app.poll_loader(&ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.folder.files, [first.clone(), current.clone()]);
        assert_eq!(app.folder.index, 1);
        assert_eq!(app.view.xf.rotation, 1);
        std::fs::remove_file(first).unwrap();
        std::fs::remove_file(current).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn rebound_navigation_uses_the_hold_timer_and_stops_on_release() {
        use crate::shortcuts::{Action, Chord, Mode};
        use std::time::{Duration, Instant};
        let ctx = egui::Context::default();
        let mut settings = Settings { ask_default_app: false, ..Default::default() };
        settings.shortcuts.assign(Mode::View, Action::Next, Some(Chord::ctrl(Key::J))).unwrap();
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        let now = Instant::now();
        press(&mut app, &ctx, Modifiers::NONE, Key::PageDown);
        assert_eq!(app.flip.tick(now, true, app.settings.flip_interval_ms), None);
        let modifiers = Modifiers::COMMAND;
        let key = |pressed, repeat| Event::Key { key: Key::J, physical_key: None, pressed, repeat, modifiers };
        let mut frame = |events, millis| {
            crate::ui::test_frame(&ctx, RawInput { events, ..Default::default() }, |ui| app.keyboard(ui.ctx()));
            app.flip.tick(now + Duration::from_millis(millis), true, app.settings.flip_interval_ms)
        };
        assert_eq!(frame(vec![Event::ModifiersChanged(modifiers), key(true, false)], 0), Some(1));
        assert_eq!(frame(vec![key(true, true)], 10), None);
        assert_eq!(frame(vec![], 1000), Some(1));
        assert_eq!(frame(vec![key(false, false)], 1010), None);
        assert!(app.flip.due(now).is_none());
    }

    #[test]
    fn ctrl_w_closes_the_window_even_in_full_screen_where_esc_only_leaves_it() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        assert!(press(&mut app, &ctx, Modifiers::COMMAND, Key::W).contains(&ViewportCommand::Close));
        app.fullscreen = true;
        assert!(press(&mut app, &ctx, Modifiers::COMMAND, Key::W).contains(&ViewportCommand::Close));
        let esc = press(&mut app, &ctx, Modifiers::NONE, Key::Escape);
        assert!(esc.contains(&ViewportCommand::Fullscreen(false)) && !esc.contains(&ViewportCommand::Close));
        // 没按 Ctrl 的 W 不关
        app.fullscreen = false;
        assert!(!press(&mut app, &ctx, Modifiers::NONE, Key::W).contains(&ViewportCommand::Close));
    }

    #[test]
    fn ctrl_comma_opens_settings_once_and_then_only_brings_it_to_the_front() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        press(&mut app, &ctx, Modifiers::COMMAND, Key::Comma);
        assert_eq!(app.settings_page, Some(crate::app::settings_ui::Page::General));
        assert!(std::mem::take(&mut app.settings_focus));
        // 换到别的页之后再按：不回到第一页，只拿到最前面
        app.settings_page = Some(crate::app::settings_ui::Page::Keys);
        app.open_settings(None);
        assert_eq!(app.settings_page, Some(crate::app::settings_ui::Page::Keys));
        assert!(app.settings_focus);
        // Windows：设置在单独的窗口里，图片窗口的快捷键照用（I 打开图片信息）
        if cfg!(windows) {
            assert!(!app.modal_open());
            press(&mut app, &ctx, Modifiers::NONE, Key::I);
            assert!(app.info_open);
        } else {
            assert!(app.modal_open());
        }
        // Esc 先关设置，不关程序
        if cfg!(windows) {
            let cmds = press(&mut app, &ctx, Modifiers::NONE, Key::Escape);
            assert!(app.settings_page.is_none() && !cmds.contains(&ViewportCommand::Close));
            app.open_settings(None);
        }
        app.settings_window_failed = true;
        assert!(app.modal_open(), "drawn in the image window when its own window can't be made");
    }

    #[test]
    fn zooming_shows_the_percentage_but_rotating_does_not() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        app.shown = Some(crate::app::Shown { width: 400, height: 300, has_alpha: false, translucent: false });
        app.rotate(true);
        assert!(app.zoom_osd.is_none());
        press(&mut app, &ctx, Modifiers::COMMAND, Key::Num1);
        assert!(app.zoom_osd.is_some());
        app.zoom_osd = None;
        press(&mut app, &ctx, Modifiers::COMMAND, Key::Num0);
        assert!(app.zoom_osd.is_some());
        assert_eq!(crate::app::chrome::zoom_text(1.0), "100%");
        assert_eq!(crate::app::chrome::zoom_text(0.25), "25%");
        assert_eq!(crate::app::chrome::zoom_text(0.005), "0.5%");
        assert_eq!(crate::app::chrome::zoom_text(12.5), "1250%");
    }

    #[test]
    fn a_rotated_animation_is_never_offered_for_saving_back() {
        let ctx = egui::Context::default();
        let settings = Settings { ask_default_app: false, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        let open = |data: &[u8]| Some(Ok(std::sync::Arc::new(crate::decode::decode_bytes(data, "png", &Default::default()).unwrap())));
        let png = crate::save::encode(&image::RgbaImage::new(4, 2), crate::save::Format::Png, 90).unwrap();
        app.cur = Some(crate::app::Current { path: "/d/a.png".into(), loaded: open(&png), preview: None, since: std::time::Instant::now(), clipboard: false });
        app.view.xf.rotate(true);
        assert!(app.needs_rotation_prompt());
        // APNG：以前保存旋转会只剩第一帧
        app.cur.as_mut().unwrap().loaded = open(include_bytes!("../../tests/fixtures/animation.png"));
        assert!(!app.needs_rotation_prompt());
        press(&mut app, &ctx, Modifiers::COMMAND, Key::S);
        assert_eq!(app.toast.as_ref().map(|t| t.0.as_str()), Some(crate::i18n::tr().rotate_cannot_save));
    }
}
