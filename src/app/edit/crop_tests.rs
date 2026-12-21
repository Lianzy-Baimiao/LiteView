use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use image::{Rgba, RgbaImage};

use super::{Drag, Editor, Source, Tool};
use crate::app::{App, Dialog};
use crate::editor::IRect;
use crate::editor::crop::{self, Ratio};
use crate::editor::history::Doc;
use crate::settings::Settings;
use crate::viewer::loader::Loader;

struct Harness {
    app: App,
    ctx: egui::Context,
    time: f64,
    size: egui::Vec2,
    original: RgbaImage,
}

impl Harness {
    fn new(size: egui::Vec2, ppp: f32) -> Self {
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        ctx.set_pixels_per_point(ppp);
        let settings = Settings { ask_default_app: false, smooth_zoom: false, confirm_overwrite: true, ..Default::default() };
        let mut app = App::new(settings, Loader::new(0, crate::decode::Options::default(), 1 << 20), Default::default(), &ctx);
        let original = RgbaImage::from_fn(160, 120, |x, y| Rgba([x as u8, y as u8, (x + y) as u8, 255]));
        let src = Source { path: "crop-test.png".into(), clipboard: false, format: "PNG", file_size: 0, jpeg_quality: None, exif: None, canvas_icc: None, canvas_alpha: false };
        app.editor = Some(Box::new(Editor::new(Doc::new(original.clone(), 100, 1 << 20), src, Tool::Select, Default::default())));
        let mut harness = Self { app, ctx, time: 0.0, size, original };
        for _ in 0..3 {
            harness.frame(vec![]);
        }
        harness
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.05;
        crate::ui::test_frame(&self.ctx, RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() }, |ui| self.app.edit_frame(ui))
    }

    fn ed(&self) -> &Editor { self.app.editor.as_ref().unwrap() }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        self.frame(vec![
            Event::ModifiersChanged(modifiers),
            Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers },
            Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers },
        ]);
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.button(at, true);
        self.button(at, false);
        self.frame(vec![]);
    }

    fn screen(&self, point: Pos2) -> Pos2 { self.app.image_to_screen(self.ed(), point) }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let (from, to) = (self.screen(from), self.screen(to));
        self.frame(vec![Event::PointerMoved(from)]);
        self.button(from, true);
        self.frame(vec![Event::PointerMoved(to)]);
        self.button(to, false);
    }

    fn set_ratio(&mut self, ratio: Ratio) {
        let label = match ratio {
            Ratio::Custom(_) => crate::i18n::tr().crop_custom,
            Ratio::Free => crate::i18n::tr().crop_free,
            Ratio::Original => crate::i18n::tr().crop_original,
            Ratio::Photo => "3:2", Ratio::PhotoPortrait => "2:3",
            Ratio::Square => "1:1", Ratio::Portrait => "3:4", Ratio::Landscape => "4:3",
            Ratio::Wide => "16:9", Ratio::Tall => "9:16",
        };
        let button = self.text_rect(label);
        self.click(button.center());
        assert_eq!(self.ed().crop_ratio, ratio);
        assert_eq!(self.ed().tool, Tool::Crop);
    }

    fn text_rect(&mut self, text: &str) -> Rect {
        let output = self.frame(vec![]);
        fn find(shape: &egui::Shape, text: &str) -> Option<Rect> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => Some(Rect::from_min_size(t.pos, t.galley.size())),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|s| find(&s.shape, text).filter(|r| s.clip_rect.contains_rect(*r)))
            .unwrap_or_else(|| panic!("missing or clipped text: {text}"))
    }
}

