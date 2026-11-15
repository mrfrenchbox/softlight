//! The demo show and its playback, MadMapper-style. Settings live in a
//! "live" state that the inspector edits; a scene stores a copy of it and
//! can carry a timeline; cues hold a few settings (or an animation) and
//! play on top. Every frame the output is computed with the priority rule:
//! blackout and master, then cues (most recent wins), then the scene and
//! its timeline. Geometry is shared by all scenes.

use std::collections::BTreeSet;
use std::path::Path;

use egui::{Color32, Pos2, Vec2};

use crate::media::{self, Category, Media, Params};
use crate::outputs::{self, Output};
use crate::state::{EffectSlot, ParamKey, Setting, State, Value};
use crate::surfaces::{self, Surface};
use crate::timeline::Timeline;

/// Size of the stage drawn on the canvas, in metres.
pub const STAGE_SIZE: Vec2 = Vec2::new(20.0, 12.0);
/// Default fade time when a scene is launched, in seconds.
pub const DEFAULT_FADE: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Spot,
    Wash,
    LedBar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Layout can be changed.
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

/// Left column tabs: one per kind of thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Surfaces,
    Spots,
    Washes,
    Bars,
    Outputs,
    Groups,
    Media,
}

/// What the inspector shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Fixtures,
    Media(usize),
    Surface(usize),
    Output(usize),
    Group(usize),
    Scene(usize),
    Cue(usize),
}

/// One object of a mixed group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Member {
    Fixture(usize),
    Surface(usize),
}

/// Scene or cue shown in the timeline editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clip {
    Scene(usize),
    Cue(usize),
}

/// Where the value of a setting comes from, for the inspector chips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Scene,
    Modified,
    Timeline,
    Effect,
    Cue(String),
}

/// A group of any objects, in a chosen order (the order effects follow).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Group {
    pub name: String,
    /// Set for the patch groups of one fixture kind; `None` for mixed groups.
    pub kind: Option<Kind>,
    pub members: Vec<Member>,
    /// Locks every member in place on the plan.
    pub locked: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Element {
    pub name: String,
    pub kind: Kind,
    #[serde(with = "crate::fixtures::profile_by_name")]
    pub profile: crate::fixtures::Profile,
    pub group: usize,
    /// Position on stage, in metres (shared by every scene).
    pub pos: Pos2,
    pub address: String,
    /// Fixed in place on the plan.
    pub locked: bool,
    /// The patch fixture this element drives (its number), if patched:
    /// what it is given on the canvas is sent to that fixture in DMX.
    #[serde(default)]
    pub fixture: Option<u32>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    pub name: String,
    pub state: State,
    pub timeline: Timeline,
    pub fade: f32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Cue {
    pub name: String,
    pub state: State,
    pub timeline: Timeline,
}

/// Drawing aids shared with the outputs: where the pointer is on the plan
/// and the outline being drawn, so they can be seen on the real projection.
#[derive(Debug, Default, Clone)]
pub struct EditAids {
    /// Pointer position on the plan, in stage metres, when over the canvas.
    pub pointer: Option<Pos2>,
    /// Points placed so far with the drawing tool.
    pub draft: Vec<Pos2>,
    /// Whether the outputs show the cursor, the selection and the draft.
    pub on_outputs: bool,
    /// What the drawing tool makes, while it is active.
    pub pen: Option<PenTarget>,
}

/// What the point-by-point drawing tool makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenTarget {
    /// A quad from four clicks: it warps like any quad.
    Quad,
    /// A free shape, closed by clicking its first point again.
    Shape,
    /// A cut-out inside a surface.
    Cutout(usize),
}

impl EditAids {
    /// Starts the drawing tool, dropping any unfinished outline.
    pub fn start_pen(&mut self, target: PenTarget) {
        self.draft.clear();
        self.pen = Some(target);
    }

    pub fn cancel_pen(&mut self) {
        self.draft.clear();
        self.pen = None;
    }
}

#[derive(Debug)]
pub struct Show {
    pub groups: Vec<Group>,
    pub elements: Vec<Element>,
    pub surfaces: Vec<Surface>,
    pub outputs: Vec<Output>,
    pub library: Vec<Media>,
    /// Folder of the user's own ISF shaders (materials and effects).
    pub materials_dir: std::path::PathBuf,
    /// What the inspector edits: the running scene plus changes made since.
    pub live: State,
    /// What is sent out this frame, after timelines and cues.
    pub output: State,
    /// The output before tempo effects, which fades start from.
    base_output: State,
    pub scenes: Vec<Scene>,
    pub cues: Vec<Cue>,
    pub current_scene: Option<usize>,
    scene_started: f64,
    fade: Option<(State, f64, f32)>,
    /// Running cues with their start time, oldest first.
    pub active_cues: Vec<(usize, f64)>,
    pub clip: Option<Clip>,
    pub selection: BTreeSet<usize>,
    pub focus: Focus,
    pub tab: Tab,
    pub bpm: f32,
    pub master: f32,
    pub blackout: bool,
    pub mode: Mode,
    pub view: View,
    pub midi_learn: Option<MidiTarget>,
    /// Controls assigned so far: what they drive, and the control.
    pub midi_map: Vec<(MidiTarget, String)>,
    /// Current time, kept so scene and cue actions can be called anywhere.
    pub now: f64,
    pub aids: EditAids,
    /// How finely the mock-up computes surface pictures.
    pub render_quality: crate::render::Quality,
}

impl Show {
    /// A new show: nothing patched, no surface, no output; the built-in
    /// materials and the user's own are in the library.
    #[must_use]
    pub fn empty(materials: &Path) -> Self {
        Self::with(Vec::new(), Vec::new(), Vec::new(), Vec::new(), media::built_in_library(materials), materials)
    }

    /// The demonstration show: a rig, surfaces, outputs, sample media,
    /// scenes and cues, to try everything out.
    #[must_use]
    pub fn demo(samples: &Path, materials: &Path) -> Self {
        let mut elements = row("Spot", Kind::Spot, 0, 8, (3.0, 17.0), 9.5, 1);
        elements.extend(row("Wash", Kind::Wash, 1, 6, (4.0, 16.0), 5.0, 3));
        elements.extend(row("Barre", Kind::LedBar, 2, 12, (2.0, 18.0), 7.2, 10));
        let groups = crate::demo::groups(&elements);
        let mut show = Self::with(groups, elements, surfaces::demo(), outputs::demo(), media::library(samples, materials), materials);
        crate::demo::build(&mut show);
        show
    }

