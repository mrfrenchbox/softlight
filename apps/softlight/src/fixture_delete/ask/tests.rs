//! The question in frames run without a window: when Enter answers,
//! what cancels, a request while it is open, a show that changed under it,
//! and the Patch view's request.

use super::*;
use crate::model::Kind;

#[test]
fn enter_answers_only_a_question_already_seen_and_a_cancel_wins() {
    assert_eq!(answer(false, false, true, false), None, "the Enter that asked does not answer");
    assert_eq!(answer(true, false, true, false), Some(Choice::Delete));
    assert_eq!(answer(false, true, false, false), Some(Choice::Delete), "a click always answers");
    assert_eq!(answer(false, false, false, true), Some(Choice::Cancel));
    assert_eq!(answer(true, false, true, true), Some(Choice::Cancel), "Escape with Enter: nothing deleted");
    assert_eq!(answer(true, false, false, false), None, "waiting");
}

/// One frame; each key pressed is let go in the same frame.
fn frame(ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, ask: bool, events: Vec<egui::Event>) -> Served {
    let releases: Vec<egui::Event> = events.iter().filter_map(|e| if let egui::Event::Key { key, .. } = e { Some(released(*key)) } else { None }).collect();
    held_frame(ctx, show, patch, ask, events.into_iter().chain(releases).collect())
}

/// One frame with exactly these events (a key pressed stays down).
fn held_frame(ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, ask: bool, events: Vec<egui::Event>) -> Served {
    let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
    let mut served = Served::default();
    let mut output = ctx.run_ui(input, |ui| served = serve(ui.ctx(), show, patch, ask));
    output.textures_delta.clear();
    served
}

fn pressed(key: Key, repeat: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat, modifiers: egui::Modifiers::NONE }
}

fn released(key: Key) -> egui::Event {
    egui::Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }
}

fn key(key: Key) -> egui::Event {
    pressed(key, false)
}

fn demo() -> (Show, sl_show::Show) {
    (Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux")), sl_show::Show::new())
}

#[test]
fn the_question_waits_for_enter_then_deletes() {
    let (mut show, mut patch) = demo();
    let ctx = egui::Context::default();
    let count = show.elements.len();
    request(&ctx, [0, 3, 3]);
    let first = frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    assert_eq!((first.message, show.elements.len()), (None, count), "asked, nothing deleted by the Enter that asked");
    assert!(asking(&ctx));
    assert!(ctx.memory(|m| m.focused().is_some()), "« Supprimer » has the focus");
    let answered = frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    assert_eq!(show.elements.len(), count - 2);
    assert!(answered.deleted && answered.message.is_some_and(|(line, error)| line.contains("2 projecteurs supprimés") && !error));
    assert!(!asking(&ctx));
    assert_eq!(frame(&ctx, &mut show, &mut patch, true, Vec::new()), Served::default(), "the question is gone");
}

#[test]
fn a_held_enter_repeating_deletes_nothing() {
    let (mut show, mut patch) = demo();
    let ctx = egui::Context::default();
    let count = show.elements.len();
    request(&ctx, [0]);
    // The Enter that asked, held down: it repeats.
    held_frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    for _ in 0..3 {
        held_frame(&ctx, &mut show, &mut patch, true, vec![pressed(Key::Enter, true)]);
    }
    assert_eq!(show.elements.len(), count, "repeats of the Enter that asked");
    assert!(asking(&ctx));
    held_frame(&ctx, &mut show, &mut patch, true, vec![released(Key::Enter)]);
    frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    assert_eq!(show.elements.len(), count - 1, "a new press answers");
}

#[test]
fn enter_on_another_widget_of_the_question_deletes_nothing() {
    for tabs in 1..=2 {
        let (mut show, mut patch) = demo();
        let ctx = egui::Context::default();
        let count = show.elements.len();
        request(&ctx, [0]);
        frame(&ctx, &mut show, &mut patch, true, Vec::new());
        for _ in 0..tabs {
            frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Tab)]);
        }
        frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
        assert_eq!(show.elements.len(), count, "{tabs} Tab: the focus left « Supprimer »");
    }
}

#[test]
fn escape_deletes_nothing_and_without_the_question_it_is_at_once() {
    let (mut show, mut patch) = demo();
    let ctx = egui::Context::default();
    let count = show.elements.len();
    request(&ctx, [1]);
    frame(&ctx, &mut show, &mut patch, true, Vec::new());
    frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Escape), key(Key::Enter)]);
    assert_eq!(show.elements.len(), count, "Escape wins");
    assert_eq!(frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]), Served::default(), "nothing waits any more");
    request(&ctx, [1]);
    let at_once = frame(&ctx, &mut show, &mut patch, false, Vec::new());
    assert!(at_once.deleted && show.elements.len() == count - 1);
}

#[test]
fn a_request_while_the_question_is_open_is_dropped() {
    let (mut show, mut patch) = demo();
    let ctx = egui::Context::default();
    let count = show.elements.len();
    request(&ctx, [0]);
    frame(&ctx, &mut show, &mut patch, true, Vec::new());
    request(&ctx, [1, 2, 3]);
    frame(&ctx, &mut show, &mut patch, true, Vec::new());
    frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    assert_eq!(show.elements.len(), count - 1, "only the fixture asked about");
}

#[test]
fn a_show_changed_under_the_question_deletes_nothing() {
    let (mut show, mut patch) = demo();
    let ctx = egui::Context::default();
    let count = show.elements.len();
    request(&ctx, [0]);
    frame(&ctx, &mut show, &mut patch, true, Vec::new());
    // Same name, but it drives another patch fixture now.
    show.elements[0].fixture = Some(77);
    let served = frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    assert!(served.message.is_some_and(|(line, error)| line.contains("a changé") && error));
    assert_eq!(show.elements.len(), count);
}

#[test]
fn a_refusal_is_said_at_once_without_a_question() {
    let (mut show, mut patch) = demo();
    let ctx = egui::Context::default();
    show.mode = crate::model::Mode::Live;
    request(&ctx, [0]);
    let refused = frame(&ctx, &mut show, &mut patch, true, Vec::new());
    assert!(refused.message.is_some_and(|(line, error)| line.contains("Live") && error));
    assert!(!asking(&ctx));
    assert_eq!(frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]), Served::default());
}

#[test]
fn the_patch_view_asks_the_same_question_and_deletes_from_both() {
    let (mut show, mut patch) = demo();
    let bar = sl_show::Fixture { id: FixtureId(1), name: "Barre patchée".to_owned(), fixture_type: sl_show::builtin::RGB, mode: 0, address: Some(sl_show::Address { universe: 1, channel: 1 }), position: sl_show::Position::default() };
    crate::patch_bridge::add(&mut show, &mut patch, vec![bar], Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
    let ctx = egui::Context::default();
    let count = show.elements.len();
    request_from_patch(&ctx, [FixtureId(1)]);
    frame(&ctx, &mut show, &mut patch, true, Vec::new());
    assert!(asking(&ctx), "the same question");
    let served = frame(&ctx, &mut show, &mut patch, true, vec![key(Key::Enter)]);
    assert!(served.deleted);
    assert_eq!(show.elements.len(), count - 1, "off the plan");
    assert!(patch.patch().fixtures.is_empty(), "out of the patch");
}