#[test]
fn rebound_crop_key_switches_tools_but_preserves_text_input() {
    use crate::shortcuts::{Action, Chord, Mode};
    let mut h = Harness::new(vec2(1000., 700.), 1.);
    h.app.settings.shortcuts.assign(Mode::Edit, Action::Crop, Some(Chord::plain(Key::J))).unwrap();
    h.key(Modifiers::NONE, Key::C);
    assert_eq!(h.ed().tool, Tool::Select);
    h.key(Modifiers::NONE, Key::J);
    assert_eq!(h.ed().tool, Tool::Crop);
    h.key(Modifiers::NONE, Key::T);
    assert_eq!(h.ed().tool, Tool::Text);
    h.click(h.screen(pos2(20., 30.)));
    assert!(h.ed().text.is_some());
    h.frame(vec![
        Event::Key { key: Key::J, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
        Event::Text("j".into()),
    ]);
    assert_eq!(h.ed().tool, Tool::Text);
    assert_eq!(h.ed().text.as_ref().unwrap().text, "j");
}

#[test]
fn crop_defaults_to_original_and_remembers_explicit_ratio_on_reentry() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.key(Modifiers::NONE, Key::C);
    assert_eq!(h.ed().crop_ratio, Ratio::Original);
    h.drag(pos2(160.0, 120.0), pos2(110.0, 40.0));
    let rect = h.ed().crop.as_ref().unwrap().rect;
    assert!((rect.width() as f32 - rect.height() as f32 * 4.0 / 3.0).abs() <= 1.0);
    assert_eq!(*h.ed().doc.image, h.original);
    h.set_ratio(Ratio::Wide);
    h.key(Modifiers::NONE, Key::Enter);
    h.key(Modifiers::NONE, Key::C);
    assert_eq!(h.ed().crop_ratio, Ratio::Wide);
    let full = h.ed().crop.as_ref().unwrap().rect;
    h.drag(pos2(full.x1 as f32, full.y1 as f32), pos2(95.0, 35.0));
    let rect = h.ed().crop.as_ref().unwrap().rect;
    assert!((rect.width() as f32 - rect.height() as f32 * 16.0 / 9.0).abs() <= 1.0);
    h.key(Modifiers::NONE, Key::Escape);
    h.key(Modifiers::NONE, Key::C);
    assert_eq!(h.ed().crop_ratio, Ratio::Wide);
    h.set_ratio(Ratio::Free);
    let full = h.ed().crop.as_ref().unwrap().rect;
    h.drag(pos2(full.x1 as f32, full.y1 as f32), pos2(100.0, 30.0));
    assert_eq!(h.ed().crop.as_ref().unwrap().rect, IRect::new(0, 0, 100, 30));
}

#[test]
fn choosing_or_repeating_a_preset_resets_to_the_whole_image() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    for ratio in Ratio::ALL {
        h.set_ratio(Ratio::Square);
        h.drag(pos2(140.0, 120.0), pos2(60.0, 40.0));
        assert!(h.ed().crop.as_ref().unwrap().rect.area() < 4000);
        for _ in 0..2 {
            h.set_ratio(ratio);
            let rect = h.ed().crop.as_ref().unwrap().rect;
            let (w, height) = match ratio {
                Ratio::Free | Ratio::Original | Ratio::Landscape => (160, 120),
                Ratio::Custom(_) => unreachable!(),
                Ratio::Square => (120, 120),
                Ratio::Photo => (160, 107),
                Ratio::PhotoPortrait => (80, 120),
                Ratio::Portrait => (90, 120),
                Ratio::Wide => (160, 90),
                Ratio::Tall => (68, 120),
            };
            assert_eq!(rect, IRect::from_size((160 - w) / 2, (120 - height) / 2, w, height));
            h.drag(pos2(rect.x1 as f32, rect.y1 as f32), pos2(rect.x0 as f32 + w as f32 * 0.55, rect.y0 as f32 + height as f32 * 0.35));
            assert!(h.ed().crop.as_ref().unwrap().rect.area() < rect.area());
        }
    }
    assert_eq!(*h.ed().doc.image, h.original);
    assert!(!h.ed().modified() && !h.ed().doc.can_undo());
}

#[test]
fn visible_fixed_presets_keep_ratio_during_asymmetric_corner_drags_and_new_frames() {
    for ratio in Ratio::ALL.into_iter().filter(|r| *r != Ratio::Free) {
        for index in [0, 2, 4, 6] {
            let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
            h.set_ratio(ratio);
            let full = h.ed().crop.as_ref().unwrap().rect;
            let corner = super::pointer::handles(super::ops::irect_to_rect(full))[index];
            let center = super::ops::irect_to_rect(full).center();
            let target = center + (corner - center) * vec2(0.2, 0.8);
            h.drag(corner, target);
            let rect = h.ed().crop.as_ref().unwrap().rect;
            let resolved = ratio.resolve(160, 120).unwrap();
            assert!((rect.width() as f32 - rect.height() as f32 * resolved).abs().min((rect.height() as f32 - rect.width() as f32 / resolved).abs()) <= 1.0);
            assert!(rect.area() < full.area());
            assert_eq!(h.ed().crop_ratio, ratio);
            assert!(h.ed().floating.is_none());
            assert_eq!(*h.ed().doc.image, h.original);
        }
    }
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.set_ratio(Ratio::Wide);
    h.drag(pos2(160.0, 105.0), pos2(80.0, 40.0));
    h.drag(pos2(145.0, 110.0), pos2(105.0, 80.0));
    let rect = h.ed().crop.as_ref().unwrap().rect;
    assert_eq!((rect.x1, rect.y1), (145, 110));
    assert!((rect.width() as f32 - rect.height() as f32 * 16.0 / 9.0).abs() <= 1.0);
    assert_eq!(*h.ed().doc.image, h.original);
}

