//! The banks clicked and dragged, frame by frame, without any window.

use std::path::Path;

use egui::{Event, Modifiers, PointerButton, Pos2};

use super::*;
use crate::model::{Mode, Show};

struct Panel {
    ctx: egui::Context,
    show: Show,
    time: f64,
}

impl Panel {
    /// The demonstration show: 5 scenes, 4 cues each in its column.
    fn demo() -> Self {
        let mut panel = Self { ctx: egui::Context::default(), show: Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux")), time: 0.0 };
        panel.frame(Vec::new());
        panel
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.03;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1300.0, 400.0));
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
        let mut output = self.ctx.run_ui(input, |ui| bottom_panel(ui, &mut self.show));
        output.textures_delta.clear();
        output
    }

    /// Where a text holding `text` is drawn.
    fn place_of(&mut self, text: &str) -> Pos2 {
        fn find(shape: &egui::Shape, text: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(text) => Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(list) => list.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        let output = self.frame(Vec::new());
        output.shapes.iter().find_map(|s| find(&s.shape, text)).unwrap_or_else(|| panic!("« {text} » not drawn"))
    }

    fn button(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE }]);
    }

    fn click(&mut self, at: Pos2) {
        // Long enough after the last one not to be a double-click.
        self.time += 1.0;
        self.button(at, PointerButton::Primary, true);
        self.button(at, PointerButton::Primary, false);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.time += 1.0;
        self.button(from, PointerButton::Primary, true);
        self.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.button(to, PointerButton::Primary, false);
    }

    fn at(&self, cue: usize) -> Option<(usize, usize)> {
        self.show.cell(Clip::Cue(cue)).map(|c| (c.column, c.row))
    }
}

/// One line down, in the same column.
const DOWN: Vec2 = Vec2::new(0.0, CELL_HEIGHT + GAP);

#[test]
fn a_click_starts_a_cue_in_place_of_the_one_above() {
    let mut panel = Panel::demo();
    panel.show.move_cell(Clip::Cue(1), 0, 1);
    let (first, second) = (panel.place_of("Flash"), panel.place_of("Wash"));
    panel.click(first);
    assert!(panel.show.cue_running(0));
    panel.click(second);
    assert_eq!((panel.show.cue_running(0), panel.show.cue_running(1)), (false, true));
    panel.click(second);
    assert!(!panel.show.cue_running(1));
}

#[test]
fn a_cue_dragged_to_an_empty_cell_stays_there_and_does_not_start() {
    let mut panel = Panel::demo();
    let from = panel.place_of("Flash");
    panel.drag(from, from + DOWN);
    assert_eq!(panel.at(0), Some((0, 1)));
    assert!(!panel.show.cue_running(0));
    let other = panel.place_of("Wash");
    panel.drag(from + DOWN, other);
    assert_eq!((panel.at(0), panel.at(1)), (Some((1, 0)), Some((0, 1))), "they change places");
}

#[test]
fn in_live_nothing_is_moved_by_a_slip() {
    let mut panel = Panel::demo();
    panel.show.mode = Mode::Live;
    let from = panel.place_of("Flash");
    panel.drag(from, from + DOWN);
    assert_eq!(panel.at(0), Some((0, 0)));
}

#[test]
fn a_cue_is_never_dropped_among_the_scenes() {
    let mut panel = Panel::demo();
    let cells: Vec<_> = panel.show.scenes.iter().map(|s| s.cell).collect();
    let (from, scene) = (panel.place_of("Flash"), panel.place_of("Final"));
    panel.drag(from, scene + DOWN);
    assert_eq!(panel.at(0), Some((0, 0)));
    assert_eq!(panel.show.scenes.iter().map(|s| s.cell).collect::<Vec<_>>(), cells);
}

#[test]
fn a_held_cue_plays_only_while_its_cell_is_pressed() {
    let mut panel = Panel::demo();
    panel.show.cues[0].trigger = TriggerMode::Held;
    let at = panel.place_of("Flash");
    panel.button(at, PointerButton::Primary, true);
    assert!(panel.show.cue_running(0));
    panel.button(at, PointerButton::Primary, false);
    assert!(!panel.show.cue_running(0));
}

#[test]
fn a_click_on_a_scene_launches_it_and_its_place_can_change() {
    let mut panel = Panel::demo();
    let last = panel.place_of("Final");
    panel.click(last);
    assert_eq!(panel.show.current_scene, Some(4));
    panel.drag(last, last + DOWN);
    assert_eq!(panel.show.cell(Clip::Scene(4)).map(|c| c.row), Some(5));
}

#[test]
fn the_timeline_takes_the_cues_place_and_the_scenes_stay() {
    let mut panel = Panel::demo();
    let button = panel.place_of("Timeline");
    panel.click(button);
    assert!(panel.show.bank_view.timeline);
    panel.place_of("Final");
    panel.place_of("Timeline de la scène");
    let back = panel.place_of("Banques");
    panel.click(back);
    panel.place_of("Flash");
}

#[test]
fn a_right_click_opens_the_cue_in_the_inspector_without_starting_it() {
    let mut panel = Panel::demo();
    let at = panel.place_of("Wash");
    panel.button(at, PointerButton::Secondary, true);
    panel.button(at, PointerButton::Secondary, false);
    assert_eq!((panel.show.focus, panel.show.cue_running(1), panel.show.bank_view.timeline), (Focus::Cue(1), false, false));
}

#[test]
fn another_bank_shows_its_own_cells() {
    let mut panel = Panel::demo();
    panel.show.add_bank();
    let output = panel.frame(Vec::new());
    let drawn = |text: &str| output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(text)));
    assert!(drawn("Banque 2") && !drawn("Final") && !drawn("Flash"));
}
