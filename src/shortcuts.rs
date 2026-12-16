//! 快捷键定义、显示和按键识别共用同一份默认表。仅将用户修改的绑定写入设置。
use crate::i18n::tr;
use egui::{Event, Key, Modifiers};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    #[default]
    View,
    Edit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Chord {
    #[serde(with = "key_name")]
    key: Key,
    command: bool,
    shift: bool,
    alt: bool,
}

impl Chord {
    pub(crate) const fn plain(key: Key) -> Self {
        Self {
            key,
            command: false,
            shift: false,
            alt: false,
        }
    }
    pub(crate) const fn ctrl(key: Key) -> Self {
        Self {
            command: true,
            ..Self::plain(key)
        }
    }
    const fn shifted(self) -> Self {
        Self { shift: true, ..self }
    }

    fn new(key: Key, modifiers: Modifiers) -> Self {
        Self {
            key,
            command: modifiers.command || (!cfg!(target_os = "macos") && modifiers.ctrl),
            shift: modifiers.shift,
            alt: modifiers.alt,
        }
    }

    pub(crate) fn label(self) -> String {
        let mut text = String::new();
        if self.command {
            text.push_str(if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" });
        }
        if self.alt {
            text.push_str("Alt+");
        }
        if self.shift {
            text.push_str("Shift+");
        }
        text.push_str(match self.key {
            Key::ArrowLeft => "←",
            Key::ArrowRight => "→",
            Key::ArrowUp => "↑",
            Key::ArrowDown => "↓",
            Key::Minus => "-",
            Key::Delete => "Del",
            key => key.symbol_or_name(),
        });
        text
    }

    pub(crate) fn escape(self) -> bool {
        self.key == Key::Escape
    }

    fn reserved(self, mode: Mode) -> bool {
        use Key::{
            AltLeft, AltRight, ArrowDown, ArrowUp, ControlLeft, ControlRight, Copy, Cut, Escape, F4, Insert, Paste, ShiftLeft, ShiftRight,
            SuperLeft, SuperRight, Tab,
        };
        if matches!(
            self.key,
            Escape
                | Tab
                | Copy
                | Cut
                | Paste
                | ShiftLeft
                | ShiftRight
                | AltLeft
                | AltRight
                | ControlLeft
                | ControlRight
                | SuperLeft
                | SuperRight
        ) {
            return true;
        }
        if self.alt && self.key == F4 {
            return true;
        }
        if cfg!(windows)
            && (self.key == Insert && (self.shift || self.command) || self.key == Delete && self.shift && (self.command || self.alt))
        {
            return true;
        }
        mode == Mode::Edit && !self.command && !self.alt && matches!(self.key, Space | Enter | ArrowLeft | ArrowRight | ArrowUp | ArrowDown)
    }
}

// 视图、编辑器分别绑定。同一个操作可有多个出厂按键，改键后只使用录入的组合。
macro_rules! actions {
    ($($action:ident, $label:ident, $scope:ident, [$($key:expr),+];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) enum Action { $($action,)* }

        impl Action {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$action,)*];
            pub(crate) fn label(self) -> &'static str {
                match self { $(Self::$action => tr().$label,)* }
            }
            pub(crate) fn available(self, mode: Mode) -> bool {
                if !cfg!(windows) && matches!(self, Self::Print | Self::Borderless) { return false; }
                match self { $(Self::$action => actions!(@scope $scope, mode),)* }
            }
            fn defaults(self) -> &'static [Chord] {
                match self { $(Self::$action => { const KEYS: &[Chord] = &[$($key),+]; KEYS },)* }
            }
        }
    };
    (@scope Both, $mode:ident) => { true };
    (@scope $scope:ident, $mode:ident) => { $mode == Mode::$scope };
}

use Key::{
    A, ArrowLeft, ArrowRight, B, C, CloseBracket, Comma, Delete, E, End, Enter, Equals, F2, F5, F11, G, Home, I, M, Minus, Num0, Num1, O,
    OpenBracket, P, PageDown, PageUp, Period, Plus, R, S, Space, T, U, V, W, X, Y, Z,
};

