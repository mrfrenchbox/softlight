//! A panel of the window for tests, drawn frame after frame without any
//! window: the undo history around it as the application has it
//! (`frame_begins`, `frame_ends`), its texts read back and clicked on, its
//! fields typed in. For the fixtures' card, the Patch view and what is
//! typed in a field (`typing.rs`).

use super::*;
use egui::{Event, Key, Modifiers, PointerButton, Rect, Ui};

/// A panel drawing the bench's show.
type Draw = Box<dyn FnMut(&mut Ui, &mut Bench)>;

/// The panel, and the show it draws and changes.
pub struct Screen {
    pub ctx: egui::Context,
    pub bench: Bench,
    size: Vec2,
    draw: Draw,
    time: f64,
}

impl Screen {
    /// `draw` in a panel of `size` points, drawn once.
    pub fn new(bench: Bench, size: Vec2, draw: impl FnMut(&mut Ui, &mut Bench) + 'static) -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut screen = Self { ctx, bench, size, draw: Box::new(draw), time: 0.0 };
        screen.frame(Vec::new());
        screen
    }

    /// One frame, with what the keyboard and the mouse did.
    pub fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.03;
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), ..Default::default() };
        let (bench, draw) = (&mut self.bench, &mut self.draw);
        let mut output = self.ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            bench.history.frame_begins(&ctx, &mut bench.show, &mut bench.patch, &[]);
            draw(ui, bench);
            bench.history.frame_ends(&ctx, &mut bench.show, &mut bench.patch, &[]);
        });
        output.textures_delta.clear();
        output
    }

    /// Every text shown and where, top to bottom.
    fn placed(&mut self) -> Vec<(String, Rect)> {
        let mut texts = crate::off_screen::texts_in(&self.frame(Vec::new()));
        texts.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        texts
    }

    /// Every text shown, top to bottom.
    pub fn texts(&mut self) -> Vec<String> {
        self.placed().into_iter().map(|(text, _)| text).collect()
    }

    /// Whether a text shown holds `text`.
    pub fn says(&mut self, text: &str) -> bool {
        self.texts().iter().any(|t| t.contains(text))
    }

    /// A click on the lowest text that is `text`.
    pub fn click(&mut self, text: &str) {
        self.click_with(text, Modifiers::NONE);
    }

    /// The same, with these keys held.
    pub fn click_with(&mut self, text: &str, modifiers: Modifiers) {
        let texts = self.placed();
        let at = texts.iter().rfind(|(whole, _)| whole == text).map(|(_, area)| area.center());
        self.click_at(at.unwrap_or_else(|| panic!("« {text} » not drawn: {texts:?}")), modifiers);
    }

    /// A click on the text that is `text` in the row of the lowest one that
    /// is `row`.
    pub fn click_in_row(&mut self, row: &str, text: &str) {
        let texts = self.placed();
        let line = texts.iter().rfind(|(whole, _)| whole == row).map(|(_, area)| area.center().y);
        let at = texts.iter().find(|(whole, area)| whole == text && line.is_some_and(|y| area.y_range().contains(y))).map(|(_, area)| area.center());
        self.click_at(at.unwrap_or_else(|| panic!("« {text} » not drawn in the row of « {row} »: {texts:?}")), Modifiers::NONE);
    }

    pub fn click_at(&mut self, at: Pos2, modifiers: Modifiers) {
        self.frame(vec![Event::ModifiersChanged(modifiers)]);
        for pressed in [true, false] {
            self.button(at, pressed, modifiers);
        }
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// The pointer comes to `at`, then its button goes down or up there,
    /// with these keys held.
    pub fn button(&mut self, at: Pos2, pressed: bool, modifiers: Modifiers) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers }]);
    }

    /// Letters one by one, in the field that has the keyboard.
    pub fn write(&mut self, letters: &str) {
        for letter in letters.chars() {
            self.frame(vec![Event::Text(letter.to_string())]);
        }
    }

    pub fn tap(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
        }
    }

    /// Selects the plan's fixtures driving these fixtures of the patch.
    pub fn select(&mut self, ids: &[u32]) {
        self.bench.show.focus = Focus::Fixtures;
        self.bench.show.selection = ids.iter().map(|id| self.bench.element(*id)).collect();
        self.frame(Vec::new());
    }

    /// Where fixture `id` of the patch is: « 1.004 ».
    pub fn place(&self, id: u32) -> String {
        self.bench.fixture(id).address.map_or_else(|| "nulle part".to_owned(), crate::fixture_change::place_text)
    }
}