#[test]
fn crop_preview_preserves_pixels_and_apply_extracts_one_undoable_region() {
    for ratio in Ratio::ALL {
        let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
        h.key(Modifiers::NONE, Key::C);
        assert_eq!(h.ed().tool, Tool::Crop);
        h.set_ratio(ratio);
        let rect = h.ed().crop.as_ref().unwrap().rect;
        h.drag(pos2(rect.x1 as f32, rect.y1 as f32), pos2(rect.x0 as f32 + rect.width() as f32 * 0.6, rect.y0 as f32 + rect.height() as f32 * 0.6));
        let rect = h.ed().crop.as_ref().unwrap().rect;
        assert!(rect.width() < 160 && rect.height() < 120);
        assert_eq!(*h.ed().doc.image, h.original);
        assert!(!h.ed().modified() && !h.ed().doc.can_undo() && h.ed().floating.is_none());
        let expected = crate::editor::ops::extract(&h.original, rect);
        h.key(Modifiers::NONE, Key::Enter);
        assert_eq!(*h.ed().doc.image, expected);
        assert!(h.ed().crop.is_none() && h.ed().doc.can_undo());
        h.key(Modifiers::COMMAND, Key::Z);
        assert_eq!(*h.ed().doc.image, h.original);
        assert!(!h.ed().doc.can_undo(), "crop must be one history entry");
        h.key(Modifiers::COMMAND, Key::Y);
        assert_eq!(*h.ed().doc.image, expected);
    }
}

#[test]
fn crop_corners_and_movement_work_at_zoom_and_high_dpi() {
    for ppp in [1.0, 1.5, 2.0] {
        for index in [0, 2, 4, 6] {
            let mut h = Harness::new(vec2(720.0, 540.0), ppp);
            h.key(Modifiers::NONE, Key::C);
            h.set_ratio(Ratio::Landscape);
            h.drag(pos2(160.0, 120.0), pos2(80.0, 60.0));
            h.drag(pos2(40.0, 30.0), pos2(80.0, 60.0));
            let from = h.ed().crop.as_ref().unwrap().rect;
            let corner = super::pointer::handles(super::ops::irect_to_rect(from))[index];
            let target = corner + (corner - super::ops::irect_to_rect(from).center()) * 0.5;
            h.drag(corner, target);
            let enlarged = h.ed().crop.as_ref().unwrap().rect;
            assert!(enlarged.area() > from.area(), "corner {index} at {ppp}x DPI must resize");
            let center = super::ops::irect_to_rect(enlarged).center();
            h.drag(center, center + vec2(300.0, 300.0));
            let moved = h.ed().crop.as_ref().unwrap().rect;
            assert_eq!((moved.width(), moved.height()), (enlarged.width(), enlarged.height()));
            assert_eq!((moved.x1, moved.y1), (160, 120));
            assert_eq!(*h.ed().doc.image, h.original);
        }
    }
}

#[test]
fn escape_restores_an_active_crop_drag_then_cancels_the_preview() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.key(Modifiers::NONE, Key::C);
    let from = h.ed().crop.as_ref().unwrap().rect;
    let start = h.screen(pos2(160.0, 120.0));
    h.frame(vec![Event::PointerMoved(start)]);
    h.button(start, true);
    let end = h.screen(pos2(100.0, 70.0));
    h.frame(vec![Event::PointerMoved(end)]);
    assert!(matches!(h.ed().drag, Some(Drag::Crop { .. })));
    assert_ne!(h.ed().crop.as_ref().unwrap().rect, from);
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(h.ed().crop.as_ref().unwrap().rect, from);
    h.button(end, false);
    h.key(Modifiers::NONE, Key::Escape);
    assert!(h.ed().crop.is_none() && h.ed().tool == Tool::Select);
    assert_eq!(*h.ed().doc.image, h.original);
    assert!(!h.ed().modified());
}