    pub(crate) fn with(groups: Vec<Group>, elements: Vec<Element>, surfaces: Vec<Surface>, outputs: Vec<Output>, library: Vec<Media>, materials: &Path) -> Self {
        Self {
            groups,
            elements,
            surfaces,
            outputs,
            library,
            materials_dir: materials.to_path_buf(),
            live: State::default(),
            output: State::default(),
            base_output: State::default(),
            scenes: Vec::new(),
            cues: Vec::new(),
            current_scene: None,
            scene_started: 0.0,
            fade: None,
            active_cues: Vec::new(),
            clip: None,
            selection: BTreeSet::new(),
            focus: Focus::Fixtures,
            tab: Tab::Surfaces,
            bpm: 128.0,
            master: 1.0,
            blackout: false,
            mode: Mode::Edit,
            view: View::Canvas,
            midi_learn: None,
            midi_map: vec![(MidiTarget::named("master", "Master"), "CC 7".to_owned())],
            now: 0.0,
            aids: EditAids::default(),
            render_quality: crate::render::Quality::Sharp,
        }
    }

    /// Reloads the user's shaders whose file changed, adds new ones and
    /// marks deleted ones, keeping every library index in place.
    pub fn reload_user_materials(&mut self) {
        let files = media::user_shaders(&self.materials_dir);
        for path in &files {
            let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            match self.library.iter().position(|m| m.user_file() == Some(path.as_path())) {
                Some(index) => {
                    let (changed, version) = match &self.library[index].source {
                        media::Source::Shader(s) => (s.modified != modified, s.version + 1),
                        media::Source::File(_) => (false, 0),
                    };
                    if changed {
                        self.library[index] = media::load_user_shader(path, version);
                    }
                }
                None => self.library.push(media::load_user_shader(path, 0)),
            }
        }
        for entry in &mut self.library {
            if let Some(path) = entry.user_file().map(std::path::Path::to_path_buf)
                && !files.contains(&path)
                && entry.error().is_none()
            {
                let gone = media::ShaderSource::new(media::Origin::File(path), String::new(), 0, None);
                entry.source = media::Source::Shader(std::sync::Arc::new(gone));
            }
        }
    }

    /// Writes a new material from the template in the user's folder and
    /// selects it. Returns its path.
    pub fn new_user_material(&mut self) -> std::io::Result<std::path::PathBuf> {
        std::fs::create_dir_all(&self.materials_dir)?;
        let path = (1..)
            .map(|n| self.materials_dir.join(format!("mon-materiau-{n}.fs")))
            .find(|p| !p.exists())
            .unwrap_or_else(|| self.materials_dir.join("mon-materiau.fs"));
        std::fs::write(&path, crate::builtin_shaders::TEMPLATE)?;
        self.reload_user_materials();
        if let Some(index) = self.library.iter().position(|m| m.user_file() == Some(path.as_path())) {
            self.focus = Focus::Media(index);
        }
        Ok(path)
    }

    /// Index of a library entry by name.
    #[must_use]
    pub fn find_media(&self, name: &str) -> Option<usize> {
        self.library.iter().position(|m| m.name == name)
    }

    /// Fixtures of a group, in the group's order.
    pub fn group_members(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups.get(group).into_iter().flat_map(|g| g.members.iter()).filter_map(|m| match m {
            Member::Fixture(i) => Some(*i),
            Member::Surface(_) => None,
        })
    }

    /// Surfaces of a group, in the group's order.
    pub fn group_surfaces(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups.get(group).into_iter().flat_map(|g| g.members.iter()).filter_map(|m| match m {
            Member::Surface(i) => Some(*i),
            Member::Fixture(_) => None,
        })
    }

    /// Area covered by a group's surfaces, for a picture spread over them.
    #[must_use]
    pub fn group_bounds(&self, group: usize) -> Option<egui::Rect> {
        let points: Vec<Pos2> = self.group_surfaces(group).filter_map(|s| self.surfaces.get(s)).flat_map(|s| s.shape.outline()).collect();
        (!points.is_empty()).then(|| egui::Rect::from_points(&points))
    }

    /// Area a surface's picture is stretched over: the group's when the
    /// picture is spread, otherwise the surface's own bounds.
    #[must_use]
    pub fn picture_bounds(&self, surface: usize) -> egui::Rect {
        let own = || self.surfaces.get(surface).map_or(egui::Rect::NOTHING, |s| egui::Rect::from_points(&s.shape.outline()));
        self.output.index(Setting::SurfaceSpan(surface)).and_then(|g| self.group_bounds(g)).unwrap_or_else(own)
    }

    /// Real width per height of what a surface's picture covers: the group's
    /// area when the picture is spread, otherwise the surface itself.
    #[must_use]
    pub fn surface_aspect(&self, surface: usize) -> f32 {
        if self.output.index(Setting::SurfaceSpan(surface)).is_some() {
            let bounds = self.picture_bounds(surface);
            return (bounds.width() / bounds.height().max(1e-3)).max(1e-3);
        }
        self.surfaces.get(surface).map_or(1.0, |s| s.shape.physical_aspect())
    }

    /// Makes a surface cover an output's zone exactly.
    pub fn fit_surface_to_output(&mut self, surface: usize, output: usize) {
        let Some(zone) = self.outputs.get(output).map(|o| o.region) else { return };
        if let Some(s) = self.surfaces.get_mut(surface) {
            s.shape.fit_into(zone);
        }
    }

    /// Gives a surface the media's proportions: a straight rectangle with
    /// the same centre and width.
    pub fn shape_surface_like_media(&mut self, surface: usize, media_aspect: f32) {
        let Some(s) = self.surfaces.get_mut(surface) else { return };
        let bounds = egui::Rect::from_points(&s.shape.outline());
        let width = bounds.width();
        s.shape.fit_into(egui::Rect::from_center_size(bounds.center(), Vec2::new(width, width / media_aspect.max(1e-3))));
    }

    /// Straightens a surface into the rectangle around it.
    pub fn straighten_surface(&mut self, surface: usize) {
        if let Some(s) = self.surfaces.get_mut(surface) {
            let bounds = egui::Rect::from_points(&s.shape.outline());
            s.shape.fit_into(bounds);
        }
    }

    /// The output whose zone holds most of a surface, if any.
    #[must_use]
    pub fn output_of_surface(&self, surface: usize) -> Option<usize> {
        let center = self.surfaces.get(surface).map(|s| egui::Rect::from_points(&s.shape.outline()).center())?;
        self.outputs.iter().position(|o| o.region.contains(center))
    }

