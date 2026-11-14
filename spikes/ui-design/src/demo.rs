//! The demo show content: five scenes, some with a looping timeline, and a
//! few cues, built from the library so the mock-up starts with something
//! to play.

use egui::Color32;

use crate::model::{Cue, DEFAULT_FADE, Kind, Scene, Show};
use crate::state::{EffectSlot, ParamKey, Setting, State, Value};
use crate::timeline::Timeline;

const AMBER: Color32 = Color32::from_rgb(0xFF, 0x9A, 0x2E);
const BLUE: Color32 = Color32::from_rgb(0x2E, 0x6B, 0xFF);
const MAGENTA: Color32 = Color32::from_rgb(0xE0, 0x2E, 0xD0);
const WHITE: Color32 = Color32::from_rgb(0xF4, 0xF1, 0xEA);
const RED: Color32 = Color32::from_rgb(0xFF, 0x2E, 0x3A);

/// Surfaces of the demo, by index (see `surfaces::demo`).
const SCREEN: usize = 0;
const WALL: usize = 1;
const PYRAMID: usize = 2;
/// Content surface sampled by the LED bars and wash.
const LED: usize = 3;

/// How a kind of fixture is set in a scene.
struct Look {
    intensity: f32,
    color: Color32,
    moving: bool,
    pixel_map: bool,
}

const fn look(intensity: f32, color: Color32, moving: bool, pixel_map: bool) -> Look {
    Look {
        intensity,
        color,
        moving,
        pixel_map,
    }
}

pub fn build(show: &mut Show) {
    show.scenes = vec![
        intro(show),
        verse(show),
        chorus(show),
        drop(show),
        finale(show),
    ];
    show.cues = cues(show);
    show.live = show.scenes[0].state.clone();
    show.current_scene = Some(0);
    show.clip = Some(crate::model::Clip::Scene(1));
}

fn base(show: &Show) -> State {
    let mut state = State::default();
    for index in 0..show.surfaces.len() {
        state.set(Setting::SurfaceOpacity(index), Value::Number(1.0));
        state.set(Setting::SurfaceVisible(index), Value::Flag(true));
    }
    state
}

fn play(show: &Show, state: &mut State, surface: usize, media: &str, effects: &[&str]) {
    let Some(index) = show.find_media(media) else {
        return;
    };
    state.set(Setting::SurfaceMedia(surface), Value::Media(Some(index)));
    let slots = effects
        .iter()
        .filter_map(|e| show.find_media(e))
        .map(|m| EffectSlot {
            media: m,
            amount: 0.5,
        })
        .collect();
    state.set(Setting::SurfaceEffects(surface), Value::Effects(slots));
}

fn set_kind(show: &Show, state: &mut State, kind: Kind, l: &Look) {
    for i in show.kind_members(kind) {
        state.set(Setting::FixtureIntensity(i), Value::Number(l.intensity));
        state.set(Setting::FixtureColor(i), Value::Color(l.color));
        state.set(Setting::FixtureMoving(i), Value::Flag(l.moving));
        state.set(Setting::FixturePixelMap(i), Value::Flag(l.pixel_map));
    }
}

fn scene(name: &str, state: State, timeline: Timeline) -> Scene {
    Scene {
        name: name.to_owned(),
        state,
        timeline,
        fade: DEFAULT_FADE,
    }
}

fn intro(show: &Show) -> Scene {
    let mut s = base(show);
    play(show, &mut s, SCREEN, "Fumée", &[]);
    play(show, &mut s, WALL, "Dégradé", &[]);
    play(show, &mut s, PYRAMID, "Étoiles", &[]);
    play(show, &mut s, LED, "Vagues", &[]);
    s.set(Setting::SurfaceOpacity(LED), Value::Number(0.8));
    set_kind(show, &mut s, Kind::Spot, &look(0.6, AMBER, false, false));
    set_kind(show, &mut s, Kind::Wash, &look(0.8, BLUE, false, false));
    set_kind(show, &mut s, Kind::LedBar, &look(1.0, WHITE, false, true));
    scene("Intro", s, Timeline::default())
}

fn verse(show: &Show) -> Scene {
    let mut s = base(show);
    let video = if show.find_media("Fractale").is_some() {
        "Fractale"
    } else {
        "Vagues"
    };
    play(show, &mut s, SCREEN, video, &[]);
    play(show, &mut s, WALL, "Cellules", &["Miroir"]);
    play(show, &mut s, PYRAMID, "Grille", &[]);
    play(show, &mut s, LED, "Vagues", &[]);
    set_kind(show, &mut s, Kind::Spot, &look(0.9, WHITE, true, false));
    set_kind(show, &mut s, Kind::Wash, &look(0.8, AMBER, false, false));
    set_kind(show, &mut s, Kind::LedBar, &look(1.0, WHITE, false, true));
    let mut t = Timeline::default();
    t.set_key(Setting::SurfaceOpacity(WALL), 0.0, Value::Number(1.0));
    t.set_key(Setting::SurfaceOpacity(WALL), 8.0, Value::Number(0.15));
    t.set_key(Setting::SurfaceOpacity(WALL), 16.0, Value::Number(1.0));
    if let Some(plasma) = show.find_media("Plasma") {
        t.set_key(
            Setting::MediaParam(plasma, ParamKey::Hue),
            0.0,
            Value::Number(0.0),
        );
        t.set_key(
            Setting::MediaParam(plasma, ParamKey::Hue),
            16.0,
            Value::Number(1.0),
        );
    }
    let first_wash = show.kind_members(Kind::Wash).next().unwrap_or(0);
    t.set_key(Setting::FixtureColor(first_wash), 0.0, Value::Color(AMBER));
    t.set_key(
        Setting::FixtureColor(first_wash),
        8.0,
        Value::Color(MAGENTA),
    );
    t.set_key(Setting::FixtureColor(first_wash), 16.0, Value::Color(AMBER));
    scene("Couplet", s, t)
}

