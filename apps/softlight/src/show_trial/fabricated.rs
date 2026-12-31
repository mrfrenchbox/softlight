//! The trial of a small show made here, run with the other tests: the
//! demonstration show's surfaces, scenes and cues, with patched fixtures of
//! several kinds, a movement and a big timeline. No file, no graphics card.

use std::path::Path;

use sl_show::{Address, Fixture, FixtureId, Position, builtin};

use super::{Bench, Opened, canvas_text, checks, open, saved_and_opened};
use crate::fixtures::{Attribute, AttributeEffect, Wave};
use crate::model::{Kind, Show, attr_setting};
use crate::outputs::{LaserBox, Output, Zone};
use crate::patch_bridge::{GroupChoice, add};
use crate::pixel_map::Sampled;
use crate::show_timeline::{Clock, Plays};
use crate::state::{Setting, Value};

/// Ticks each scene and cue is played for: two seconds.
const TICKS: usize = 120;

/// The show, its fixtures lit in every scene.
fn bench() -> Bench {
    let nowhere = Path::new("pas-de-materiaux");
    let mut bench = Bench::new(Show::demo(crate::data_paths::samples(), nowhere), sl_show::Show::new());
    let first = bench.show.elements.len();
    let kinds = [(builtin::RGB, 1), (builtin::RGBW, 10), (builtin::MOVING_HEAD, 20), (builtin::LED_BAR_RGB_8, 50), (builtin::DIMMER, 100), (builtin::SHOWNET, 120)];
    let fixtures = (1..).zip(kinds).map(|(id, (fixture_type, channel))| Fixture { id: FixtureId(id), name: format!("Projecteur {id}"), fixture_type, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() });
    add(&mut bench.show, &mut bench.patch, fixtures.collect(), Kind::LedBar, &GroupChoice::Without).unwrap();
    let show = &mut bench.show;
    let added = first..show.elements.len();
    for scene in &mut show.scenes {
        for index in added.clone() {
            scene.state.set(attr_setting(index, Attribute::Dimmer), Value::Number(1.0));
            scene.state.set(Setting::AttrFx(index, Attribute::Pan), Value::Effect(AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 1.0, phase: 0.0, adapt: true }));
        }
    }
    let timeline = show.new_timeline().unwrap();
    show.timelines[timeline].set_clock(Clock::seconds(), 120.0);
    show.timelines[timeline].length = 6.0;
    show.timelines[timeline].add_block(0.0, 3.0, 0, Plays::Scene(1));
    show.timelines[timeline].add_block(3.0, 3.0, 0, Plays::Scene(2));
    show.timelines[timeline].add_block(2.0, 2.0, 1, Plays::Cue(0));
    // A laser over the whole stage, that draws the edge of a surface in
    // every scene and never goes low.
    crate::laser_media::add_built_ins(&mut show.library);
    let outline = show.library.iter().position(|m| m.laser().is_some_and(crate::laser_media::LaserDrawing::is_outline));
    for scene in &mut show.scenes {
        scene.state.set(Setting::SurfaceMedia(0), Value::Media(outline));
        scene.state.set(Setting::SurfaceVisible(0), Value::Flag(true));
        scene.state.set(Setting::SurfaceOpacity(0), Value::Number(1.0));
    }
    let mut laser = Output::new_laser("Laser", show.surfaces[0].reach_bounds().center());
    laser.laser = Some(LaserBox { zones: vec![Zone::LOW], ..LaserBox::default() });
    show.outputs.push(laser);
    show.laser_on = true;
    bench
}

/// Plays `ticks` ticks, every check made at each.
fn play(bench: &mut Bench, what: &str, ticks: usize) {
    for tick in 0..ticks {
        bench.tick(&Sampled::default());
        let Bench { show, patch, frames, .. } = &*bench;
        let wrong = [checks::values(show), checks::dmx(patch, frames), checks::still_lit(show, patch, frames), checks::moved_by_blackout(patch, frames), checks::lasers(show)].concat();
        assert!(wrong.is_empty(), "{what}, tic {tick} : {wrong:#?}");
    }
}

