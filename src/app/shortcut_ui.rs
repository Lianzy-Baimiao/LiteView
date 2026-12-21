//! 快捷键设置在独立窗口和内嵌设置中共用。
use crate::i18n::{fill, tr};
use crate::shortcuts::{Action, Chord, Conflict, Mode, Shortcuts, event_key};
use crate::ui::theme;

#[derive(Default)]
pub(super) struct ShortcutUi {
    mode: Mode,
    listening: Option<Action>,
    mouse_down: Option<(egui::PointerButton, Chord)>,
    error: Option<(Action, Conflict)>,
}

impl ShortcutUi {
    pub(super) fn recording(&self) -> bool {
        self.listening.is_some()
    }

    pub(super) fn cancel(&mut self) {
        self.listening = None;
        self.mouse_down = None;
        self.error = None;
    }

    pub(super) fn capture(&mut self, ctx: &egui::Context, shortcuts: &mut Shortcuts) {
        let Some(action) = self.listening else { return };
        let pressed = ctx.input_mut(|i| {
            let mut pressed = None;
            i.events.retain(|event| {
                if !matches!(event, egui::Event::Key { repeat: true, .. }) {
                    pressed = pressed.or_else(|| match *event {
                        egui::Event::PointerButton { button, modifiers, pressed: true, .. } => {
                            self.mouse_down = Some((button, Chord::pointer(button, modifiers)));
                            None
                        }
                        egui::Event::PointerButton { button, pressed: false, .. } => {
                            self.mouse_down.take_if(|(down, _)| *down == button).map(|(_, key)| key)
                        }
                        _ => event_key(event, i.modifiers),
                    });
                }
                !matches!(
                    event,
                    egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Cut | egui::Event::Copy | egui::Event::Paste(_)
                )
            });
            pressed
        });
        if let Some(key) = pressed {
            if key.escape() {
                self.cancel();
            } else if let Err(error) = shortcuts.assign(self.mode, action, Some(key)) {
                self.error = Some((action, error));
            } else {
                self.cancel();
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, shortcuts: &mut Shortcuts) {
        let t = tr();
        let palette = theme::palette(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            let previous = self.mode;
            super::settings_ui::choose(ui, &mut self.mode, &[(Mode::View, t.s_view), (Mode::Edit, t.s_edit)]);
            if self.mode != previous {
                self.cancel();
            }
            if ui.button(t.keys_reset_all).clicked() {
                shortcuts.reset(self.mode);
                self.cancel();
            }
        });
        ui.label(egui::RichText::new(t.keys_hint).size(13.0).color(palette.text_weak));
        ui.add_space(6.0);
        egui::Grid::new(("key-bindings", self.mode == Mode::Edit))
            .num_columns(3)
            .striped(true)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                for &action in Action::ALL {
                    if !action.available(self.mode) {
                        continue;
                    }
                    let listening = self.listening == Some(action);
                    let keys = shortcuts.keys(self.mode, action);
                    let text = if listening {
                        t.keys_record.to_owned()
                    } else {
                        keys.iter().copied().chain(shortcuts.side_alias(action)).map(|k| k.label()).collect::<Vec<_>>().join(" / ")
                    };
                    ui.label(action.label());
                    if ui
                        .add(egui::Button::new(text).selected(listening).min_size(egui::vec2(106.0, 26.0)))
                        .clicked()
                    {
                        self.cancel();
                        if !listening {
                            self.listening = Some(action);
                        }
                    }
                    if ui.small_button(t.keys_reset).clicked() {
                        self.cancel();
                        if let Err(error) = shortcuts.assign(self.mode, action, None) {
                            self.error = Some((action, error));
                        }
                    }
                    ui.end_row();
                    if let Some((failed, error)) = &self.error
                        && *failed == action
                    {
                        let message = match error {
                            Conflict::Reserved => t.keys_reserved.to_owned(),
                            Conflict::Used(other) => fill(t.keys_taken, &[&other.label()]),
                        };
                        ui.label("");
                        ui.scope(|ui| {
                            ui.set_max_width(170.0);
                            ui.add(egui::Label::new(egui::RichText::new(message).color(palette.danger)).wrap());
                        });
                        ui.end_row();
                    }
                }
            });
        ui.add_space(8.0);
        ui.label(if self.mode == Mode::View {
            t.keys_view_help
        } else {
            t.keys_edit_help
        });
        if cfg!(windows) && self.mode == Mode::View {
            ui.label(t.keys_drag_window_tip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, PointerButton, RawInput, Rect, pos2, vec2};

    #[test]
    fn click_record_conflict_cancel_and_rebind_in_the_keys_page() {
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let mut editor = ShortcutUi::default();
        let mut shortcuts = Shortcuts::default();
        let frame = |editor: &mut ShortcutUi, shortcuts: &mut Shortcuts, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(540.0, 440.0))),
                events,
                ..Default::default()
            };
            crate::ui::test_frame(&ctx, input, |ui| {
                editor.capture(ui.ctx(), shortcuts);
                editor.show(ui, shortcuts);
            })
        };
        for _ in 0..3 {
            frame(&mut editor, &mut shortcuts, vec![]);
        }
        let output = frame(&mut editor, &mut shortcuts, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains("PageUp") => Some(t.pos + t.galley.size() / 2.0),
                _ => None,
            })
            .expect("previous-image shortcut button");
        let click = |editor: &mut ShortcutUi, shortcuts: &mut Shortcuts| {
            frame(editor, shortcuts, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    editor,
                    shortcuts,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            assert!(editor.recording());
        };
        let key = |key, modifiers| {
            vec![
                Event::ModifiersChanged(modifiers),
                Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
            ]
        };
        click(&mut editor, &mut shortcuts);
        frame(&mut editor, &mut shortcuts, key(Key::ShiftLeft, Modifiers::SHIFT));
        assert!(editor.recording() && editor.error.is_none());
        frame(&mut editor, &mut shortcuts, key(Key::PageDown, Modifiers::NONE));
        assert_eq!(editor.error, Some((Action::Previous, Conflict::Used(Action::Next))));
        frame(&mut editor, &mut shortcuts, key(Key::Escape, Modifiers::NONE));
        assert!(!editor.recording() && editor.error.is_none());
        assert_eq!(shortcuts, Shortcuts::default());
        click(&mut editor, &mut shortcuts);
        frame(&mut editor, &mut shortcuts, key(Key::J, Modifiers::COMMAND | Modifiers::SHIFT));
        assert!(!editor.recording());
        assert!(shortcuts.view(Action::Previous).ends_with("Shift+J"));
    }

    #[test]
    fn records_mouse_buttons_and_modifiers_without_losing_keyboard_bindings() {
        let ctx = egui::Context::default();
        let mut shortcuts = Shortcuts::default();
        shortcuts.assign(Mode::View, Action::ToggleWheel, Some(Chord::plain(Key::J))).unwrap();
        let pos = pos2(50.0, 50.0);
        for button in [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle, PointerButton::Extra1, PointerButton::Extra2] {
            for modifiers in [Modifiers::NONE, Modifiers::SHIFT | Modifiers::COMMAND] {
                let mut editor = ShortcutUi { listening: Some(Action::Info), ..Default::default() };
                for pressed in [true, false] {
                    let modifiers = if pressed { modifiers } else { Modifiers::NONE };
                    let events = vec![Event::PointerButton { pos, button, modifiers, pressed }];
                    crate::ui::test_frame(&ctx, RawInput { events, ..Default::default() }, |ui| editor.capture(ui.ctx(), &mut shortcuts));
                }
                assert!(!editor.recording() && editor.error.is_none());
                let settings = crate::settings::Settings { shortcuts: shortcuts.clone(), ..Default::default() };
                let (loaded, dropped) = crate::settings::Settings::parse(&serde_json::to_string(&settings).unwrap()).unwrap();
                assert!(dropped.is_empty());
                assert_eq!(loaded.shortcuts.mouse_binding(Mode::View, button, modifiers), Some(Action::Info));
                assert_eq!(loaded.shortcuts.view(Action::ToggleWheel), "J");
                assert_eq!(loaded.shortcuts.mouse_binding(Mode::Edit, button, modifiers), None);
            }
        }
    }
}