actions! {
    Previous, prev, View, [Chord::plain(ArrowLeft), Chord::plain(PageUp)];
    Next, next, View, [Chord::plain(ArrowRight), Chord::plain(PageDown)];
    First, keys_first, View, [Chord::plain(Home)];
    Last, keys_last, View, [Chord::plain(End)];
    RefreshFolder, keys_refresh_folder, View, [Chord::plain(F5)];
    ZoomIn, zoom_in, Both, [Chord::ctrl(Equals), Chord::ctrl(Plus), Chord::plain(Plus), Chord::plain(Equals)];
    ZoomOut, zoom_out, Both, [Chord::ctrl(Minus), Chord::plain(Minus)];
    Fit, fit, Both, [Chord::ctrl(Num0)];
    Actual, actual, Both, [Chord::ctrl(Num1)];
    Fullscreen, fullscreen, Both, [Chord::plain(F11)];
    Borderless, borderless, View, [Chord::ctrl(B)];
    Play, keys_play, View, [Chord::plain(Space)];
    FramePrev, frame_prev, View, [Chord::plain(Comma)];
    FrameNext, frame_next, View, [Chord::plain(Period)];
    RotateCw, rotate_cw, Both, [Chord::ctrl(R)];
    RotateCcw, rotate_ccw, Both, [Chord::ctrl(R).shifted()];
    Edit, edit, View, [Chord::plain(E)];
    Redact, t_redact, Both, [Chord::plain(M)];
    Info, info, View, [Chord::plain(I)];
    Rename, rename, View, [Chord::plain(F2)];
    DeleteFile, delete, View, [Chord::plain(Delete)];
    DeleteForever, delete_forever_btn, View, [Chord::plain(Delete).shifted()];
    CopyPath, copy_path, View, [Chord::ctrl(C).shifted()];
    Open, open_file, View, [Chord::ctrl(O)];
    Settings, settings, View, [Chord::ctrl(Comma)];
    Close, close, View, [Chord::ctrl(W)];
    Copy, copy_image, Both, [Chord::ctrl(C)];
    Paste, paste, Both, [Chord::ctrl(V)];
    Cut, cut, Edit, [Chord::ctrl(X), Chord::plain(Delete).shifted()];
    Save, save, Both, [Chord::ctrl(S)];
    SaveAs, save_as, Both, [Chord::ctrl(S).shifted()];
    Print, print, Both, [Chord::ctrl(P)];
    Finish, done_hint, Edit, [Chord::ctrl(Enter)];
    Undo, undo, Edit, [Chord::ctrl(Z)];
    Redo, redo, Edit, [Chord::ctrl(Y), Chord::ctrl(Z).shifted()];
    SelectAll, p_select_all, Edit, [Chord::ctrl(A)];
    DeleteSelection, delete_sel, Edit, [Chord::plain(Delete)];
    CropSelection, t_crop, Edit, [Chord::ctrl(X).shifted()];
    Resize, t_resize, Edit, [Chord::ctrl(W)];
    Select, t_select, Edit, [Chord::plain(S)];
    Crop, t_crop_tool, Edit, [Chord::plain(C)];
    Pencil, t_pencil, Edit, [Chord::plain(P)];
    Brush, t_brush, Edit, [Chord::plain(B)];
    Eraser, t_eraser, Edit, [Chord::plain(E)];
    Fill, t_fill, Edit, [Chord::plain(G)];
    Picker, t_picker, Edit, [Chord::plain(I)];
    Text, t_text, Edit, [Chord::plain(T)];
    Shape, t_shape, Edit, [Chord::plain(U)];
    Smaller, keys_smaller, Edit, [Chord::plain(OpenBracket)];
    Larger, keys_larger, Edit, [Chord::plain(CloseBracket)];
    Swap, swap_colors, Edit, [Chord::plain(X)];
}

impl Action {
    fn allowed_while_typing(self, chord: Chord) -> bool {
        self.defaults().contains(&chord)
            && (chord.command || chord.key == F11)
            && matches!(
                self,
                Self::Finish
                    | Self::Save
                    | Self::SaveAs
                    | Self::Print
                    | Self::Resize
                    | Self::RotateCw
                    | Self::RotateCcw
                    | Self::Fit
                    | Self::Actual
                    | Self::ZoomIn
                    | Self::ZoomOut
                    | Self::Fullscreen
            )
    }
}

