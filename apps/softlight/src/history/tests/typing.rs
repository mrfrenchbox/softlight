//! What is typed in a field of the window, through egui's own frames: a
//! name is one step, whatever is pressed or dragged to leave its field.

use super::*;
use crate::fixture_change::rename;

/// A window with two fields (a surface's name, patch fixture 3's) and a
/// square to drag a surface by, frame after frame, as the application
/// draws its own between `frame_begins` and `frame_ends`.
struct Window {
    ctx: egui::Context,
    bench: Bench,
    /// The plan's fixture driving patch fixture 3, and what its field holds.
    bar: usize,
    typed: String,
    time: f64,
}

/// Where the fields and the square are.
const SURFACE_FIELD: Pos2 = Pos2::new(50.0, 15.0);
const FIXTURE_FIELD: Pos2 = Pos2::new(50.0, 55.0);
const SQUARE: Pos2 = Pos2::new(50.0, 95.0);

impl Window {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let bench = Bench::demo();
        let bar = bench.show.elements.iter().position(|e| e.fixture == Some(3)).unwrap();
        let typed = bench.show.elements[bar].name.clone();
        let mut window = Self { ctx, bench, bar, typed, time: 0.0 };
        window.frame(Vec::new());
        window
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.03;
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
        let (bench, bar, typed) = (&mut self.bench, self.bar, &mut self.typed);
        let mut output = self.ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            let Bench { show, patch, history } = bench;
            history.frame_begins(&ctx, show, patch, &[]);
            let around = |at: Pos2| egui::Rect::from_center_size(at, Vec2::new(90.0, 24.0));
            ui.put(around(SURFACE_FIELD), egui::TextEdit::singleline(&mut show.surfaces[0].name));
            if ui.put(around(FIXTURE_FIELD), egui::TextEdit::singleline(typed)).changed() {
                rename(show, patch, bar, typed);
            }
            let square = ui.allocate_rect(around(SQUARE), egui::Sense::drag());
            show.surfaces[1].shape.translate(square.drag_delta() / 100.0);
            history.frame_ends(&ctx, show, patch, &[]);
        });
        output.textures_delta.clear();
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]);
    }

    /// A click in the field at `at`, then `letters` one by one.
    fn write(&mut self, at: Pos2, letters: &str) {
        self.button(at, true);
        self.button(at, false);
        for letter in letters.chars() {
            self.frame(vec![egui::Event::Text(letter.to_string())]);
        }
    }

    /// Everything saved.
    fn saved(&mut self) -> (String, sl_show::ShowData) {
        self.bench.saved()
    }
}

#[test]
fn a_fixture_s_name_typed_letter_by_letter_is_one_step() {
    let mut window = Window::new();
    let before = window.saved();
    window.write(FIXTURE_FIELD, " cour");
    let name = &window.bench.show.elements[window.bar].name;
    assert!(name.ends_with("cour") && window.bench.patch.patch().fixture(FixtureId(3)).is_some_and(|f| f.name == *name), "{name}: at each letter");
    assert_eq!(window.bench.history.next_undo(), None, "no step while it is typed");
    let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    window.frame(vec![enter(true)]);
    window.frame(vec![enter(false)]);
    assert_eq!(window.bench.history.next_undo(), Some("Nom du projecteur"));
    assert!(done(&window.bench.undo()));
    assert_eq!(window.saved(), before, "the whole name");
    assert_eq!(window.bench.history.next_undo(), None);
}

#[test]
fn a_name_typed_then_a_drag_elsewhere_are_two_steps() {
    for (field, label) in [(SURFACE_FIELD, "Nom de la surface"), (FIXTURE_FIELD, "Nom du projecteur")] {
        let mut window = Window::new();
        let before = window.saved();
        window.write(field, " cour");
        let typed = window.saved();
        window.button(SQUARE, true);
        assert_eq!(window.bench.history.next_undo(), Some(label), "the field is left as soon as something else is pressed");
        assert!(!window.ctx.egui_wants_keyboard_input(), "and the keyboard is free: the scenes' keys work");
        window.button(SQUARE + Vec2::new(60.0, 40.0), false);
        assert_ne!(window.saved(), typed, "dragged");
        assert!(done(&window.bench.undo()));
        assert_eq!(window.saved(), typed, "{label}: the drag alone");
        assert!(done(&window.bench.undo()));
        assert_eq!(window.saved(), before);
    }
}

#[test]
fn a_patch_change_is_a_step_at_once_whatever_is_held() {
    let mut window = Window::new();
    window.button(SQUARE, true);
    window.bench.patch.apply(sl_show::Command::SetAddress(FixtureId(1), None)).unwrap();
    window.frame(Vec::new());
    assert_eq!(window.bench.history.next_undo(), Some("Adresse DMX"), "the button still held");
}