#[test]
fn every_scene_and_cue_plays_within_bounds_and_goes_dark() {
    let mut bench = bench();
    for index in 0..bench.show.scenes.len() {
        bench.show.launch_scene(index);
        play(&mut bench, &format!("scène {index}"), TICKS);
        let lit = bench.frames.universe(1).unwrap().levels.get(1).unwrap();
        assert_eq!(lit, 255, "scène {index} : le projecteur est allumé");
        let traced = crate::laser_draw::sent(&bench.show, bench.show.outputs.last().unwrap());
        assert!(traced.points.iter().any(sl_laser::Point::is_lit), "scène {index} : le laser trace");
    }
    for index in 0..bench.show.cues.len() {
        bench.show.start_cue(index);
        play(&mut bench, &format!("cue {index}"), TICKS);
        bench.show.stop_cue(index);
    }
    assert!(bench.show.active_cues.is_empty());
}

#[test]
fn a_big_timeline_plays_to_its_end_and_gives_the_show_back() {
    let mut bench = bench();
    bench.show.launch_scene(0);
    let index = bench.show.timelines.len() - 1;
    bench.show.start_timeline(index, 0.0);
    play(&mut bench, "timeline", 4 * 60);
    assert_eq!(bench.show.current_scene, Some(2), "its second block launched its scene");
    play(&mut bench, "timeline, fin", 4 * 60);
    bench.show.stop_timeline();
    play(&mut bench, "après", TICKS);
    assert!(bench.show.running_timeline().is_none());
}

#[test]
fn a_saved_show_opens_the_same_and_playing_changes_nothing_but_what_is_live() {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = bench();
    let mut session = crate::session::Session::new(folder.path(), crate::session::Current { canvas: "", patch: &bench.patch });
    let first = saved_and_opened(&mut session, &bench.show, &bench.patch, &folder.path().join("un.softlight"));
    assert_eq!(first.patch.data(), bench.patch.data());
    let text = canvas_text(&first.show);
    let again = open(&folder.path().join("un.softlight"), &bench.show.materials_dir).unwrap();
    assert_eq!(canvas_text(&again.show), text, "opened twice, the same");
    let (scenes, cues) = (bench.show.scenes.clone(), bench.show.cues.clone());
    for index in 0..scenes.len() {
        bench.show.launch_scene(index);
        play(&mut bench, "joué", 30);
    }
    assert!(bench.show.scenes == scenes && bench.show.cues == cues, "playing changes no scene and no cue");
}

/// Files the published betas really wrote (their demonstration, three
/// patched fixtures added), kept in `document/anciens/`: this version must
/// open them for ever. Never a show of a user.
#[test]
fn the_files_of_the_published_betas_open_play_and_are_saved_again() {
    for (name, cues) in [("beta-2026-12-26.softlight", 4), ("beta-2026-12-27.softlight", 4)] {
        let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/document/anciens").join(name);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::copy(kept, &path).unwrap();
        let Opened { mut session, show, patch, warnings, .. } = open(&path, dir.path()).unwrap();
        // The demonstration's pictures were not there when it was saved.
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
        assert_eq!((show.surfaces.len(), show.scenes.len(), show.cues.len()), (5, 5, cues), "{name}");
        let names: Vec<&str> = patch.patch().fixtures.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["PAR 1", "Lyre 1", "Laser 1"], "{name}");
        assert!(!show.laser_on && show.has_laser(), "{name}: a laser stays one, dark");
        let mut bench = Bench::new(show, patch);
        for scene in 0..bench.show.scenes.len() {
            bench.show.launch_scene(scene);
            play(&mut bench, &format!("{name}, scène {scene}"), 20);
        }
        let again = saved_and_opened(&mut session, &bench.show, &bench.patch, &path);
        assert!(again.warnings.is_empty(), "{name}: {:?}", again.warnings);
        assert_eq!(again.patch.patch(), bench.patch.patch(), "{name}");
    }
}
