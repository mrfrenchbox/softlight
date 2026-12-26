//! What is typed in a field of the window, through egui's own frames: a
//! name is one step, whatever is pressed or dragged to leave its field.

use egui::{Key, Modifiers, Rect, Sense, TextEdit};

use super::screen::Screen;
use super::*;
use crate::fixture_change::rename;

/// Where the fields and the square are.
const SURFACE_FIELD: Pos2 = Pos2::new(50.0, 15.0);
const FIXTURE_FIELD: Pos2 = Pos2::new(50.0, 55.0);
const SQUARE: Pos2 = Pos2::new(50.0, 95.0);

/// Two fields (a surface's name, patch fixture 3's) and a square to drag a
/// surface by.
fn window() -> Screen {
    let bench = Bench::demo();
    let bar = bench.element(3);
    let mut typed = bench.show.elements[bar].name.clone();
    Screen::new(bench, Vec2::new(400.0, 300.0), move |ui, Bench { show, patch, .. }| {
        let around = |at: Pos2| Rect::from_center_size(at, Vec2::new(90.0, 24.0));
        ui.put(around(SURFACE_FIELD), TextEdit::singleline(&mut show.surfaces[0].name));
        if ui.put(around(FIXTURE_FIELD), TextEdit::singleline(&mut typed)).changed() {
            rename(show, patch, bar, &typed);
        }
        let square = ui.allocate_rect(around(SQUARE), Sense::drag());
        show.surfaces[1].shape.translate(square.drag_delta() / 100.0);
    })
}

/// A click in the field at `at`, then `letters` one by one.
fn write_in(window: &mut Screen, at: Pos2, letters: &str) {
    window.click_at(at, Modifiers::NONE);
    window.write(letters);
}

#[test]
fn a_fixture_s_name_typed_letter_by_letter_is_one_step() {
    let mut window = window();
    let before = window.bench.saved();
    write_in(&mut window, FIXTURE_FIELD, " cour");
    let name = &window.bench.show.elements[window.bench.element(3)].name;
    assert!(name.ends_with("cour") && window.bench.fixture(3).name == *name, "{name}: at each letter");
    assert_eq!(window.bench.history.next_undo(), None, "no step while it is typed");
    window.tap(Key::Enter);
    assert_eq!(window.bench.history.next_undo(), Some("Nom du projecteur"));
    assert!(done(&window.bench.undo()));
    assert_eq!(window.bench.saved(), before, "the whole name");
    assert_eq!(window.bench.history.next_undo(), None);
}

#[test]
fn a_name_typed_then_a_drag_elsewhere_are_two_steps() {
    for (field, label) in [(SURFACE_FIELD, "Nom de la surface"), (FIXTURE_FIELD, "Nom du projecteur")] {
        let mut window = window();
        let before = window.bench.saved();
        write_in(&mut window, field, " cour");
        let typed = window.bench.saved();
        window.button(SQUARE, true, Modifiers::NONE);
        assert_eq!(window.bench.history.next_undo(), Some(label), "the field is left as soon as something else is pressed");
        assert!(!window.ctx.egui_wants_keyboard_input(), "and the keyboard is free: the scenes' keys work");
        window.button(SQUARE + Vec2::new(60.0, 40.0), false, Modifiers::NONE);
        assert_ne!(window.bench.saved(), typed, "dragged");
        assert!(done(&window.bench.undo()));
        assert_eq!(window.bench.saved(), typed, "{label}: the drag alone");
        assert!(done(&window.bench.undo()));
        assert_eq!(window.bench.saved(), before);
    }
}

#[test]
fn a_patch_change_is_a_step_at_once_whatever_is_held() {
    let mut window = window();
    window.button(SQUARE, true, Modifiers::NONE);
    window.bench.patch.apply(sl_show::Command::SetAddress(FixtureId(1), None)).unwrap();
    window.frame(Vec::new());
    assert_eq!(window.bench.history.next_undo(), Some("Adresse DMX"), "the button still held");
}
