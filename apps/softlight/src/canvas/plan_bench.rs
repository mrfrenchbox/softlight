//! The plan run frame by frame, without any window, for the tests that
//! press, drag and click on it. Only for tests.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2};

use super::CanvasState;
use crate::model::Show;

/// The plan's place on the screen.
pub(super) const VIEW: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1200.0, 800.0) };

/// The plan of `show`, as the window keeps it from one frame to the next.
pub(super) struct Plan {
    ctx: egui::Context,
    pub show: Show,
    pub state: CanvasState,
    /// The clock of the last frame, in seconds.
    pub time: f64,
    /// The keys held.
    pub held: Modifiers,
}

impl Plan {
    pub fn new(show: Show) -> Self {
        let mut plan = Self { ctx: egui::Context::default(), show, state: CanvasState::default(), time: 0.0, held: Modifiers::NONE };
        plan.frame(Vec::new());
        plan
    }

    pub fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.03;
        let events = [vec![Event::ModifiersChanged(self.held)], events].concat();
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(VIEW), ..Default::default() };
        let layers = crate::layers::Layers::default();
        self.ctx.run_ui(input, |ui| super::canvas(ui, &mut self.show, &mut self.state, &layers)).textures_delta.clear();
    }

    /// Where a point of the stage is on the screen.
    pub fn at(&self, p: Pos2) -> Pos2 {
        self.state.transform.unwrap().to_screen(p)
    }

    pub fn point(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
    }

    pub fn press(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
        self.point(at);
        self.frame(vec![Event::PointerButton { pos: at, button, pressed, modifiers: self.held }]);
    }

    pub fn click(&mut self, at: Pos2, button: PointerButton) {
        self.press(at, button, true);
        self.press(at, button, false);
    }

    /// The button pressed at `from`, dragged to `to`, and let go there.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.press(from, PointerButton::Primary, true);
        self.press(from + (to - from) / 2.0, PointerButton::Primary, true);
        self.press(to, PointerButton::Primary, false);
    }
}

/// Two quads of 2 × 2 m on an empty stage, at 1 and 5 m, in the Surfaces
/// tab.
pub(super) fn two_quads() -> Show {
    use crate::surfaces::{Shape, Surface};
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let quad = |x: f32| Shape::Quad([(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)].map(|(right, down)| Pos2::new(x, 1.0) + Vec2::new(right, down)));
    show.add_surface(Surface::new("A", quad(1.0)));
    show.add_surface(Surface::new("B", quad(5.0)));
    show.tab = crate::model::Tab::Surfaces;
    show.focus = crate::model::Focus::Fixtures;
    show
}
