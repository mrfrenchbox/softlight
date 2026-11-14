//! Demo show used by the mock-up: a small festival rig with two groups of
//! moving heads, LED bars, an LED screen, a media library and a scene grid.
//! Nothing here talks to hardware; it only feeds the screens.

use std::collections::BTreeSet;
use std::path::Path;

use egui::{Color32, Pos2, Vec2};

use crate::media::{self, Category, Media};

/// Fade time when a look is launched, in seconds.
pub const FADE_SECONDS: f32 = 1.0;
/// Size of the stage drawn on the canvas, in metres.
pub const STAGE_SIZE: Vec2 = Vec2::new(20.0, 12.0);
/// Track whose picture is the main canvas content ("Écran").
pub const MAIN_TRACK: usize = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Spot,
    Wash,
    LedBar,
    Screen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Layout and patch can be changed.
    Edit,
    /// Layout is locked; only playback and live controls react.
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Canvas,
    Patch,
    Outputs,
}

/// Where a fixture parameter takes its value from, shown as a chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Manual,
    Look,
    Video,
    Effect,
}

/// What the inspector shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The selected fixtures.
    Fixtures,
    /// One library entry.
    Media(usize),
    /// One cell of the grid: (track, scene).
    Look(usize, usize),
    /// One projection surface.
    Surface(usize),
}

#[derive(Debug, Clone)]
pub struct Group {
    pub name: String,
    pub kind: Kind,
    pub expanded: bool,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Debug, Clone)]
pub struct Element {
    pub name: String,
    pub kind: Kind,
    pub group: usize,
    /// Position on stage, in metres.
    pub pos: Pos2,
    pub address: String,
    pub intensity: f32,
    pub color: Color32,
    /// Track whose picture gives this element its colour, if any.
    pub video_track: Option<usize>,
    pub moving: bool,
    /// Intensity set by hand in the inspector; wins over the grid until released.
    pub manual_intensity: Option<f32>,
    /// Colour set by hand in the inspector; wins over the grid until released.
    pub manual_color: Option<Color32>,
    /// Movement switched on or off by hand; wins over the grid until released.
    pub manual_moving: Option<bool>,
}

impl Element {
    /// Whether the fixture is currently running a movement effect.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.manual_moving.unwrap_or(self.moving)
    }
}

/// One effect in a look's stack: which library effect, and how strong.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectSlot {
    pub media: usize,
    pub amount: f32,
}

#[derive(Debug, Clone)]
pub struct Look {
    pub name: String,
    pub color: Color32,
    pub intensity: f32,
    /// Picture played by this look (image, video, material, live), if any.
    pub media: Option<usize>,
    /// Effects applied on top of the picture, first to last.
    pub effects: Vec<EffectSlot>,
    /// Fixtures take their colour from the main canvas picture.
    pub follows_video: bool,
    pub moving: bool,
}

#[derive(Debug, Clone)]
pub struct Track {
    pub name: String,
    pub group: usize,
    pub level: f32,
    pub cells: Vec<Option<Look>>,
    pub active: Option<usize>,
    /// Time (seconds) when the active look was launched.
    pub launched_at: f64,
}

impl Track {
    /// The look playing on this track, if any.
    #[must_use]
    pub fn active_look(&self) -> Option<&Look> {
        self.active
            .and_then(|s| self.cells.get(s))
            .and_then(Option::as_ref)
    }
}

#[derive(Debug)]
pub struct Show {
    pub groups: Vec<Group>,
    pub elements: Vec<Element>,
    pub library: Vec<Media>,
    pub surfaces: Vec<crate::surfaces::Surface>,
    pub tracks: Vec<Track>,
    pub scenes: Vec<String>,
    pub selection: BTreeSet<usize>,
    pub focus: Focus,
    pub bpm: f32,
    pub master: f32,
    pub blackout: bool,
    pub mode: Mode,
    pub view: View,
    /// Parameter waiting for a MIDI control (MIDI learn), if any.
    pub midi_learn: Option<String>,
    /// Parameters already assigned to a MIDI control.
    pub midi_map: Vec<(String, String)>,
}