#[test]
fn crop_presets_are_visible_on_edit_entry_and_buttons_work_in_narrow_windows() {
    for width in [320.0, 420.0, 1000.0] {
        let mut h = Harness::new(vec2(width, 540.0), 1.0);
        assert_eq!(h.ed().tool, Tool::Select);
        for label in [crate::i18n::tr().crop_original, "1:1", "3:2", "2:3", "3:4", "4:3", "16:9", "9:16", crate::i18n::tr().crop_free] {
            let item = h.text_rect(label);
            assert!(item.left() >= 0.0 && item.right() < width && item.top() >= 48.0 && item.bottom() < h.app.canvas.top(), "ratio visible without a menu or scrolling: {label}: {item:?}");
        }
        h.set_ratio(Ratio::Wide);
        let rect = h.ed().crop.as_ref().unwrap().rect;
        let apply = h.text_rect(crate::i18n::tr().crop_apply);
        assert!(apply.right() < width);
        h.click(apply.center());
        assert_eq!(*h.ed().doc.image, crate::editor::ops::extract(&h.original, rect));
        h.key(Modifiers::NONE, Key::C);
        let cancel = h.text_rect(crate::i18n::tr().crop_cancel);
        assert!(cancel.right() < width);
        h.click(cancel.center());
        assert!(h.ed().crop.is_none());
    }
}

#[test]
fn crop_delete_and_cut_do_not_delete_pixels_and_switching_tools_discards_preview() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.key(Modifiers::NONE, Key::C);
    h.set_ratio(Ratio::Square);
    h.key(Modifiers::NONE, Key::Delete);
    h.frame(vec![Event::Cut]);
    assert_eq!(*h.ed().doc.image, h.original);
    assert!(h.ed().crop.is_some());
    h.key(Modifiers::NONE, Key::B);
    assert_eq!(h.ed().tool, Tool::Brush);
    assert!(h.ed().crop.is_none() && !h.ed().modified());
}

#[test]
fn save_applies_the_crop_before_the_existing_overwrite_confirmation() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.key(Modifiers::NONE, Key::C);
    h.set_ratio(Ratio::Tall);
    let rect = h.ed().crop.as_ref().unwrap().rect;
    h.key(Modifiers::COMMAND, Key::S);
    assert!(matches!(h.app.dialog, Some(Dialog::Overwrite { .. })));
    assert!(h.ed().crop.is_none());
    assert_eq!(*h.ed().doc.image, crate::editor::ops::extract(&h.original, rect));
}

#[test]
fn existing_selection_can_seed_crop_and_the_legacy_crop_shortcut_still_works() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    let rect = IRect::new(20, 15, 120, 95);
    h.app.editor.as_mut().unwrap().sel = Some(rect);
    h.key(Modifiers::NONE, Key::C);
    assert_eq!(h.ed().crop.as_ref().unwrap().rect, crop::fit(rect, Ratio::Original.resolve(160, 120)));
    assert!(h.ed().sel.is_none());
    h.key(Modifiers::NONE, Key::Escape);
    h.app.editor.as_mut().unwrap().sel = Some(rect);
    h.frame(vec![Event::ModifiersChanged(Modifiers::COMMAND | Modifiers::SHIFT), Event::Cut]);
    assert_eq!(*h.ed().doc.image, crate::editor::ops::extract(&h.original, rect));
}

#[test]
fn ordinary_selection_handles_still_lift_pixels_instead_of_adjusting_crop() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.app.editor.as_mut().unwrap().sel = Some(IRect::new(40, 30, 120, 90));
    h.drag(pos2(120.0, 90.0), pos2(140.0, 100.0));
    let floating = h.ed().floating.as_ref().expect("ordinary Select keeps its pixel transform behavior");
    assert_eq!(floating.rect, Rect::from_min_max(pos2(40.0, 30.0), pos2(140.0, 100.0)));
    assert!(h.ed().crop.is_none());
    h.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(*h.ed().doc.image, h.original);
}

#[test]
fn rotating_or_resizing_during_crop_clears_the_obsolete_frame() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    h.key(Modifiers::NONE, Key::C);
    h.set_ratio(Ratio::Portrait);
    h.key(Modifiers::COMMAND, Key::R);
    assert!(h.ed().crop.is_none());
    assert_eq!(h.ed().doc.image.dimensions(), (120, 160));
    h.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(*h.ed().doc.image, h.original);
    h.key(Modifiers::NONE, Key::C);
    h.app.with_editor(|app, ed| app.edit_resize(ed, 80, 60));
    assert!(h.ed().crop.is_none());
    assert_eq!(h.ed().doc.image.dimensions(), (80, 60));
}

#[test]
fn toolbar_menu_keys_do_not_apply_cancel_or_move_the_crop_preview() {
    for key in [Key::ArrowRight, Key::Enter, Key::Escape] {
        let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
        h.set_ratio(Ratio::Square);
        let rect = h.ed().crop.as_ref().unwrap().rect;
        // Rotate follows Undo, Redo, a separator, Select, Crop and Resize.
        h.click(pos2(205.0, 24.0));
        assert!(h.ctx.any_popup_open());
        h.key(Modifiers::NONE, key);
        assert_eq!(h.ed().crop.as_ref().expect("menu keys must not apply or cancel crop").rect, rect);
        assert_eq!(*h.ed().doc.image, h.original);
    }
}

