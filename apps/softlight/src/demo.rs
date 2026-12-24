//! The demo show content: its groups, five scenes (some with a looping
//! timeline) and a few cues, built from the library. softlight starts on
//! an empty show: this fills the demonstration show only (`Show::demo`),
//! opened from the ☰ menu, used by the review pictures (`capture.rs`) and
//! by tests. Media are found by name; a missing one leaves its surface
//! unset.

use egui::Color32;

use crate::fixtures::{Attribute, AttributeEffect, Wave};
use crate::model::{Cue, DEFAULT_FADE, Group, Kind, Member, Scene, Show};
use crate::state::{EffectSlot, ParamKey, Setting, State, Value};
use crate::timeline::Timeline;

const AMBER: Color32 = Color32::from_rgb(0xFF, 0x9A, 0x2E);
const BLUE: Color32 = Color32::from_rgb(0x2E, 0x6B, 0xFF);
const MAGENTA: Color32 = Color32::from_rgb(0xE0, 0x2E, 0xD0);
const WHITE: Color32 = Color32::from_rgb(0xF4, 0xF1, 0xEA);
const RED: Color32 = Color32::from_rgb(0xFF, 0x2E, 0x3A);

/// Surfaces of the demo, by index (see `surfaces::demo`): the central
/// screen, then the left wall and the pyramid.
const SCREEN: usize = 0;
const WALL: usize = 1;
const PYRAMID: usize = 2;
/// Content surface sampled by the LED bars and wash.
const LED: usize = 3;
/// The demo's fixture groups, by index (see `groups`): the spots of
/// « Lyres face », the washes of « Lyres contre », then the LED bars. The
/// looks, cues and the Couplet timeline aim at these groups: spots and
/// washes share one kind (one Lyres tab), so a kind cannot tell them apart.
const FACE: usize = 0;
const BACK: usize = 1;
const BARS: usize = 2;

/// How a group of fixtures is set in a scene.
struct Look {
    /// 0..1.
    intensity: f32,
    color: Color32,
    /// Pan and tilt draw a circle, spread along the fixtures.
    moving: bool,
    /// The colour is taken from the picture under the fixture.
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

/// Fills `show` (its rig, surfaces and library already made) with the
/// scenes and cues, running the first scene with the second one in the
/// timeline editor.
pub fn build(show: &mut Show) {
    show.scenes = vec![
        intro(show),
        verse(show),
        chorus(show),
        drop(show),
        finale(show),
    ];
    show.cues = cues(show);
    show.settle_cells();
    show.live = show.scenes[0].state.clone();
    show.current_scene = Some(0);
    show.clip = Some(crate::model::Clip::Scene(1));
}

/// Every surface visible and opaque: what each scene starts from.
fn base(show: &Show) -> State {
    let mut state = State::default();
    for index in 0..show.surfaces.len() {
        state.set(Setting::SurfaceOpacity(index), Value::Number(1.0));
        state.set(Setting::SurfaceVisible(index), Value::Flag(true));
    }
    state
}

/// Plays the library entry named `media` on `surface`, with the named
/// effects at half strength. Nothing if the media is not in the library.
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

/// Gives every fixture of a demo group (`FACE`, `BACK`, `BARS`) the look.
fn set_group(show: &Show, state: &mut State, group: usize, l: &Look) {
    let members: Vec<usize> = show.group_members(group).collect();
    #[allow(clippy::cast_precision_loss)] // small counts
    let count = members.len().max(1) as f32;
    for (position, i) in members.into_iter().enumerate() {
        state.set(Setting::FixtureIntensity(i), Value::Number(l.intensity));
        state.set(Setting::FixtureColor(i), Value::Color(l.color));
        state.set(Setting::FixturePixelMap(i), Value::Flag(l.pixel_map));
        if l.moving {
            // A circle: pan and tilt sines a quarter-cycle apart, spread along the group.
            #[allow(clippy::cast_precision_loss)] // small counts
            let phase = position as f32 / count;
            let fx = AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.6, phase, adapt: true };
            state.set(Setting::AttrFx(i, Attribute::Pan), Value::Effect(fx));
            state.set(Setting::AttrFx(i, Attribute::Tilt), Value::Effect(AttributeEffect { phase: phase + 0.25, size: 0.4, ..fx }));
        }
    }
}

/// Sets one attribute on every fixture of a demo group.
fn set_attr(show: &Show, state: &mut State, group: usize, attribute: Attribute, value: f32) {
    for i in show.group_members(group) {
        state.set(Setting::Attr(i, attribute), Value::Number(value));
    }
}