impl Show {
    #[must_use]
    pub fn demo(samples: &Path) -> Self {
        let groups = vec![
            group("Écran LED", Kind::Screen),
            group("Lyres face", Kind::Spot),
            group("Lyres contre", Kind::Wash),
            group("Barres LED", Kind::LedBar),
        ];
        let mut elements = vec![element(
            "Écran LED",
            Kind::Screen,
            0,
            Pos2::new(10.0, 2.2),
            "U20.001",
        )];
        elements.extend(row("Spot", Kind::Spot, 1, 8, (3.0, 17.0), 9.5, 1));
        elements.extend(row("Wash", Kind::Wash, 2, 6, (4.0, 16.0), 5.0, 3));
        elements.extend(row("Barre", Kind::LedBar, 3, 12, (2.0, 18.0), 7.2, 10));
        let library = media::library(samples);
        let tracks = demo_tracks(&library);
        let surfaces = crate::surfaces::demo(&library);
        Self {
            groups,
            elements,
            library,
            surfaces,
            tracks,
            scenes: ["Intro", "Couplet", "Refrain", "Break", "Drop", "Final"]
                .map(String::from)
                .to_vec(),
            selection: BTreeSet::new(),
            focus: Focus::Fixtures,
            bpm: 128.0,
            master: 1.0,
            blackout: false,
            mode: Mode::Edit,
            view: View::Canvas,
            midi_learn: None,
            midi_map: vec![("Master".to_owned(), "CC 7".to_owned())],
        }
    }