mod key_name {
    use egui::Key;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(key: &Key, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(key.name())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Key, D::Error> {
        let name = String::deserialize(deserializer)?;
        Key::from_name(&name).ok_or_else(|| serde::de::Error::custom("unknown key"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Binding {
    mode: Mode,
    action: Action,
    chord: Chord,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shortcuts(Vec<Binding>);

#[derive(Debug, PartialEq)]
pub(crate) enum Conflict {
    Reserved,
    Used(Action),
}

impl Shortcuts {
    pub(crate) fn keys(&self, mode: Mode, action: Action) -> &[Chord] {
        match self.0.iter().find(|b| b.mode == mode && b.action == action) {
            Some(b) => std::slice::from_ref(&b.chord),
            // 升级前把 F5 绑给了其它操作时优先保留原绑定，仍可从文件菜单刷新。
            None if action == Action::RefreshFolder && self.0.iter().any(|b| b.mode == mode && b.chord == Chord::plain(F5)) => &[],
            None => action.defaults(),
        }
    }

    pub(crate) fn view(&self, action: Action) -> String {
        self.keys(Mode::View, action).first().map_or_else(String::new, |key| key.label())
    }
    pub(crate) fn edit(&self, action: Action) -> String {
        self.keys(Mode::Edit, action)[0].label()
    }

    fn lookup(&self, mode: Mode, chord: Chord) -> Option<Action> {
        Action::ALL
            .iter()
            .copied()
            .find(|&action| action.available(mode) && self.keys(mode, action).contains(&chord))
    }

    pub(crate) fn assign(&mut self, mode: Mode, action: Action, key: Option<Chord>) -> Result<(), Conflict> {
        let reset = key.is_none() || key == Some(action.defaults()[0]);
        let proposed = if reset { action.defaults() } else { key.as_slice() };
        for &chord in proposed {
            if chord.reserved(mode) || !action.available(mode) {
                return Err(Conflict::Reserved);
            }
            if let Some(other) = self.lookup(mode, chord)
                && other != action
            {
                return Err(Conflict::Used(other));
            }
        }
        self.0.retain(|b| b.mode != mode || b.action != action);
        if !reset {
            self.0.push(Binding {
                mode,
                action,
                chord: proposed[0],
            });
        }
        Ok(())
    }

    pub(crate) fn reset(&mut self, mode: Mode) {
        self.0.retain(|b| b.mode != mode);
    }

    // 同一份设置由多个窗口写入。只替换本窗口修改过的动作，当前窗口的绑定优先。
    pub(crate) fn merge(&self, base: &Self, disk: &Self) -> Self {
        let changed = |b: &Binding| self.keys(b.mode, b.action) != base.keys(b.mode, b.action);
        let mut merged = Self(self.0.iter().copied().filter(changed).collect());
        merged.0.extend(disk.0.iter().copied().filter(|b| !changed(b)));
        merged.validate();
        merged
    }

    pub(crate) fn validate(&mut self) {
        // 先检查最终绑定，避免互换按键的配置因读取顺序改变。无效项还原后重新检查冲突。
        let mut kept = Vec::new();
        for binding in self.0.drain(..) {
            if binding.action.available(binding.mode)
                && !binding.chord.reserved(binding.mode)
                && !kept
                    .iter()
                    .any(|b: &Binding| b.mode == binding.mode && (b.action == binding.action || b.chord == binding.chord))
            {
                kept.push(binding);
            }
        }
        self.0 = kept;
        while let Some(index) = self.0.iter().position(|b| {
            Action::ALL
                .iter()
                .any(|&a| a != b.action && a.available(b.mode) && self.keys(b.mode, a).contains(&b.chord))
        }) {
            self.0.remove(index);
        }
    }

    pub(crate) fn held(&self, ctx: &egui::Context, action: Action) -> bool {
        ctx.input(|i| {
            self.keys(Mode::View, action)
                .iter()
                .any(|&k| i.key_down(k.key) && Chord::new(k.key, i.modifiers) == k)
        })
    }

    pub(crate) fn pressed(&self, ctx: &egui::Context, mode: Mode, typing: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let Some(key) = event_key(event, i.modifiers) else { return true };
                let Some(action) = self.lookup(mode, key) else { return true };
                // 输入文字时只放行原有的默认命令，避免改键占用文本框的复制、撤销等操作。
                if typing && !action.allowed_while_typing(key) {
                    return true;
                }
                let repeat = matches!(event, Event::Key { repeat: true, .. });
                if !(repeat && matches!(action, Action::Previous | Action::Next | Action::RefreshFolder)) && !actions.contains(&action) {
                    actions.push(action);
                }
                false
            });
        });
        actions
    }
}

// egui-winit 将某些组合键转成剪贴板事件。图片剪贴板可能无文本，粘贴使用 V 抬起。
pub(crate) fn event_key(event: &Event, modifiers: Modifiers) -> Option<Chord> {
    if cfg!(target_os = "macos") && modifiers.ctrl && !modifiers.command {
        return None;
    }
    let (key, mods) = match *event {
        Event::Key {
            key: V,
            modifiers,
            pressed,
            ..
        } if modifiers.command => {
            if pressed {
                return None;
            }
            (V, modifiers)
        }
        Event::Key {
            key,
            modifiers,
            pressed: true,
            ..
        } => (key, modifiers),
        Event::Copy => (
            C,
            Modifiers {
                command: true,
                ..modifiers
            },
        ),
        Event::Cut if modifiers.shift && !modifiers.command => (Delete, modifiers),
        Event::Cut => (
            X,
            Modifiers {
                command: true,
                ..modifiers
            },
        ),
        _ => return None,
    };
    if matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::AltLeft
            | Key::AltRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::SuperLeft
            | Key::SuperRight
    ) {
        return None;
    }
    // 主键盘的 + 会带 Shift，和小键盘的 + 统一处理。
    let mut chord = Chord::new(key, mods);
    if key == Plus {
        chord.shift = false;
    }
    Some(chord)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bindings_are_distinct_in_each_mode_and_roundtrip() {
        let mut shortcuts = Shortcuts::default();
        for mode in [Mode::View, Mode::Edit] {
            for &action in Action::ALL.iter().filter(|a| a.available(mode)) {
                for chord in action.defaults() {
                    assert_eq!(shortcuts.lookup(mode, *chord), Some(action));
                    assert!(!chord.reserved(mode));
                    let json = serde_json::to_string(chord).unwrap();
                    assert_eq!(serde_json::from_str::<Chord>(&json).unwrap(), *chord);
                }
                shortcuts.assign(mode, action, None).unwrap();
            }
        }
        assert_eq!(shortcuts, Shortcuts::default());
    }

    #[test]
    fn rebinding_displaces_aliases_and_reset_checks_for_conflicts() {
        let mut shortcuts = Shortcuts::default();
        let mode = Mode::View;
        shortcuts.assign(mode, Action::Next, Some(Chord::ctrl(Key::J))).unwrap();
        assert_eq!(shortcuts.lookup(mode, Chord::plain(ArrowRight)), None);
        assert_eq!(shortcuts.lookup(mode, Chord::plain(PageDown)), None);
        shortcuts.assign(mode, Action::Info, Some(Chord::plain(PageDown))).unwrap();
        assert_eq!(shortcuts.assign(mode, Action::Next, None), Err(Conflict::Used(Action::Info)));
        assert_eq!(shortcuts.lookup(mode, Chord::ctrl(Key::J)), Some(Action::Next));
        assert_eq!(shortcuts.lookup(Mode::Edit, Chord::plain(I)), Some(Action::Picker));
        assert_eq!(
            shortcuts.assign(Mode::Edit, Action::Crop, Some(Chord::plain(Enter))),
            Err(Conflict::Reserved)
        );
        let settings = crate::settings::Settings {
            shortcuts: shortcuts.clone(),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let (loaded, dropped) = crate::settings::Settings::parse(&json).unwrap();
        assert!(dropped.is_empty());
        assert_eq!(loaded.shortcuts, shortcuts);
        shortcuts.reset(mode);
        assert_eq!(shortcuts, Shortcuts::default());
    }

    #[test]
    fn custom_f5_from_older_versions_takes_precedence_until_reset() {
        let mode = Mode::View;
        let mut keys = Shortcuts(vec![Binding { mode, action: Action::Info, chord: Chord::plain(F5) }]);
        keys.validate();
        assert_eq!(keys.lookup(mode, Chord::plain(F5)), Some(Action::Info));
        assert!(keys.view(Action::RefreshFolder).is_empty());
        keys.assign(mode, Action::Info, None).unwrap();
        assert_eq!(keys.lookup(mode, Chord::plain(F5)), Some(Action::RefreshFolder));
    }

    #[test]
    fn clipboard_events_and_text_editing_respect_the_active_mode() {
        let ctx = egui::Context::default();
        let mut shortcuts = Shortcuts::default();
        shortcuts.assign(Mode::Edit, Action::Copy, Some(Chord::ctrl(Key::J))).unwrap();
        shortcuts.assign(Mode::Edit, Action::Save, Some(Chord::ctrl(C))).unwrap();
        let pressed = |mode, typing, modifiers, event| {
            let mut actions = Vec::new();
            let input = egui::RawInput {
                events: vec![Event::ModifiersChanged(modifiers), event],
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| actions = shortcuts.pressed(ui.ctx(), mode, typing));
            actions
        };
        let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(pressed(Mode::View, false, shifted, Event::Copy), [Action::CopyPath]);
        assert_eq!(pressed(Mode::Edit, false, shifted, Event::Cut), [Action::CropSelection]);
        assert_eq!(pressed(Mode::View, false, Modifiers::SHIFT, Event::Cut), [Action::DeleteForever]);
        assert_eq!(pressed(Mode::Edit, false, Modifiers::SHIFT, Event::Cut), [Action::Cut]);
        assert_eq!(pressed(Mode::Edit, false, Modifiers::COMMAND, Event::Copy), [Action::Save]);
        assert!(pressed(Mode::Edit, true, Modifiers::COMMAND, Event::Copy).is_empty());
        let paste = Event::Key {
            key: V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        assert_eq!(pressed(Mode::Edit, false, Modifiers::COMMAND, paste), [Action::Paste]);
    }
}