/// The rig's own groups, from the group each row was made in (`FACE`, the
/// spots; `BACK`, the washes; `BARS`), plus two mixed groups (surfaces and
/// fixtures).
#[must_use]
pub fn groups(elements: &[crate::model::Element]) -> Vec<Group> {
    let of_row = |group: usize| elements.iter().enumerate().filter(|(_, e)| e.group == Some(group)).map(|(i, _)| Member::Fixture(i)).collect::<Vec<_>>();
    let mut garden: Vec<Member> = vec![Member::Surface(WALL)];
    garden.extend(elements.iter().enumerate().filter(|(_, e)| e.pos.x < 10.0 && e.kind != Kind::LedBar).map(|(i, _)| Member::Fixture(i)));
    vec![
        Group { name: "Lyres face".to_owned(), kind: Some(Kind::MovingHead), members: of_row(FACE), locked: false },
        Group { name: "Lyres contre".to_owned(), kind: Some(Kind::MovingHead), members: of_row(BACK), locked: false },
        Group { name: "Barres LED".to_owned(), kind: Some(Kind::LedBar), members: of_row(BARS), locked: false },
        Group { name: "Mur vidéo (3 surfaces)".to_owned(), kind: None, members: vec![Member::Surface(WALL), Member::Surface(SCREEN), Member::Surface(PYRAMID)], locked: false },
        Group { name: "Côté jardin (mixte)".to_owned(), kind: None, members: garden, locked: false },
    ]
}

fn scene(name: &str, state: State, timeline: Timeline) -> Scene {
    Scene {
        name: name.to_owned(),
        state,
        timeline,
        fade: DEFAULT_FADE,
        skip_auto: false,
        cell: None,
    }
}

fn intro(show: &Show) -> Scene {
    let mut s = base(show);
    play(show, &mut s, SCREEN, "Fumée", &[]);
    play(show, &mut s, WALL, "Dégradé", &[]);
    play(show, &mut s, PYRAMID, "Étoiles", &[]);
    play(show, &mut s, LED, "Vagues", &[]);
    s.set(Setting::SurfaceOpacity(LED), Value::Number(0.8));
    set_group(show, &mut s, FACE, &look(0.6, AMBER, false, false));
    set_group(show, &mut s, BACK, &look(0.8, BLUE, false, false));
    set_group(show, &mut s, BARS, &look(1.0, WHITE, false, true));
    scene("Intro", s, Timeline::default())
}