    /// Indices of the elements of one group.
    pub fn group_members(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.elements
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.group == group)
            .map(|(i, _)| i)
    }

    /// Selects a whole group, replacing the selection.
    pub fn select_group(&mut self, group: usize) {
        self.selection = self.group_members(group).collect();
        self.focus = Focus::Fixtures;
    }

    /// Launches one look on one track, or stops the track if it is the active look.
    pub fn launch(&mut self, track: usize, scene: usize, now: f64) {
        let Some(t) = self.tracks.get_mut(track) else {
            return;
        };
        if t.active == Some(scene) {
            t.active = None;
        } else if t.cells.get(scene).is_some_and(Option::is_some) {
            t.active = Some(scene);
        }
        t.launched_at = now;
    }

    /// Launches a whole scene column on every track that has a look in it.
    pub fn launch_scene(&mut self, scene: usize, now: f64) {
        for t in &mut self.tracks {
            if t.cells.get(scene).is_some_and(Option::is_some) {
                t.active = Some(scene);
                t.launched_at = now;
            }
        }
    }

    /// Puts a picture on a track right away: replaces the picture of the
    /// playing look, or creates a look in the first free cell and plays it.
    pub fn play_media(&mut self, track: usize, media: usize, now: f64) {
        let name = self
            .library
            .get(media)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let Some(t) = self.tracks.get_mut(track) else {
            return;
        };
        if let Some(look) = t
            .active
            .and_then(|s| t.cells.get_mut(s))
            .and_then(Option::as_mut)
        {
            look.media = Some(media);
            look.name = name;
            return;
        }
        let slot = t.cells.iter().position(Option::is_none).unwrap_or(0);
        if let Some(cell) = t.cells.get_mut(slot) {
            *cell = Some(media_look(&name, media));
            t.active = Some(slot);
            t.launched_at = now;
        }
    }

    /// Fills one grid cell with a picture (new look or new picture for the look).
    pub fn set_cell_media(&mut self, track: usize, scene: usize, media: usize) {
        let name = self
            .library
            .get(media)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let Some(cell) = self
            .tracks
            .get_mut(track)
            .and_then(|t| t.cells.get_mut(scene))
        else {
            return;
        };
        match cell {
            Some(look) => {
                look.media = Some(media);
                look.name = name;
            }
            None => *cell = Some(media_look(&name, media)),
        }
    }

    /// Adds an effect at the end of a look's stack.
    pub fn add_effect(&mut self, track: usize, scene: usize, effect: usize) {
        let amount = self.library.get(effect).map_or(0.5, |m| m.params.amount);
        if let Some(look) = self.look_mut(track, scene) {
            look.effects.push(EffectSlot {
                media: effect,
                amount,
            });
        }
    }

    #[must_use]
    pub fn look(&self, track: usize, scene: usize) -> Option<&Look> {
        self.tracks
            .get(track)
            .and_then(|t| t.cells.get(scene))
            .and_then(Option::as_ref)
    }

    pub fn look_mut(&mut self, track: usize, scene: usize) -> Option<&mut Look> {
        self.tracks
            .get_mut(track)
            .and_then(|t| t.cells.get_mut(scene))
            .and_then(Option::as_mut)
    }

    /// Whether a library entry is an effect (goes on top of a picture).
    #[must_use]
    pub fn is_effect(&self, media: usize) -> bool {
        self.library
            .get(media)
            .is_some_and(|m| m.category == Category::Effect)
    }

    /// The MIDI control assigned to a parameter, if any.
    #[must_use]
    pub fn midi_for(&self, parameter: &str) -> Option<&str> {
        self.midi_map
            .iter()
            .find(|(p, _)| p == parameter)
            .map(|(_, c)| c.as_str())
    }

    /// Completes a MIDI learn with a simulated control number.
    pub fn finish_midi_learn(&mut self) {
        if let Some(parameter) = self.midi_learn.take() {
            let control = format!("CC {}", 20 + self.midi_map.len());
            self.midi_map.retain(|(p, _)| *p != parameter);
            self.midi_map.push((parameter, control));
        }
    }

    /// Moves every element towards what the grid asks for this frame.
    pub fn update_playback(&mut self, now: f64) {
        for (index, track) in self.tracks.iter().enumerate() {
            let look = track.active_look();
            #[allow(clippy::cast_possible_truncation)] // a fade fraction, precision irrelevant
            let progress = ((now - track.launched_at) as f32 / FADE_SECONDS).clamp(0.0, 1.0);
            let video_track = match look {
                Some(l) if l.media.is_some() => Some(index),
                Some(l) if l.follows_video => Some(MAIN_TRACK),
                _ => None,
            };
            for element in self.elements.iter_mut().filter(|e| e.group == track.group) {
                let (color, level) = look.map_or((element.color, 0.0), |l| (l.color, l.intensity));
                element.color = lerp_color(element.color, color, progress);
                element.intensity += (level * track.level - element.intensity) * progress;
                element.video_track = video_track;
                element.moving = look.is_some_and(|l| l.moving);
            }
        }
    }

    /// Final output level of an element: blackout first, then master, then a
    /// hand-set value, then the grid (the priority rule of the specification).
    #[must_use]
    pub fn output_level(&self, element: &Element) -> f32 {
        if self.blackout {
            return 0.0;
        }
        element.manual_intensity.unwrap_or(element.intensity) * self.master
    }

    /// Hands the selected elements back to the grid.
    pub fn release_selection(&mut self) {
        for index in &self.selection {
            if let Some(e) = self.elements.get_mut(*index) {
                e.manual_intensity = None;
                e.manual_color = None;
                e.manual_moving = None;
            }
        }
    }

    /// Whether any selected element has a hand-set value.
    #[must_use]
    pub fn selection_has_manual(&self) -> bool {
        self.selection
            .iter()
            .filter_map(|i| self.elements.get(*i))
            .any(|e| {
                e.manual_intensity.is_some()
                    || e.manual_color.is_some()
                    || e.manual_moving.is_some()
            })
    }
}

/// Converts a stage position to a position on a layer picture (0..1).
#[must_use]
pub fn stage_to_uv(pos: Pos2) -> (f32, f32) {
    (pos.x / STAGE_SIZE.x, pos.y / STAGE_SIZE.y)
}

fn lerp_color(from: Color32, to: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| {
        // Interpolation between two bytes stays within 0..=255.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        v
    };
    Color32::from_rgb(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
    )
}