#[test]
fn entering_crop_commits_floating_pixels_and_crop_is_a_separate_history_step() {
    let mut h = Harness::new(vec2(1000.0, 700.0), 1.0);
    let source = IRect::new(20, 20, 60, 50);
    h.app.with_editor(|app, ed| {
        ed.sel = Some(source);
        app.lift(ed);
        ed.floating.as_mut().unwrap().rect = Rect::from_min_max(pos2(60.0, 40.0), pos2(120.0, 85.0));
    });
    h.key(Modifiers::NONE, Key::C);
    assert!(h.ed().floating.is_none());
    assert_eq!(h.ed().crop.as_ref().unwrap().rect, IRect::new(60, 40, 120, 85));
    let composed = (*h.ed().doc.image).clone();
    assert_ne!(composed, h.original);
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(*h.ed().doc.image, composed);
    h.key(Modifiers::NONE, Key::C);
    h.set_ratio(Ratio::Square);
    let rect = h.ed().crop.as_ref().unwrap().rect;
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(*h.ed().doc.image, crate::editor::ops::extract(&composed, rect));
    h.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(*h.ed().doc.image, composed);
    h.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(*h.ed().doc.image, h.original);
    assert!(!h.ed().doc.can_undo());
}

#[test]
fn straighten_track_is_visible_and_draggable_in_both_themes() {
    for theme in [egui::ThemePreference::Dark, egui::ThemePreference::Light] {
        let mut h = Harness::new(vec2(840., 600.), 1.25);
        h.ctx.set_theme(theme);
        h.key(Modifiers::NONE, Key::C);
        h.frame(vec![]);
        let palette = crate::ui::theme::palette(&h.ctx);
        let row = h.text_rect(crate::i18n::tr().straighten);
        let output = h.frame(vec![]);
        let rail = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(r) if r.rect.width() >= 100.0 && r.rect.height() <= 6.0
                && r.rect.height() >= 3.0 && row.y_range().contains(r.rect.center().y) => Some(r),
            _ => None,
        }).expect("visible horizontal track beside the straighten label");
        assert!(rail.fill.is_opaque() && crate::ui::theme::contrast(rail.fill, palette.surface) >= 3.0);
        let center = rail.rect.center();
        h.frame(vec![Event::PointerMoved(center)]);
        h.button(center, true);
        for (x, expected) in [(rail.rect.left(), -45.0), (rail.rect.right(), 45.0), (center.x, 0.0)] {
            h.frame(vec![Event::PointerMoved(pos2(x, center.y))]);
            assert_eq!(h.ed().crop.as_ref().unwrap().angle, expected);
        }
        h.button(center, false);
        // 半程仍可精调小角度，左右对称。
        h.click(center + vec2(30.0, 0.0));
        let small = h.ed().crop.as_ref().unwrap().angle;
        assert!((1.0..=5.0).contains(&small));
        h.click(center - vec2(30.0, 0.0));
        assert_eq!(h.ed().crop.as_ref().unwrap().angle, -small);
    }
}

#[test]
fn straighten_and_custom_ratio_preview_apply_and_undo_together() {
    for width in [320.0, 1000.0] {
        let mut h = Harness::new(vec2(width, 600.0), 1.0);
        h.set_ratio(Ratio::Custom([21, 9]));
        let swap = h.text_rect(crate::i18n::tr().crop_swap);
        h.click(swap.center());
        assert_eq!(h.app.settings.custom_crop, [9, 21]);
        let before = h.ed().crop.as_ref().unwrap().rect;
        let plus = h.text_rect("+1°");
        h.click(plus.center());
        assert_eq!(h.ed().crop.as_ref().unwrap().angle, 1.0);
        assert_eq!(*h.ed().doc.image, h.original);
        let reset = h.text_rect(crate::i18n::tr().reset_angle);
        h.click(reset.center());
        assert_eq!(h.ed().crop.as_ref().unwrap().rect, before);
        h.click(plus.center());
        let rect = h.ed().crop.as_ref().unwrap().rect;
        let expected = crate::editor::straighten::render(&h.original, rect, 1.0);
        h.key(Modifiers::NONE, Key::Enter);
        assert_eq!(*h.ed().doc.image, expected);
        h.key(Modifiers::COMMAND, Key::Z);
        assert_eq!(*h.ed().doc.image, h.original);
        h.key(Modifiers::COMMAND, Key::Y);
        assert_eq!(*h.ed().doc.image, expected);
    }
}