    /// Value of a fixture attribute as sent out (before master and blackout).
    #[must_use]
    pub fn attr(&self, fixture: usize, attribute: crate::fixtures::Attribute) -> f32 {
        self.output.number(attr_setting(fixture, attribute), attribute.default_value())
    }

    /// A copy of a library entry, to use the same media with other settings.
    pub fn duplicate_media(&mut self, media: usize) {
        let Some(mut copy) = self.library.get(media).cloned() else { return };
        copy.name = format!("{} (variante)", copy.name);
        self.library.push(copy);
        self.focus = Focus::Media(self.library.len() - 1);
    }

    /// Writes an effect on one attribute of every given fixture, offset
    /// along their order by `spread` of a cycle.
    pub fn set_attr_effect(&mut self, fixtures: &[usize], attribute: crate::fixtures::Attribute, effect: Option<crate::fixtures::AttributeEffect>, spread: f32) {
        #[allow(clippy::cast_precision_loss)] // small counts
        let count = fixtures.len().max(1) as f32;
        for (position, fixture) in fixtures.iter().enumerate() {
            let setting = Setting::AttrFx(*fixture, attribute);
            match effect {
                Some(fx) => {
                    #[allow(clippy::cast_precision_loss)] // small counts
                    let phase = spread * position as f32 / count;
                    self.live.set(setting, Value::Effect(crate::fixtures::AttributeEffect { phase, ..fx }));
                }
                None => self.live.remove(setting),
            }
        }
    }