/// Key of the input called `name` of the library entry `media`.
fn input(show: &Show, media: &str, name: &str) -> ParamKey {
    show.find_media(media).and_then(|m| show.library[m].input_index(name)).map_or(ParamKey(0), ParamKey::of)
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
    set_group(show, &mut s, FACE, &look(0.9, WHITE, true, false));
    set_group(show, &mut s, BACK, &look(0.8, AMBER, false, false));
    set_group(show, &mut s, BARS, &look(1.0, WHITE, false, true));
    let mut t = Timeline::default();
    t.set_key(Setting::SurfaceOpacity(WALL), 0.0, Value::Number(1.0));
    t.set_key(Setting::SurfaceOpacity(WALL), 8.0, Value::Number(0.15));
    t.set_key(Setting::SurfaceOpacity(WALL), 16.0, Value::Number(1.0));
    // The waves on the LEDs speed up and slow down over four bars.
    let waves_speed = input(show, "Vagues", "vitesse");
    t.set_key(Setting::SurfaceParam(LED, waves_speed), 0.0, Value::Number(0.53));
    t.set_key(Setting::SurfaceParam(LED, waves_speed), 8.0, Value::Number(0.8));
    t.set_key(Setting::SurfaceParam(LED, waves_speed), 16.0, Value::Number(0.53));
    set_attr(show, &mut s, FACE, Attribute::Gobo1, 0.3);
    set_attr(show, &mut s, FACE, Attribute::Zoom, 0.15);
    let first_wash = show.group_members(BACK).next().unwrap_or(0);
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
    // The same Plasma, three speeds: slow on the wall, fast on the LEDs,
    // and its colour turning with the tempo on the screen.
    let speed = input(show, "Plasma", "vitesse");
    s.set(Setting::SurfaceParam(WALL, speed), Value::Number(0.05));
    s.set(Setting::SurfaceParam(LED, speed), Value::Number(1.0));
    s.set(Setting::SurfaceParamFx(SCREEN, input(show, "Plasma", "teinte")), Value::Effect(AttributeEffect { wave: Wave::Ramp, bars: 4.0, size: 1.0, phase: 0.0, adapt: true }));
    set_attr(show, &mut s, FACE, Attribute::Prism, 1.0);
    set_attr(show, &mut s, FACE, Attribute::Zoom, 0.5);
    set_group(show, &mut s, FACE, &look(1.0, MAGENTA, true, false));
    set_group(show, &mut s, BACK, &look(1.0, WHITE, false, true));
    set_group(show, &mut s, BARS, &look(1.0, WHITE, false, true));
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
    set_attr(show, &mut s, FACE, Attribute::Strobe, 0.7);
    set_attr(show, &mut s, FACE, Attribute::Zoom, 0.05);
    set_attr(show, &mut s, BACK, Attribute::Zoom, 0.9);
    set_group(show, &mut s, FACE, &look(1.0, WHITE, true, false));
    set_group(show, &mut s, BACK, &look(1.0, RED, false, false));
    set_group(show, &mut s, BARS, &look(1.0, WHITE, false, true));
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
    set_group(show, &mut s, FACE, &look(1.0, WHITE, false, false));
    set_group(show, &mut s, BACK, &look(0.7, WHITE, false, false));
    set_group(show, &mut s, BARS, &look(0.0, WHITE, false, false));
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
    for i in show.group_members(BACK) {
        red.set(Setting::FixtureColor(i), Value::Color(RED));
        red.set(Setting::FixturePixelMap(i), Value::Flag(false));
    }
    for i in show.group_members(FACE) {
        white_spots.set(Setting::FixtureColor(i), Value::Color(WHITE));
        // An effect of size zero holds the fixture still while the cue runs.
        let still = AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.0, phase: 0.0, adapt: true };
        white_spots.set(Setting::AttrFx(i, Attribute::Pan), Value::Effect(still));
        white_spots.set(Setting::AttrFx(i, Attribute::Tilt), Value::Effect(still));
        white_spots.set(Setting::FixtureIntensity(i), Value::Number(1.0));
    }
    for i in show.group_members(BARS) {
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
            trigger: Default::default(),
            cell: None,
        },
        Cue {
            name: "Wash rouges".to_owned(),
            state: red,
            timeline: hold(),
            trigger: Default::default(),
            cell: None,
        },
        Cue {
            name: "Lyres face blanc".to_owned(),
            state: white_spots,
            timeline: hold(),
            trigger: Default::default(),
            cell: None,
        },
        Cue {
            name: "Barres éteintes".to_owned(),
            state: bars_off,
            timeline: hold(),
            trigger: Default::default(),
            cell: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn demo() -> Show {
        Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"))
    }

    /// The fixtures a state sets anything on.
    fn touched(state: &State) -> std::collections::BTreeSet<usize> {
        state.iter().filter_map(|(setting, _)| crate::model::fixture_of(*setting)).collect()
    }

    #[test]
    fn the_demo_keeps_one_look_per_group() {
        let show = demo();
        let (face, back): (Vec<usize>, Vec<usize>) = (show.group_members(FACE).collect(), show.group_members(BACK).collect());
        assert_eq!((face.len(), back.len()), (8, 6));
        let intro = &show.scenes[0].state;
        for i in &face {
            assert_eq!(intro.number(Setting::FixtureIntensity(*i), 0.0), 0.6);
            assert_eq!(intro.color(Setting::FixtureColor(*i), Color32::BLACK), AMBER);
        }
        for i in &back {
            assert_eq!(intro.number(Setting::FixtureIntensity(*i), 0.0), 0.8);
            assert_eq!(intro.color(Setting::FixtureColor(*i), Color32::BLACK), BLUE);
        }
        // Refrain's prism only on the spots.
        let chorus = &show.scenes[2].state;
        assert!(face.iter().all(|i| chorus.contains(Setting::Attr(*i, Attribute::Prism))));
        assert!(back.iter().all(|i| !chorus.contains(Setting::Attr(*i, Attribute::Prism))));
        // The Couplet colour lane is on the first wash.
        let lane = show.scenes[1].timeline.lanes.iter().find(|l| matches!(l.setting, Setting::FixtureColor(_))).map(|l| l.setting);
        assert_eq!(lane, Some(Setting::FixtureColor(back[0])));
        // Each cue touches its own group only.
        let cue = |name: &str| show.cues.iter().find(|c| c.name == name).map(|c| touched(&c.state)).unwrap_or_default();
        assert_eq!(cue("Wash rouges"), back.iter().copied().collect());
        assert_eq!(cue("Lyres face blanc"), face.iter().copied().collect());
    }
}
