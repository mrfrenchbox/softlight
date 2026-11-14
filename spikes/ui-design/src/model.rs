//! Demo show used by the mock-up: a small festival rig with two groups of
//! moving heads, LED bars, an LED screen, media and a scene grid.
//! Nothing here talks to hardware; it only feeds the screens.

use std::collections::BTreeSet;

use egui::{Color32, Pos2, Vec2};

/// Fade time when a look is launched, in seconds.
pub const FADE_SECONDS: f32 = 1.0;
/// Size of the stage drawn on the canvas, in metres.
pub const STAGE_SIZE: Vec2 = Vec2::new(20.0, 12.0);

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Shader,
    Camera,
}

/// Where a fixture parameter takes its value from, shown as a chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Manual,
    Look,
    Video,
    Effect,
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
    pub follows_video: bool,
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

#[derive(Debug, Clone)]
pub struct Media {
    pub name: String,
    pub kind: MediaKind,
    pub hue: f32,
}

#[derive(Debug, Clone)]
pub struct Look {
    pub name: String,
    pub color: Color32,
    pub intensity: f32,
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

#[derive(Debug)]
pub struct Show {
    pub groups: Vec<Group>,
    pub elements: Vec<Element>,
    pub media: Vec<Media>,
    pub tracks: Vec<Track>,
    pub scenes: Vec<String>,
    pub selection: BTreeSet<usize>,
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
    pub fn demo() -> Self {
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
        elements.extend(row("Spot", Kind::Spot, 1, 8, 3.0, 17.0, 9.5, 1));
        elements.extend(row("Wash", Kind::Wash, 2, 6, 4.0, 16.0, 5.0, 3));
        elements.extend(row("Barre", Kind::LedBar, 3, 12, 2.0, 18.0, 7.2, 10));
        Self {
            groups,
            elements,
            media: demo_media(),
            tracks: demo_tracks(),
            scenes: ["Intro", "Couplet", "Refrain", "Break", "Drop", "Final"]
                .map(String::from)
                .to_vec(),
            selection: BTreeSet::new(),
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
        for track in &self.tracks {
            let look = track
                .active
                .and_then(|s| track.cells.get(s))
                .and_then(Option::as_ref);
            #[allow(clippy::cast_possible_truncation)] // a fade fraction, precision irrelevant
            let progress = ((now - track.launched_at) as f32 / FADE_SECONDS).clamp(0.0, 1.0);
            for element in self.elements.iter_mut().filter(|e| e.group == track.group) {
                let (color, level) = look.map_or((element.color, 0.0), |l| (l.color, l.intensity));
                element.color = lerp_color(element.color, color, progress);
                element.intensity += (level * track.level - element.intensity) * progress;
                element.follows_video = look.is_some_and(|l| l.follows_video);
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

    /// Final colour of an element at full level.
    #[must_use]
    pub fn output_color(&self, element: &Element, time: f64) -> Color32 {
        match element.manual_color {
            Some(color) => color,
            None if element.follows_video => video_color(element.pos, time),
            None => element.color,
        }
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

/// Colour of the playing video at a stage position, for pixel-mapped elements.
#[must_use]
pub fn video_color(pos: Pos2, time: f64) -> Color32 {
    #[allow(clippy::cast_possible_truncation)] // animation phase only
    let t = time as f32;
    let u = pos.x / STAGE_SIZE.x;
    let band = 0.5 + 0.5 * (u * 9.0 - t * 2.2).sin();
    hue_color(u * 0.6 + t * 0.05, band)
}

/// A saturated colour from a hue (0..1, wrapping) and a brightness (0..1).
#[must_use]
pub fn hue_color(hue: f32, value: f32) -> Color32 {
    let h = hue.rem_euclid(1.0) * 6.0;
    let channel = |offset: f32| {
        let k = (offset + h).rem_euclid(6.0);
        let c = 1.0 - (k.min(4.0 - k).clamp(0.0, 1.0));
        // Product of two values in 0..1, scaled to a byte.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = (c * value.clamp(0.0, 1.0) * 255.0).round() as u8;
        byte
    };
    Color32::from_rgb(channel(5.0), channel(3.0), channel(1.0))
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
        follows_video: false,
        moving: false,
        manual_intensity: None,
        manual_color: None,
        manual_moving: None,
    }
}

#[allow(clippy::too_many_arguments)] // a compact demo-rig builder
fn row(
    prefix: &str,
    kind: Kind,
    group: usize,
    count: usize,
    x_from: f32,
    x_to: f32,
    y: f32,
    universe: usize,
) -> Vec<Element> {
    (0..count)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)] // tiny counts
            let x = x_from + (x_to - x_from) * i as f32 / (count.max(2) - 1) as f32;
            let address = format!("U{universe}.{:03}", 1 + i * 16);
            element(
                &format!("{prefix} {}", i + 1),
                kind,
                group,
                Pos2::new(x, y),
                &address,
            )
        })
        .collect()
}

fn demo_media() -> Vec<Media> {
    let media = |name: &str, kind, hue| Media {
        name: name.to_owned(),
        kind,
        hue,
    };
    vec![
        media("Boucle néon.mov", MediaKind::Video, 0.85),
        media("Fumée bleue.mov", MediaKind::Video, 0.6),
        media("Vagues", MediaKind::Shader, 0.5),
        media("Plasma", MediaKind::Shader, 0.1),
        media("Caméra NDI scène", MediaKind::Camera, 0.3),
    ]
}

fn look(name: &str, color: Color32, follows_video: bool, moving: bool) -> Option<Look> {
    Some(Look {
        name: name.to_owned(),
        color,
        intensity: 1.0,
        follows_video,
        moving,
    })
}

fn demo_tracks() -> Vec<Track> {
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
    vec![
        track(
            "Écran",
            0,
            vec![
                look("Fumée bleue", blue, true, false),
                look("Boucle néon", magenta, true, false),
                look("Vagues", blue, true, false),
                None,
                look("Plasma", amber, true, false),
                look("Noir doux", Color32::BLACK, false, false),
            ],
        ),
        track(
            "Lyres face",
            1,
            vec![
                look("Douche ambre", amber, false, false),
                look("Croisés bleus", blue, false, false),
                look("Cercle blanc", white, false, true),
                None,
                look("Ballyhoo", magenta, false, true),
                look("Face blanche", white, false, false),
            ],
        ),
        track(
            "Lyres contre",
            2,
            vec![
                look("Contre bleu", blue, false, false),
                look("Contre ambre", amber, false, false),
                look("Suit la vidéo", white, true, false),
                look("Pulse", magenta, false, false),
                None,
                look("Contre blanc", white, false, false),
            ],
        ),
        track(
            "Barres LED",
            3,
            vec![
                None,
                look("Vidéo", white, true, false),
                look("Vidéo", white, true, false),
                look("Chenillard", amber, false, false),
                look("Vidéo", white, true, false),
                None,
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_rig_has_one_screen_and_all_groups() {
        let show = Show::demo();
        assert_eq!(show.group_members(0).count(), 1);
        assert_eq!(show.group_members(1).count(), 8);
        assert_eq!(show.group_members(3).count(), 12);
    }

    #[test]
    fn launching_the_active_look_again_stops_the_track() {
        let mut show = Show::demo();
        show.launch(1, 0, 0.0);
        assert_eq!(show.tracks[1].active, Some(0));
        show.launch(1, 0, 1.0);
        assert_eq!(show.tracks[1].active, None);
    }

    #[test]
    fn empty_cells_cannot_be_launched() {
        let mut show = Show::demo();
        show.launch(0, 3, 0.0);
        assert_eq!(show.tracks[0].active, None);
    }

    #[test]
    fn blackout_wins_over_everything() {
        let mut show = Show::demo();
        show.launch_scene(0, 0.0);
        show.update_playback(5.0);
        let spot = show.elements[1].clone();
        assert!(show.output_level(&spot) > 0.9);
        show.blackout = true;
        assert!(show.output_level(&spot).abs() < f32::EPSILON);
    }

    #[test]
    fn hand_set_values_win_over_the_grid_until_released() {
        let mut show = Show::demo();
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
    fn midi_learn_assigns_one_control_per_parameter() {
        let mut show = Show::demo();
        show.midi_learn = Some("Intensité".to_owned());
        show.finish_midi_learn();
        assert_eq!(show.midi_for("Intensité"), Some("CC 21"));
        assert!(show.midi_learn.is_none());
    }
}