    pub fn kind_members(&self, kind: Kind) -> impl Iterator<Item = usize> + '_ {
        self.elements
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.kind == kind)
            .map(|(i, _)| i)
    }

    pub fn select_group(&mut self, group: usize) {
        self.selection = self.group_members(group).collect();
        self.focus = Focus::Fixtures;
    }

    /// The fixtures selected, in group order when a group was picked.
    #[must_use]
    pub fn selection_in_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = Vec::with_capacity(self.selection.len());
        let in_groups = (0..self.groups.len()).flat_map(|g| self.group_members(g).collect::<Vec<_>>());
        for i in in_groups.chain(self.selection.iter().copied()) {
            if self.selection.contains(&i) && !order.contains(&i) {
                order.push(i);
            }
        }
        order
    }

    pub fn add_surface(&mut self, surface: Surface) {
        self.surfaces.push(surface);
        let index = self.surfaces.len() - 1;
        self.live
            .set(Setting::SurfaceOpacity(index), Value::Number(1.0));
        self.focus = Focus::Surface(index);
        // A new surface is edited in its own tab.
        self.tab = Tab::Surfaces;
    }

    /// Swaps two surfaces' layers, moving their settings everywhere with them.
    pub fn swap_surfaces(&mut self, a: usize, b: usize) {
        self.surfaces.swap(a, b);
        let swap = |state: &mut State| swap_surface_settings(state, a, b);
        swap(&mut self.live);
        for scene in &mut self.scenes {
            swap(&mut scene.state);
        }
        for cue in &mut self.cues {
            swap(&mut cue.state);
        }
        for member in self.groups.iter_mut().flat_map(|g| g.members.iter_mut()) {
            match member {
                Member::Surface(i) if *i == a => *i = b,
                Member::Surface(i) if *i == b => *i = a,
                _ => {}
            }
        }
        for lane in self.timelines_mut().flat_map(|t| t.lanes.iter_mut()) {
            match surface_of(lane.setting) {
                Some(i) if i == a => lane.setting = rebind_surface(lane.setting, b),
                Some(i) if i == b => lane.setting = rebind_surface(lane.setting, a),
                _ => {}
            }
        }
        if let Some(PenTarget::Cutout(i)) = &mut self.aids.pen {
            *i = if *i == a { b } else if *i == b { a } else { *i };
        }
    }

    /// Every scene and cue timeline.
    fn timelines_mut(&mut self) -> impl Iterator<Item = &mut Timeline> {
        self.scenes.iter_mut().map(|s| &mut s.timeline).chain(self.cues.iter_mut().map(|c| &mut c.timeline))
    }

    pub fn delete_surface(&mut self, index: usize) {
        if index >= self.surfaces.len() {
            return;
        }
        let last = self.surfaces.len() - 1;
        for i in index..last {
            self.swap_surfaces(i, i + 1);
        }
        self.surfaces.pop();
        let gone = |s: Setting| surface_of(s) != Some(last);
        self.live = self.live.subset(gone);
        for scene in &mut self.scenes {
            scene.state = scene.state.subset(gone);
        }
        for cue in &mut self.cues {
            cue.state = cue.state.subset(gone);
        }
        for group in &mut self.groups {
            group.members.retain(|m| *m != Member::Surface(last));
        }
        for timeline in self.timelines_mut() {
            timeline.lanes.retain(|lane| surface_of(lane.setting) != Some(last));
        }
        if matches!(self.aids.pen, Some(PenTarget::Cutout(_))) {
            self.aids.cancel_pen();
        }
        self.focus = Focus::Fixtures;
    }

    pub fn duplicate_surface(&mut self, index: usize) {
        let Some(mut copy) = self.surfaces.get(index).cloned() else {
            return;
        };
        copy.name = format!("{} (copie)", copy.name);
        copy.shape.translate(Vec2::new(0.5, 0.5));
        self.surfaces.push(copy);
        let new = self.surfaces.len() - 1;
        // The copy plays the same in every scene and cue; it is not spread
        // over the original's group, which it is not part of.
        let copy_into = |state: &mut State| {
            let copied = state.subset(|s| surface_of(s) == Some(index) && !matches!(s, Setting::SurfaceSpan(_)));
            for (setting, value) in copied.iter() {
                state.set(rebind_surface(*setting, new), value.clone());
            }
        };
        copy_into(&mut self.live);
        for scene in &mut self.scenes {
            copy_into(&mut scene.state);
        }
        for cue in &mut self.cues {
            copy_into(&mut cue.state);
        }
        self.focus = Focus::Surface(new);
    }

    /// Plays a media on a surface (in the live state).
    pub fn set_surface_media(&mut self, surface: usize, media: usize) {
        if self
            .library
            .get(media)
            .is_some_and(|m| m.category == Category::Effect)
        {
            self.live
                .edit_effects(Setting::SurfaceEffects(surface), |list| {
                    list.push(EffectSlot { media, amount: 0.5 })
                });
        } else {
            self.live
                .set(Setting::SurfaceMedia(surface), Value::Media(Some(media)));
        }
    }

    // ------------------------------------------------------------ scenes

    /// Launches a scene: fades from what is out now to the scene's state.
    pub fn launch_scene(&mut self, index: usize) {
        let Some(scene) = self.scenes.get(index) else {
            return;
        };
        // From what is out before tempo effects: they keep running on top
        // of the fade instead of being counted twice.
        self.fade = Some((self.base_output.clone(), self.now, scene.fade));
        self.live = scene.state.clone();
        self.current_scene = Some(index);
        self.scene_started = self.now;
        self.clip = Some(Clip::Scene(index));
    }

    /// Go: the next scene in the conductor.
    pub fn go(&mut self) {
        let next = self
            .current_scene
            .map_or(0, |s| (s + 1) % self.scenes.len().max(1));
        self.launch_scene(next);
    }

    /// Saves what is live as a new scene and makes it current.
    pub fn store_scene(&mut self) {
        let name = format!("Scène {}", self.scenes.len() + 1);
        self.scenes.push(Scene {
            name,
            state: self.live.clone(),
            timeline: Timeline::default(),
            fade: DEFAULT_FADE,
        });
        self.current_scene = Some(self.scenes.len() - 1);
        self.scene_started = self.now;
        self.clip = self.current_scene.map(Clip::Scene);
    }

    /// Writes what is live into the current scene.
    pub fn update_scene(&mut self) {
        if let Some(scene) = self.current_scene.and_then(|i| self.scenes.get_mut(i)) {
            scene.state = self.live.clone();
        }
    }

    /// Puts the selected fixtures (or the focused surface) back to what the
    /// current scene says, dropping changes made since.
    pub fn revert_selection(&mut self) {
        let Some(scene) = self.current_scene.and_then(|i| self.scenes.get(i)) else {
            return;
        };
        // Only what the inspector shows: the selected fixtures, or the surface.
        let fixtures = if self.focus == Focus::Fixtures { self.selection.clone() } else { BTreeSet::new() };
        let surface = match self.focus {
            Focus::Surface(i) => Some(i),
            _ => None,
        };
        let concerned = |s: Setting| {
            fixture_of(s).is_some_and(|f| fixtures.contains(&f))
                || (surface.is_some() && surface_of(s) == surface)
        };
        let saved = scene.state.subset(concerned);
        self.live = self.live.subset(|s| !concerned(s));
        self.live.apply(&saved);
    }

    /// Whether live settings differ from the saved current scene.
    #[must_use]
    pub fn scene_modified(&self) -> bool {
        self.current_scene
            .and_then(|i| self.scenes.get(i))
            .is_some_and(|s| s.state != self.live)
    }

    // ------------------------------------------------------------ cues

    /// A new cue holding the settings of what is selected.
    pub fn new_cue_from_selection(&mut self) {
        let fixtures = if self.focus == Focus::Fixtures { self.selection.clone() } else { BTreeSet::new() };
        let surface = match self.focus {
            Focus::Surface(i) => Some(i),
            _ => None,
        };
        let state = self.live.subset(|s| {
            fixture_of(s).is_some_and(|f| fixtures.contains(&f))
                || (surface.is_some() && surface_of(s) == surface)
        });
        let name = format!("Cue {}", self.cues.len() + 1);
        self.cues.push(Cue {
            name,
            state,
            timeline: Timeline {
                looped: false,
                length_beats: 4.0,
                lanes: Vec::new(),
            },
        });
        let index = self.cues.len() - 1;
        self.clip = Some(Clip::Cue(index));
        self.focus = Focus::Cue(index);
    }

    /// Starts a cue, or stops it if it is running.
    pub fn toggle_cue(&mut self, index: usize) {
        if let Some(pos) = self.active_cues.iter().position(|(i, _)| *i == index) {
            self.active_cues.remove(pos);
        } else if index < self.cues.len() {
            self.active_cues.push((index, self.now));
        }
    }

    /// Deletes a cue; running cues and the timeline editor keep pointing
    /// at the same cues.
    pub fn delete_cue(&mut self, index: usize) {
        if index >= self.cues.len() {
            return;
        }
        self.cues.remove(index);
        self.active_cues.retain(|(i, _)| *i != index);
        for (i, _) in &mut self.active_cues {
            if *i > index {
                *i -= 1;
            }
        }
        self.clip = match self.clip {
            Some(Clip::Cue(i)) if i == index => None,
            Some(Clip::Cue(i)) if i > index => Some(Clip::Cue(i - 1)),
            other => other,
        };
        self.focus = Focus::Fixtures;
    }

    /// Deletes a scene; the running scene keeps running if it is another.
    pub fn delete_scene(&mut self, index: usize) {
        if index >= self.scenes.len() {
            return;
        }
        self.scenes.remove(index);
        self.current_scene = match self.current_scene {
            Some(i) if i == index => None,
            Some(i) if i > index => Some(i - 1),
            other => other,
        };
        self.clip = match self.clip {
            Some(Clip::Scene(i)) if i == index => None,
            Some(Clip::Scene(i)) if i > index => Some(Clip::Scene(i - 1)),
            other => other,
        };
        self.focus = Focus::Fixtures;
    }

    /// Whether shapes, cut-outs, outputs and the patch may be changed
    /// (Edit mode); Live mode locks them during a show.
    #[must_use]
    pub fn layout_editable(&self) -> bool {
        self.mode == Mode::Edit
    }

    #[must_use]
    pub fn cue_running(&self, index: usize) -> bool {
        self.active_cues.iter().any(|(i, _)| *i == index)
    }

    /// The scene or cue shown in the timeline editor.
    pub fn clip_timeline_mut(&mut self) -> Option<&mut Timeline> {
        match self.clip? {
            Clip::Scene(i) => self.scenes.get_mut(i).map(|s| &mut s.timeline),
            Clip::Cue(i) => self.cues.get_mut(i).map(|c| &mut c.timeline),
        }
    }

    /// Beats since the clip in the editor started (scene or running cue).
    #[must_use]
    pub fn clip_elapsed_beats(&self) -> Option<f32> {
        let started = match self.clip? {
            Clip::Scene(i) if self.current_scene == Some(i) => self.scene_started,
            Clip::Cue(i) => self.active_cues.iter().find(|(c, _)| *c == i)?.1,
            Clip::Scene(_) => return None,
        };
        Some(self.beats_since(started))
    }

    fn beats_since(&self, start: f64) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a beat count, precision irrelevant
        let beats = ((self.now - start) * f64::from(self.bpm) / 60.0) as f32;
        beats
    }

    // ------------------------------------------------------------ output

    /// Computes the output for this frame (priority rule of the spec).
    pub fn update(&mut self, now: f64) {
        self.now = now;
        let mut out = self.live.clone();
        if let Some(scene) = self.current_scene.and_then(|i| self.scenes.get(i)) {
            let (beat, _) = scene
                .timeline
                .position(self.beats_since(self.scene_started));
            out.apply(&scene.timeline.evaluate(beat));
        }
        out = self.apply_fade(out);
        let mut finished = Vec::new();
        for (index, started) in &self.active_cues {
            let Some(cue) = self.cues.get(*index) else {
                continue;
            };
            out.apply(&cue.state);
            let (beat, done) = cue.timeline.position(self.beats_since(*started));
            out.apply(&cue.timeline.evaluate(beat));
            if done && !cue.timeline.lanes.is_empty() {
                finished.push(*index);
            }
        }
        self.active_cues.retain(|(i, _)| !finished.contains(i));
        self.base_output = out.clone();
        self.output = self.apply_attribute_effects(out);
    }

    /// Runs every attribute effect on top of its base value, on the show's
    /// tempo clock so effects started at different times stay in sync.
    fn apply_attribute_effects(&self, mut out: State) -> State {
        #[allow(clippy::cast_possible_truncation)] // a beat count
        let beats = (self.now * f64::from(self.bpm) / 60.0) as f32;
        let effects: Vec<(Setting, f32, crate::fixtures::AttributeEffect)> = out
            .iter()
            .filter_map(|(s, v)| match v {
                Value::Effect(fx) => self.effect_target(*s, &out).map(|(target, default)| (target, default, *fx)),
                _ => None,
            })
            .collect();
        for (setting, default, fx) in effects {
            let base = out.number(setting, default);
            out.set(setting, Value::Number(fx.apply(base, beats)));
        }
        out
    }

    /// The setting a tempo effect moves, with that setting's default value.
    fn effect_target(&self, fx: Setting, out: &State) -> Option<(Setting, f32)> {
        match fx {
            Setting::AttrFx(i, a) => Some((attr_setting(i, a), a.default_value())),
            Setting::SurfaceParamFx(i, key) => {
                let media = out.media(Setting::SurfaceMedia(i)).unwrap_or(0);
                Some((Setting::SurfaceParam(i, key), self.media_params(media).number(key.index())))
            }
            Setting::MediaParamFx(m, key) => {
                let base = self.library.get(m).map(|media| media.defaults).unwrap_or_default();
                Some((Setting::MediaParam(m, key), base.number(key.index())))
            }
            Setting::SurfaceOpacityFx(i) => Some((Setting::SurfaceOpacity(i), 1.0)),
            Setting::SurfaceAdjustFx(i, a) => Some((Setting::SurfaceAdjust(i, a), a.neutral())),
            _ => None,
        }
    }

    fn apply_fade(&mut self, target: State) -> State {
        let Some((from, started, duration)) = &self.fade else {
            return target;
        };
        #[allow(clippy::cast_possible_truncation)] // a fade fraction
        let t = ((self.now - started) as f32 / duration.max(0.01)).clamp(0.0, 1.0);
        if t >= 1.0 {
            self.fade = None;
            return target;
        }
        // A setting set on one side only fades from or to its resting value
        // (an intensity missing from the new scene fades to 0, not at once).
        let mut from = from.clone();
        let mut target = target;
        let missing_in_target: Vec<Setting> = from.iter().map(|(s, _)| *s).filter(|s| !target.contains(*s)).collect();
        let missing_in_from: Vec<Setting> = target.iter().map(|(s, _)| *s).filter(|s| !from.contains(*s)).collect();
        for setting in missing_in_target {
            if let Some(rest) = self.resting_value(setting) {
                target.set(setting, rest);
            }
        }
        for setting in missing_in_from {
            if let Some(rest) = self.resting_value(setting) {
                from.set(setting, rest);
            }
        }
        from.blend(&target, t)
    }

    /// The value a setting has when nothing sets it, for settings that can
    /// fade; `None` for the others (media, lists), which switch.
    fn resting_value(&self, setting: Setting) -> Option<Value> {
        let number = |v: f32| Some(Value::Number(v));
        match setting {
            Setting::FixtureIntensity(_) => number(0.0),
            Setting::FixtureColor(_) => Some(Value::Color(Color32::WHITE)),
            Setting::SurfaceOpacity(_) => number(1.0),
            Setting::SurfaceAdjust(_, a) => number(a.neutral()),
            Setting::Attr(_, a) => number(a.default_value()),
            Setting::MediaParam(m, key) => self.library.get(m).map(|m| Value::Number(m.defaults.number(key.index()))),
            Setting::SurfaceParam(s, key) => {
                let media = self.base_output.media(Setting::SurfaceMedia(s))?;
                number(self.media_params(media).number(key.index()))
            }
            _ => None,
        }
    }

    /// Where the value of a setting comes from, for the inspector chips.
    #[must_use]
    pub fn origin(&self, setting: Setting) -> Origin {
        if let Some((index, _)) = self.active_cues.iter().rev().find(|(i, _)| {
            self.cues
                .get(*i)
                .is_some_and(|c| c.state.contains(setting) || c.timeline.animates(setting))
        }) {
            return Origin::Cue(self.cues[*index].name.clone());
        }
        if let Some(fx) = effect_setting(setting)
            && self.output.effect(fx).is_some()
        {
            return Origin::Effect;
        }
        let scene = self.current_scene.and_then(|i| self.scenes.get(i));
        if scene.is_some_and(|s| s.timeline.animates(setting)) {
            return Origin::Timeline;
        }
        if scene.is_some_and(|s| s.state.get(setting) != self.live.get(setting)) {
            return Origin::Modified;
        }
        Origin::Scene
    }

    /// Output level of a fixture after blackout and master.
    #[must_use]
    pub fn fixture_level(&self, index: usize) -> f32 {
        if self.blackout {
            return 0.0;
        }
        self.output.number(Setting::FixtureIntensity(index), 0.0) * self.master
    }

    /// Output colour of a fixture, before pixel mapping.
    #[must_use]
    pub fn fixture_color(&self, index: usize) -> Color32 {
        self.output
            .color(Setting::FixtureColor(index), Color32::WHITE)
    }

    /// A media's settings as they are out now: its defaults, changed by
    /// the scene, timelines, cues and tempo effects.
    #[must_use]
    pub fn media_params(&self, media: usize) -> Params {
        let Some(entry) = self.library.get(media) else { return Params::default() };
        self.params_over(entry.defaults, entry.inputs(), |key| Setting::MediaParam(media, key))
    }

    /// `base` with every input that `setting` sets in the output replaced.
    fn params_over(&self, mut base: Params, inputs: &[crate::isf::Input], setting: impl Fn(ParamKey) -> Setting) -> Params {
        use crate::isf::InputKind;
        for (index, input) in inputs.iter().enumerate().take(base.values.len()) {
            let key = setting(ParamKey::of(index));
            match input.kind {
                InputKind::Color { .. } => {
                    let [r, g, b, a] = base.values[index];
                    let default = Color32::from_rgba_unmultiplied(crate::render::byte(r), crate::render::byte(g), crate::render::byte(b), crate::render::byte(a));
                    let c = self.output.color(key, default).to_srgba_unmultiplied();
                    base.values[index] = c.map(|v| f32::from(v) / 255.0);
                }
                InputKind::Image => {}
                _ => base.values[index][0] = self.output.number(key, base.values[index][0]),
            }
        }
        base
    }

    /// Label of input `key` of `media`, in lower case for compound labels.
    #[must_use]
    pub fn input_label(&self, media: Option<usize>, key: ParamKey) -> String {
        media
            .and_then(|m| self.library.get(m))
            .and_then(|m| m.inputs().get(key.index()))
            .map_or_else(|| format!("réglage {}", key.index() + 1), |i| i.label.to_lowercase())
    }
    /// A readable name for a setting, for timeline lanes and chips.
    #[must_use]
    pub fn setting_label(&self, setting: Setting) -> String {
        let surface = |i: usize| {
            self.surfaces
                .get(i)
                .map_or("?", |s| s.name.as_str())
                .to_owned()
        };
        let fixture = |i: usize| {
            self.elements
                .get(i)
                .map_or("?", |e| e.name.as_str())
                .to_owned()
        };
        let media_name = |m: usize| self.library.get(m).map_or("?", |m| m.name.as_str()).to_owned();
        let surface_input = |i: usize, key: ParamKey| self.input_label(self.live.media(Setting::SurfaceMedia(i)), key);
        match setting {
            Setting::SurfaceMedia(i) => format!("{} · média", surface(i)),
            Setting::SurfaceEffects(i) => format!("{} · effets", surface(i)),
            Setting::SurfaceOpacity(i) => format!("{} · opacité", surface(i)),
            Setting::SurfaceVisible(i) => format!("{} · visible", surface(i)),
            Setting::FixtureIntensity(i) => format!("{} · intensité", fixture(i)),
            Setting::FixtureColor(i) => format!("{} · couleur", fixture(i)),
            Setting::FixturePixelMap(i) => format!("{} · pixel mapping", fixture(i)),
            Setting::Attr(i, a) => format!("{} · {}", fixture(i), a.label().to_lowercase()),
            Setting::AttrFx(i, a) => format!("{} · effet {}", fixture(i), a.label().to_lowercase()),
            Setting::SurfaceParam(i, key) => format!("{} · {}", surface(i), surface_input(i, key)),
            Setting::SurfaceParamFx(i, key) => format!("{} · tempo sur {}", surface(i), surface_input(i, key)),
            Setting::SurfaceSpan(i) => format!("{} · image étalée", surface(i)),
            Setting::SurfaceAdjust(i, a) => format!("{} · {}", surface(i), a.label().to_lowercase()),
            Setting::SurfaceBlend(i) => format!("{} · fusion", surface(i)),
            Setting::SurfaceOpacityFx(i) => format!("{} · tempo sur opacité", surface(i)),
            Setting::SurfaceAdjustFx(i, a) => format!("{} · tempo sur {}", surface(i), a.label().to_lowercase()),
            Setting::MediaParam(m, key) => format!("{} · {}", media_name(m), self.input_label(Some(m), key)),
            Setting::MediaParamFx(m, key) => format!("{} · tempo sur {}", media_name(m), self.input_label(Some(m), key)),
        }
    }

    /// Settings of what is in focus that a timeline can animate.
    #[must_use]
    pub fn animatable_settings(&self) -> Vec<Setting> {
        match self.focus {
            Focus::Surface(i) => {
                let mut list = vec![Setting::SurfaceOpacity(i)];
                if let Some(m) = self.live.media(Setting::SurfaceMedia(i)) {
                    list.extend(self.number_inputs(m).map(|key| Setting::SurfaceParam(i, key)));
                }
                list.extend(crate::state::Adjust::ALL.map(|a| Setting::SurfaceAdjust(i, a)));
                list
            }
            Focus::Media(m) => self.media_param_settings(m),
            Focus::Fixtures => self
                .selection
                .iter()
                .take(8)
                .flat_map(|i| {
                    let profile = self.elements[*i].profile;
                    let mut list = vec![Setting::FixtureIntensity(*i), Setting::FixtureColor(*i)];
                    list.extend(profile.attributes.iter().filter(|a| **a != crate::fixtures::Attribute::Dimmer).map(|a| Setting::Attr(*i, *a)));
                    list
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A surface's media settings as they are out now: the media's own
    /// settings, overridden by what this surface sets.
    #[must_use]
    pub fn surface_params(&self, surface: usize, media: usize) -> Params {
        let base = self.media_params(media);
        let inputs = self.library.get(media).map_or(&[][..], Media::inputs);
        self.params_over(base, inputs, |key| Setting::SurfaceParam(surface, key))
    }

    /// Keys of a media's inputs that are numbers (sliders, lists, switches).
    fn number_inputs(&self, media: usize) -> impl Iterator<Item = ParamKey> + '_ {
        self.library
            .get(media)
            .map(Media::inputs)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter(|(_, i)| i.is_number())
            .map(|(index, _)| ParamKey::of(index))
    }

    fn media_param_settings(&self, media: usize) -> Vec<Setting> {
        self.number_inputs(media).map(|key| Setting::MediaParam(media, key)).collect()
    }
    /// The value a setting has right now, as a timeline key.
    #[must_use]
    pub fn current_value(&self, setting: Setting) -> Value {
        match setting {
            Setting::FixtureColor(i) => {
                Value::Color(self.output.color(setting, self.fixture_color(i)))
            }
            Setting::MediaParam(m, key) => Value::Number(self.media_params(m).number(key.index())),
            Setting::SurfaceParam(s, key) => {
                let media = self.output.media(Setting::SurfaceMedia(s)).unwrap_or(0);
                Value::Number(self.surface_params(s, media).number(key.index()))
            }
            Setting::Attr(i, a) => Value::Number(self.attr(i, a)),
            Setting::FixtureIntensity(_) => Value::Number(self.output.number(setting, 0.0)),
            Setting::SurfaceAdjust(_, a) => Value::Number(self.output.number(setting, a.neutral())),
            other => Value::Number(self.output.number(other, 1.0)),
        }
    }

    /// The MIDI control assigned to a target (by its key), if any.
    #[must_use]
    pub fn midi_for(&self, key: &str) -> Option<&str> {
        self.midi_map.iter().find(|(t, _)| t.key == key).map(|(_, c)| c.as_str())
    }

    /// Whether `key` is waiting for a control to be moved.
    #[must_use]
    pub fn midi_learning(&self, key: &str) -> bool {
        self.midi_learn.as_ref().is_some_and(|t| t.key == key)
    }

    /// Name of what a MIDI assignment drives, as it is called now.
    #[must_use]
    pub fn midi_label(&self, target: &MidiTarget) -> String {
        target.setting.map_or_else(|| target.label.clone(), |s| self.setting_label(s))
    }

    /// Completes a MIDI learn with a simulated control number.
    pub fn finish_midi_learn(&mut self) {
        if let Some(target) = self.midi_learn.take() {
            let control = format!("CC {}", 20 + self.midi_map.len());
            self.midi_map.retain(|(t, _)| t.key != target.key);
            self.midi_map.push((target, control));
        }
    }
}

/// What a MIDI control drives. The key stays the same when things are
/// renamed, so an assignment never gets lost.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MidiTarget {
    pub key: String,
    /// Name at the time of assignment, for targets that are not one setting.
    pub label: String,
    pub setting: Option<Setting>,
}

impl MidiTarget {
    #[must_use]
    pub fn of(setting: Setting) -> Self {
        Self { key: format!("{setting:?}"), label: String::new(), setting: Some(setting) }
    }

    #[must_use]
    pub fn named(key: &str, label: &str) -> Self {
        Self { key: key.to_owned(), label: label.to_owned(), setting: None }
    }
}
/// The surface a setting belongs to, if any.
#[must_use]
pub const fn surface_of(setting: Setting) -> Option<usize> {
    match setting {
        Setting::SurfaceMedia(i)
        | Setting::SurfaceEffects(i)
        | Setting::SurfaceOpacity(i)
        | Setting::SurfaceVisible(i)
        | Setting::SurfaceParam(i, _)
        | Setting::SurfaceParamFx(i, _)
        | Setting::SurfaceSpan(i)
        | Setting::SurfaceAdjust(i, _)
        | Setting::SurfaceBlend(i)
        | Setting::SurfaceOpacityFx(i)
        | Setting::SurfaceAdjustFx(i, _) => Some(i),
        _ => None,
    }
}

/// The fixture a setting belongs to, if any.
#[must_use]
pub const fn fixture_of(setting: Setting) -> Option<usize> {
    match setting {
        Setting::FixtureIntensity(i) | Setting::FixtureColor(i) | Setting::FixturePixelMap(i) | Setting::Attr(i, _) | Setting::AttrFx(i, _) => Some(i),
        _ => None,
    }
}

/// Where an attribute's value is stored (the dimmer is the intensity).
#[must_use]
pub const fn attr_setting(fixture: usize, attribute: crate::fixtures::Attribute) -> Setting {
    match attribute {
        crate::fixtures::Attribute::Dimmer => Setting::FixtureIntensity(fixture),
        other => Setting::Attr(fixture, other),
    }
}

/// The effect setting that can modulate a setting, if any.
#[must_use]
pub const fn effect_setting(setting: Setting) -> Option<Setting> {
    match setting {
        Setting::FixtureIntensity(i) => Some(Setting::AttrFx(i, crate::fixtures::Attribute::Dimmer)),
        Setting::Attr(i, a) => Some(Setting::AttrFx(i, a)),
        Setting::SurfaceParam(i, key) => Some(Setting::SurfaceParamFx(i, key)),
        Setting::SurfaceOpacity(i) => Some(Setting::SurfaceOpacityFx(i)),
        Setting::SurfaceAdjust(i, a) => Some(Setting::SurfaceAdjustFx(i, a)),
        Setting::MediaParam(m, key) => Some(Setting::MediaParamFx(m, key)),
        _ => None,
    }
}

const fn rebind_surface(setting: Setting, to: usize) -> Setting {
    match setting {
        Setting::SurfaceMedia(_) => Setting::SurfaceMedia(to),
        Setting::SurfaceEffects(_) => Setting::SurfaceEffects(to),
        Setting::SurfaceOpacity(_) => Setting::SurfaceOpacity(to),
        Setting::SurfaceVisible(_) => Setting::SurfaceVisible(to),
        Setting::SurfaceParam(_, k) => Setting::SurfaceParam(to, k),
        Setting::SurfaceParamFx(_, k) => Setting::SurfaceParamFx(to, k),
        Setting::SurfaceSpan(_) => Setting::SurfaceSpan(to),
        Setting::SurfaceAdjust(_, a) => Setting::SurfaceAdjust(to, a),
        Setting::SurfaceBlend(_) => Setting::SurfaceBlend(to),
        Setting::SurfaceOpacityFx(_) => Setting::SurfaceOpacityFx(to),
        Setting::SurfaceAdjustFx(_, a) => Setting::SurfaceAdjustFx(to, a),
        other => other,
    }
}

fn swap_surface_settings(state: &mut State, a: usize, b: usize) {
    let moved: Vec<(Setting, Value)> = state
        .iter()
        .filter(|(s, _)| matches!(surface_of(**s), Some(i) if i == a || i == b))
        .map(|(s, v)| (*s, v.clone()))
        .collect();
    let mut next = state.subset(|s| !matches!(surface_of(s), Some(i) if i == a || i == b));
    for (setting, value) in moved {
        let target = if surface_of(setting) == Some(a) { b } else { a };
        next.set(rebind_surface(setting, target), value);
    }
    *state = next;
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
            Element {
                name: format!("{prefix} {}", i + 1),
                kind,
                profile: match kind {
                    Kind::Spot => crate::fixtures::SPOT,
                    Kind::Wash => crate::fixtures::WASH,
                    Kind::LedBar => crate::fixtures::BAR,
                },
                group,
                pos: Pos2::new(px, y),
                address: format!("U{universe}.{:03}", 1 + i * 16),
                locked: false,
                fixture: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Show {
        Show::demo(Path::new("does-not-exist"), Path::new("does-not-exist"))
    }

    #[test]
    fn launching_a_scene_fades_to_its_settings() {
        let mut show = demo();
        show.update(0.0);
        show.launch_scene(1);
        show.update(10.0);
        let target = show.scenes[1]
            .state
            .number(Setting::FixtureIntensity(0), -1.0);
        assert!((show.output.number(Setting::FixtureIntensity(0), -2.0) - target).abs() < 1e-6);
    }

    #[test]
    fn editing_marks_the_scene_as_modified_until_updated() {
        let mut show = demo();
        show.launch_scene(0);
        assert!(!show.scene_modified());
        show.live
            .set(Setting::FixtureIntensity(0), Value::Number(0.123));
        assert!(show.scene_modified());
        assert_eq!(show.origin(Setting::FixtureIntensity(0)), Origin::Modified);
        show.update_scene();
        assert!(!show.scene_modified());
    }

    #[test]
    fn a_running_cue_wins_over_the_scene() {
        let mut show = demo();
        show.launch_scene(0);
        show.update(10.0);
        show.selection = std::iter::once(0).collect();
        show.live
            .set(Setting::FixtureColor(0), Value::Color(Color32::RED));
        show.new_cue_from_selection();
        let cue = show.cues.len() - 1;
        show.launch_scene(0);
        show.toggle_cue(cue);
        show.update(20.0);
        assert_eq!(show.fixture_color(0), Color32::RED);
        assert_eq!(
            show.origin(Setting::FixtureColor(0)),
            Origin::Cue(show.cues[cue].name.clone())
        );
        show.toggle_cue(cue);
        show.update(21.0);
        assert_ne!(show.fixture_color(0), Color32::RED);
    }

    #[test]
    fn blackout_wins_over_everything() {
        let mut show = demo();
        show.launch_scene(0);
        show.update(10.0);
        assert!(show.fixture_level(0) > 0.0);
        show.blackout = true;
        assert!(show.fixture_level(0).abs() < f32::EPSILON);
    }

    #[test]
    fn swapping_layers_keeps_each_surface_with_its_media() {
        let mut show = demo();
        let before = show.live.media(Setting::SurfaceMedia(0));
        show.swap_surfaces(0, 1);
        assert_eq!(show.live.media(Setting::SurfaceMedia(1)), before);
        assert_eq!(show.surfaces[1].name, "Écran central");
    }

    #[test]
    fn groups_follow_surfaces_when_layers_move_or_go() {
        let mut show = demo();
        show.groups = vec![Group { name: "G".to_owned(), kind: None, members: vec![Member::Surface(0), Member::Surface(2)], locked: false }];
        show.swap_surfaces(0, 1);
        assert_eq!(show.groups[0].members, vec![Member::Surface(1), Member::Surface(2)]);
        show.delete_surface(1);
        assert_eq!(show.groups[0].members, vec![Member::Surface(1)]);
        assert_eq!(show.surfaces[1].name, "Pyramide");
    }

    #[test]
    fn timelines_follow_surfaces_when_layers_move() {
        let mut show = demo();
        let animated = |show: &Show, s: usize| show.scenes.iter().any(|sc| sc.timeline.lanes.iter().any(|l| surface_of(l.setting) == Some(s)));
        let wall = show.surfaces.iter().position(|s| s.name == "Mur gauche").unwrap_or(0);
        assert!(animated(&show, wall));
        let other = if wall == 0 { 1 } else { 0 };
        let other_was_animated = animated(&show, other);
        show.swap_surfaces(wall, other);
        assert!(animated(&show, other));
        assert_eq!(animated(&show, wall), other_was_animated);
    }

    #[test]
    fn a_selection_in_several_groups_is_listed_once() {
        let mut show = demo();
        show.selection = (0..show.elements.len()).collect();
        assert_eq!(show.selection_in_order().len(), show.elements.len());
    }

    #[test]
    fn deleting_a_cue_keeps_the_other_running_cues_right() {
        let mut show = demo();
        let count = show.cues.len();
        assert!(count >= 3);
        show.toggle_cue(2);
        show.delete_cue(0);
        assert_eq!(show.active_cues.iter().map(|(i, _)| *i).collect::<Vec<_>>(), vec![1]);
        assert_eq!(show.cues.len(), count - 1);
    }

    #[test]
    fn deleting_another_scene_keeps_the_running_one() {
        let mut show = demo();
        show.launch_scene(2);
        show.delete_scene(0);
        assert_eq!(show.current_scene, Some(1));
        show.delete_scene(1);
        assert_eq!(show.current_scene, None);
    }

    #[test]
    fn an_intensity_missing_from_the_next_scene_fades_out() {
        let mut show = demo();
        show.now = 10.0;
        show.live = State::default();
        show.live.set(Setting::FixtureIntensity(0), Value::Number(1.0));
        show.update(10.0);
        show.scenes[0].state = State::default();
        show.scenes[0].fade = 2.0;
        show.launch_scene(0);
        show.update(11.0);
        let level = show.output.number(Setting::FixtureIntensity(0), 0.0);
        assert!((level - 0.5).abs() < 0.05, "half-way through the fade, got {level}");
    }

    #[test]
    fn a_duplicated_surface_plays_in_every_scene() {
        let mut show = demo();
        let wall = 1;
        let in_scene = show.scenes.iter().position(|s| s.state.contains(Setting::SurfaceMedia(wall)));
        show.duplicate_surface(wall);
        let copy = show.surfaces.len() - 1;
        if let Some(scene) = in_scene {
            assert_eq!(show.scenes[scene].state.get(Setting::SurfaceMedia(copy)), show.scenes[scene].state.get(Setting::SurfaceMedia(wall)));
        }
        assert!(!show.live.contains(Setting::SurfaceSpan(copy)));
    }

    #[test]
    fn a_surface_cue_ignores_fixtures_selected_earlier() {
        let mut show = demo();
        show.selection = (0..4).collect();
        show.focus = Focus::Surface(0);
        show.new_cue_from_selection();
        let cue = show.cues.last().map(|c| c.state.clone()).unwrap_or_default();
        assert!(cue.iter().all(|(s, _)| fixture_of(*s).is_none()));
    }
}