fn chorus(show: &Show) -> Scene {
    let mut s = base(show);
    play(show, &mut s, SCREEN, "Plasma", &["Kaléidoscope"]);
    play(show, &mut s, WALL, "Plasma", &[]);
    play(show, &mut s, PYRAMID, "Tunnel", &[]);
    play(show, &mut s, LED, "Plasma", &[]);
    set_kind(show, &mut s, Kind::Spot, &look(1.0, MAGENTA, true, false));
    set_kind(show, &mut s, Kind::Wash, &look(1.0, WHITE, false, true));
    set_kind(show, &mut s, Kind::LedBar, &look(1.0, WHITE, false, true));
    let mut t = Timeline {
        length_beats: 8.0,
        looped: true,
        lanes: Vec::new(),
    };
    t.set_key(Setting::SurfaceOpacity(PYRAMID), 0.0, Value::Number(1.0));
    t.set_key(Setting::SurfaceOpacity(PYRAMID), 4.0, Value::Number(0.0));
    t.set_key(Setting::SurfaceOpacity(PYRAMID), 8.0, Value::Number(1.0));
    scene("Refrain", s, t)
}

fn drop(show: &Show) -> Scene {
    let mut s = base(show);
    play(show, &mut s, SCREEN, "Tunnel", &["Strobe au tempo"]);
    play(show, &mut s, WALL, "Bandes", &[]);
    play(show, &mut s, PYRAMID, "Stroboscope", &[]);
    play(show, &mut s, LED, "Bandes", &[]);
    set_kind(show, &mut s, Kind::Spot, &look(1.0, WHITE, true, false));
    set_kind(show, &mut s, Kind::Wash, &look(1.0, RED, false, false));
    set_kind(show, &mut s, Kind::LedBar, &look(1.0, WHITE, false, true));
    scene("Drop", s, Timeline::default())
}

fn finale(show: &Show) -> Scene {
    let mut s = base(show);
    let gradient = if show.find_media("Degrades lents").is_some() {
        "Degrades lents"
    } else {
        "Dégradé"
    };
    play(show, &mut s, SCREEN, gradient, &[]);
    s.set(Setting::SurfaceVisible(PYRAMID), Value::Flag(false));
    s.set(Setting::SurfaceVisible(LED), Value::Flag(false));
    play(show, &mut s, WALL, gradient, &[]);
    set_kind(show, &mut s, Kind::Spot, &look(1.0, WHITE, false, false));
    set_kind(show, &mut s, Kind::Wash, &look(0.7, WHITE, false, false));
    set_kind(show, &mut s, Kind::LedBar, &look(0.0, WHITE, false, false));
    scene("Final", s, Timeline::default())
}

fn cues(show: &Show) -> Vec<Cue> {
    let mut flash = State::default();
    if let Some(solid) = show.find_media("Couleur unie") {
        flash.set(Setting::SurfaceMedia(SCREEN), Value::Media(Some(solid)));
        flash.set(Setting::SurfaceEffects(SCREEN), Value::Effects(Vec::new()));
    }
    let mut flash_t = Timeline {
        length_beats: 2.0,
        looped: false,
        lanes: Vec::new(),
    };
    flash_t.set_key(Setting::SurfaceOpacity(SCREEN), 0.0, Value::Number(1.0));
    flash_t.set_key(Setting::SurfaceOpacity(SCREEN), 2.0, Value::Number(0.0));

    let mut red = State::default();
    let mut white_spots = State::default();
    let mut bars_off = State::default();
    for i in show.kind_members(Kind::Wash) {
        red.set(Setting::FixtureColor(i), Value::Color(RED));
        red.set(Setting::FixturePixelMap(i), Value::Flag(false));
    }
    for i in show.kind_members(Kind::Spot) {
        white_spots.set(Setting::FixtureColor(i), Value::Color(WHITE));
        white_spots.set(Setting::FixtureMoving(i), Value::Flag(false));
        white_spots.set(Setting::FixtureIntensity(i), Value::Number(1.0));
    }
    for i in show.kind_members(Kind::LedBar) {
        bars_off.set(Setting::FixtureIntensity(i), Value::Number(0.0));
    }
    let hold = || Timeline {
        length_beats: 4.0,
        looped: false,
        lanes: Vec::new(),
    };
    vec![
        Cue {
            name: "Flash écran".to_owned(),
            state: flash,
            timeline: flash_t,
        },
        Cue {
            name: "Wash rouges".to_owned(),
            state: red,
            timeline: hold(),
        },
        Cue {
            name: "Lyres face blanc".to_owned(),
            state: white_spots,
            timeline: hold(),
        },
        Cue {
            name: "Barres éteintes".to_owned(),
            state: bars_off,
            timeline: hold(),
        },
    ]
}