fn group(name: &str, kind: Kind) -> Group {
    Group {
        name: name.to_owned(),
        kind,
        expanded: false,
        visible: true,
        locked: false,
    }
}

fn element(name: &str, kind: Kind, group: usize, pos: Pos2, address: &str) -> Element {
    Element {
        name: name.to_owned(),
        kind,
        group,
        pos,
        address: address.to_owned(),
        intensity: 0.0,
        color: Color32::WHITE,
        video_track: None,
        moving: false,
        manual_intensity: None,
        manual_color: None,
        manual_moving: None,
    }
}

fn row(
    prefix: &str,
    kind: Kind,
    group: usize,
    count: usize,
    x: (f32, f32),
    y: f32,
    universe: usize,
) -> Vec<Element> {
    (0..count)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)] // tiny counts
            let px = x.0 + (x.1 - x.0) * i as f32 / (count.max(2) - 1) as f32;
            let address = format!("U{universe}.{:03}", 1 + i * 16);
            element(
                &format!("{prefix} {}", i + 1),
                kind,
                group,
                Pos2::new(px, y),
                &address,
            )
        })
        .collect()
}

fn media_look(name: &str, media: usize) -> Look {
    Look {
        name: name.to_owned(),
        color: Color32::WHITE,
        intensity: 1.0,
        media: Some(media),
        effects: Vec::new(),
        follows_video: false,
        moving: false,
    }
}

fn color_look(name: &str, color: Color32, follows_video: bool, moving: bool) -> Option<Look> {
    Some(Look {
        name: name.to_owned(),
        color,
        intensity: 1.0,
        media: None,
        effects: Vec::new(),
        follows_video,
        moving,
    })
}

/// A look playing the library entry called `media`, with optional effects.
fn picture_look(library: &[Media], media: &str, effects: &[&str]) -> Option<Look> {
    let find = |name: &str| library.iter().position(|m| m.name == name);
    let index = find(media)?;
    let mut look = media_look(media, index);
    look.effects = effects
        .iter()
        .filter_map(|e| find(e))
        .map(|m| EffectSlot {
            media: m,
            amount: 0.5,
        })
        .collect();
    Some(look)
}

