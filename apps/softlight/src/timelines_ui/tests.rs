//! The panel drawn without a window: it never changes a timeline by
//! itself, and a click does what it says.

use super::*;
use crate::show_timeline::Plays;
use crate::state::{Place, Setting, Value};
use std::path::Path;

fn show() -> Show {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.new_timeline();
    let timeline = &mut show.timelines[0];
    timeline.add_block(0.0, 16.0, 0, Plays::Scene(0));
    timeline.add_block(8.0, 4.0, 1, Plays::Cue(0));
    timeline.add_block(32.0, 200.0, 2, Plays::Clip { surface: 0, media: 0 });
    timeline.set_key(Setting::FixtureIntensity(0), 4.0, Value::Number(0.123_456));
    timeline.set_key(Setting::FixtureIntensity(0), 40.0, Value::Number(1.0));
    timeline.add_marker(16.0, "Refrain".to_owned());
    show
}

/// Draws one frame of 1200 × 400 with `events`.
fn draw(ctx: &egui::Context, show: &mut Show, state: &mut TimelinesPanel, events: Vec<egui::Event>) {
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 400.0))), events, ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| panel(ui, show, state));
    output.textures_delta.clear();
}

fn click(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

#[test]
fn drawing_it_changes_nothing() {
    let ctx = egui::Context::default();
    let (mut show, mut state) = (show(), TimelinesPanel::default());
    let before = show.timelines.clone();
    for _ in 0..3 {
        draw(&ctx, &mut show, &mut state, Vec::new());
    }
    state.selected = Some(1);
    show.start_timeline(0, 0.0);
    draw(&ctx, &mut show, &mut state, Vec::new());
    assert_eq!(show.timelines, before);
}

#[test]
fn a_block_is_dragged_in_edit_and_stays_in_live() {
    for (mode, moves) in [(crate::model::Mode::Edit, true), (crate::model::Mode::Live, false)] {
        let ctx = egui::Context::default();
        let (mut show, mut state) = (show(), TimelinesPanel::default());
        show.mode = mode;
        draw(&ctx, &mut show, &mut state, Vec::new());
        // The middle of the cue, on the second row.
        let scale = state.sight.scale(NAME_WIDTH, 1200.0 - 14.0 - NAME_WIDTH, 128.0);
        let row = (0..400).step_by(4).map(|y| Pos2::new(scale.x(10.0), y as f32)).find(|p| {
            draw(&ctx, &mut show, &mut state, vec![egui::Event::PointerMoved(*p)]);
            draw(&ctx, &mut show, &mut state, vec![click(*p, true)]);
            draw(&ctx, &mut show, &mut state, vec![click(*p, false)]);
            state.selected == Some(2)
        });
        let from = row.expect("the cue is on the screen");
        let to = Pos2::new(scale.x(26.0), from.y);
        draw(&ctx, &mut show, &mut state, vec![click(from, true)]);
        for step in 1..=4 {
            draw(&ctx, &mut show, &mut state, vec![egui::Event::PointerMoved(from + (to - from) * (step as f32 / 4.0))]);
        }
        draw(&ctx, &mut show, &mut state, vec![click(to, false)]);
        let start = show.timelines[0].block(2).unwrap().start;
        assert_eq!(start, if moves { 24.0 } else { 8.0 });
        assert_eq!(show.timelines[0].block(2).unwrap().track, 1, "on its row");
    }
}

#[test]
fn a_new_block_goes_where_there_is_room() {
    let show = show();
    let timeline = &show.timelines[0];
    assert_eq!(timeline.free_track((0.0, 4.0), 0), 1);
    assert_eq!(timeline.free_track((20.0, 4.0), 0), 0);
    assert_eq!(timeline.free_track((8.0, 40.0), 0), 3);
}

#[test]
fn images_of_the_big_timelines() {
    let size = Vec2::new(1300.0, 330.0);
    let (mut show, mut state) = (show(), TimelinesPanel::default());
    crate::off_screen::picture("timeline", size, &[], |ui| panel(ui, &mut show, &mut state));
    // A song, its waveform, and the block chosen.
    let peaks = (0..20_500_u32).map(|i| u8::try_from((i * 7919 % 97) + if i % 4000 > 2000 { 150 } else { 40 }).unwrap_or(255)).collect();
    show.timelines[0].set_song(crate::show_timeline::Song { path: "/musique/Le tube de l'été (version longue).mp3".into(), seconds: 205.0 }, 120.0);
    let mut state = TimelinesPanel { songs: Songs::knowing("/musique/Le tube de l'été (version longue).mp3", sl_audio::Overview { seconds: 205.0, peaks }), selected: Some(2), ..Default::default() };
    crate::off_screen::picture("timeline-morceau", size, &[], |ui| panel(ui, &mut show, &mut state));
    // Following a timecode that does not come, its menu open.
    show.timelines[0].set_clock(crate::show_timeline::Clock::Timecode { source: crate::show_timeline::TimecodeSource::Midi, offset: 3600.0 }, 120.0);
    show.start_timeline(0, 0.0);
    show.update(1.0);
    let mut state = TimelinesPanel::default();
    state.timecode.see(&crate::timecode::Timecodes::default(), &[]);
    let on_menu = Pos2::new(622.0, 24.0);
    crate::off_screen::picture("timeline-timecode", size, &[vec![egui::Event::PointerMoved(on_menu)], vec![click(on_menu, true)], vec![click(on_menu, false)]], |ui| panel(ui, &mut show, &mut state));
    // What moves a surface, the value of a key being typed.
    show.timelines[0] = ShowTimeline::new("Le mur s'envole".to_owned());
    for (place, keys) in [(Place::Right, [0.0, 3.5]), (Place::Size, [1.0, 0.2]), (Place::Turn, [0.0, 720.0])] {
        for (at, v) in [4.0, 24.0].into_iter().zip(keys) {
            show.timelines[0].set_key(Setting::SurfacePlace(0, place), at, Value::Number(v));
        }
    }
    let right = |at: Pos2, pressed: bool| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    let mut state = TimelinesPanel::default();
    let on_key = Pos2::new(NAME_WIDTH + 10.0 + state.sight.scale(0.0, 1300.0 - 20.0 - NAME_WIDTH, show.timelines[0].length).x(24.0), 149.0);
    crate::off_screen::picture("timeline-places", size, &[vec![egui::Event::PointerMoved(on_key)], vec![right(on_key, true)], vec![right(on_key, false)]], |ui| panel(ui, &mut show, &mut state));
    // Recording what is played, then the menu of the scene that starts it.
    show.timelines[0] = ShowTimeline::new("Le grand final".to_owned());
    show.timelines[0].set_clock(crate::show_timeline::Clock::seconds(), 120.0);
    show.start_recording(0, 0.0);
    show.update(2.0);
    show.update(2.02);
    let mut state = TimelinesPanel::default();
    crate::off_screen::picture("timeline-enregistre", size, &[], |ui| panel(ui, &mut show, &mut state));
    show.stop_timeline();
    show.set_timeline_of_scene(0, Some(0));
    let on_menu = Pos2::new(1030.0, 24.0);
    crate::off_screen::picture("timeline-lancee", size, &[vec![egui::Event::PointerMoved(on_menu)], vec![click(on_menu, true)], vec![click(on_menu, false)]], |ui| panel(ui, &mut show, &mut state));
    show.timelines.clear();
    crate::off_screen::picture("timeline-vide", size, &[], |ui| panel(ui, &mut show, &mut state));
}