fn demo_tracks(library: &[Media]) -> Vec<Track> {
    let amber = Color32::from_rgb(0xFF, 0x9A, 0x2E);
    let blue = Color32::from_rgb(0x2E, 0x6B, 0xFF);
    let magenta = Color32::from_rgb(0xE0, 0x2E, 0xD0);
    let white = Color32::from_rgb(0xF4, 0xF1, 0xEA);
    let track = |name: &str, group: usize, cells: Vec<Option<Look>>| Track {
        name: name.to_owned(),
        group,
        level: 1.0,
        cells,
        active: None,
        launched_at: 0.0,
    };
    let pic = |media: &str, effects: &[&str]| picture_look(library, media, effects);
    vec![
        track(
            "Écran",
            0,
            vec![
                pic("Fumée", &[]),
                pic("Fractale", &[]),
                pic("Plasma", &["Kaléidoscope"]),
                pic("Cellules", &["Miroir"]),
                pic("Tunnel", &["Strobe au tempo"]),
                pic("Dégradé", &[]),
            ],
        ),
        track(
            "Lyres face",
            1,
            vec![
                color_look("Douche ambre", amber, false, false),
                color_look("Croisés bleus", blue, false, false),
                color_look("Cercle blanc", white, false, true),
                None,
                color_look("Ballyhoo", magenta, false, true),
                color_look("Face blanche", white, false, false),
            ],
        ),
        track(
            "Lyres contre",
            2,
            vec![
                color_look("Contre bleu", blue, false, false),
                color_look("Contre ambre", amber, false, false),
                color_look("Suit l'écran", white, true, false),
                color_look("Pulse", magenta, false, false),
                color_look("Suit l'écran", white, true, false),
                color_look("Contre blanc", white, false, false),
            ],
        ),
        track(
            "Barres LED",
            3,
            vec![
                None,
                pic("Arc-en-ciel", &[]),
                color_look("Suit l'écran", white, true, false),
                pic("Bandes", &[]),
                pic("Scanner", &[]),
                None,
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Show {
        Show::demo(Path::new("does-not-exist"))
    }

    #[test]
    fn demo_rig_has_one_screen_and_all_groups() {
        let show = demo();
        assert_eq!(show.group_members(0).count(), 1);
        assert_eq!(show.group_members(1).count(), 8);
        assert_eq!(show.group_members(3).count(), 12);
    }

    #[test]
    fn launching_the_active_look_again_stops_the_track() {
        let mut show = demo();
        show.launch(1, 0, 0.0);
        assert_eq!(show.tracks[1].active, Some(0));
        show.launch(1, 0, 1.0);
        assert_eq!(show.tracks[1].active, None);
    }

    #[test]
    fn empty_cells_cannot_be_launched() {
        let mut show = demo();
        show.launch(1, 3, 0.0);
        assert_eq!(show.tracks[1].active, None);
    }

    #[test]
    fn blackout_wins_over_everything() {
        let mut show = demo();
        show.launch_scene(0, 0.0);
        show.update_playback(5.0);
        let spot = show.elements[1].clone();
        assert!(show.output_level(&spot) > 0.9);
        show.blackout = true;
        assert!(show.output_level(&spot).abs() < f32::EPSILON);
    }

    #[test]
    fn hand_set_values_win_over_the_grid_until_released() {
        let mut show = demo();
        show.launch_scene(0, 0.0);
        show.update_playback(5.0);
        show.selection.insert(1);
        show.elements[1].manual_intensity = Some(0.2);
        let spot = show.elements[1].clone();
        assert!((show.output_level(&spot) - 0.2).abs() < 1e-6);
        show.release_selection();
        let spot = show.elements[1].clone();
        assert!(show.output_level(&spot) > 0.9);
    }

    #[test]
    fn playing_media_on_an_idle_track_creates_and_launches_a_look() {
        let mut show = demo();
        let plasma = show
            .library
            .iter()
            .position(|m| m.name == "Plasma")
            .unwrap();
        show.play_media(3, plasma, 0.0);
        let active = show.tracks[3].active.unwrap();
        assert_eq!(show.look(3, active).unwrap().media, Some(plasma));
    }

    #[test]
    fn bars_follow_their_own_picture_or_the_screen() {
        let mut show = demo();
        show.launch(3, 1, 0.0); // Arc-en-ciel: own picture
        show.update_playback(1.0);
        assert_eq!(
            show.elements
                .iter()
                .find(|e| e.kind == Kind::LedBar)
                .unwrap()
                .video_track,
            Some(3)
        );
        show.launch(3, 2, 2.0); // Suit l'écran
        show.update_playback(3.0);
        assert_eq!(
            show.elements
                .iter()
                .find(|e| e.kind == Kind::LedBar)
                .unwrap()
                .video_track,
            Some(MAIN_TRACK)
        );
    }

    #[test]
    fn effects_stack_in_order() {
        let mut show = demo();
        let mirror = show
            .library
            .iter()
            .position(|m| m.name == "Miroir")
            .unwrap();
        let invert = show
            .library
            .iter()
            .position(|m| m.name == "Inverser")
            .unwrap();
        show.add_effect(0, 0, mirror);
        show.add_effect(0, 0, invert);
        let stack: Vec<usize> = show
            .look(0, 0)
            .unwrap()
            .effects
            .iter()
            .map(|e| e.media)
            .collect();
        assert_eq!(stack, vec![mirror, invert]);
        assert!(show.is_effect(mirror));
    }

    #[test]
    fn midi_learn_assigns_one_control_per_parameter() {
        let mut show = demo();
        show.midi_learn = Some("Intensité".to_owned());
        show.finish_midi_learn();
        assert_eq!(show.midi_for("Intensité"), Some("CC 21"));
        assert!(show.midi_learn.is_none());
    }
}
