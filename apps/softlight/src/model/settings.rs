//! What the panels show of the canvas show's settings: where a value comes
//! from (`origin`, for the inspector chips), a fixture's output level and
//! colour, a media's and a surface's parameters as they are out now,
//! labels for timeline lanes and chips, the settings a timeline can
//! animate, a setting's current value, and MIDI assignments.
//!
//! Read by the panels and the drawing code on the window's thread, and
//! by the MIDI feedback in the tick; nothing here changes the show.

use super::*;
use crate::state::VideoKey;

/// How many selected fixtures « Animer un réglage » offers (the first ones,
/// by number): the menu says so when more are selected.
pub const ANIMATABLE_FIXTURES: usize = 8;

impl Show {
    /// Where the value of a setting comes from, for the inspector chips.
    #[must_use]
    pub fn origin(&self, setting: Setting) -> Origin {
        if self.held_by_hand(setting) {
            return Origin::ByHand;
        }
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
        if self.given_by_timeline(setting) {
            return Origin::BigTimeline;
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
            Setting::SurfaceVideo(i, key) => format!("{} · {}", surface(i), key.label().to_lowercase()),
            Setting::SurfaceVideoFx(i, key) => format!("{} · tempo sur {}", surface(i), key.label().to_lowercase()),
            Setting::SurfacePlace(i, place) => format!("{} · {}", surface(i), place.label().to_lowercase()),
            Setting::FixturePlace(i, place) => format!("{} · {}", fixture(i), place.label().to_lowercase()),
            Setting::MediaVideo(m, key) => format!("{} · {}", media_name(m), key.label().to_lowercase()),
            Setting::MediaVideoFx(m, key) => format!("{} · tempo sur {}", media_name(m), key.label().to_lowercase()),
        }
    }

    /// Settings of what is in focus that a timeline can animate. For
    /// fixtures: the first `ANIMATABLE_FIXTURES` selected, each with its
    /// intensity (when it has one), its colour and the attributes it has
    /// (its real type's, or its profile's « hors patch »).
    #[must_use]
    pub fn animatable_settings(&self) -> Vec<Setting> {
        match self.focus {
            Focus::Surface(i) => {
                let mut list = vec![Setting::SurfaceOpacity(i)];
                if let Some(m) = self.live.media(Setting::SurfaceMedia(i)) {
                    list.extend(self.number_inputs(m).map(|key| Setting::SurfaceParam(i, key)));
                    if self.video_file(m).is_some() {
                        list.extend(VideoKey::ALL.map(|key| Setting::SurfaceVideo(i, key)));
                    }
                }
                list.extend(crate::state::Adjust::ALL.map(|a| Setting::SurfaceAdjust(i, a)));
                list
            }
            Focus::Media(m) if self.video_file(m).is_some() => VideoKey::ALL.map(|key| Setting::MediaVideo(m, key)).to_vec(),
            Focus::Media(m) => self.media_param_settings(m),
            Focus::Fixtures => self
                .selection
                .iter()
                .take(ANIMATABLE_FIXTURES)
                .flat_map(|i| {
                    let attributes = self.fixture_attributes(*i);
                    let intensity = attributes.has(crate::fixtures::Attribute::Dimmer).then_some(Setting::FixtureIntensity(*i));
                    let rest = attributes.iter().filter(|a| *a != crate::fixtures::Attribute::Dimmer).map(|a| Setting::Attr(*i, a));
                    intensity.into_iter().chain(std::iter::once(Setting::FixtureColor(*i))).chain(rest).collect::<Vec<_>>()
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

    /// The settings of a media's number inputs (sliders, lists, switches),
    /// which a timeline can animate.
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
            Setting::MediaVideo(m, key) => Value::Number(self.media_video(m, key)),
            Setting::SurfaceVideo(s, key) => {
                let media = self.output.media(Setting::SurfaceMedia(s)).unwrap_or(0);
                Value::Number(self.surface_video(s, media, key))
            }
            Setting::Attr(i, a) => Value::Number(self.attr(i, a)),
            Setting::FixtureIntensity(_) => Value::Number(self.output.number(setting, 0.0)),
            Setting::SurfaceAdjust(_, a) => Value::Number(self.output.number(setting, a.neutral())),
            Setting::SurfacePlace(_, place) | Setting::FixturePlace(_, place) => Value::Number(self.output.number(setting, place.rest())),
            other => Value::Number(self.output.number(other, 1.0)),
        }
    }

    /// The MIDI control assigned to a target (by its key), if any, and
    /// what it does: « X-Touch · CC 7 · canal 1 · prise au passage ».
    #[must_use]
    pub fn midi_for(&self, key: &str) -> Option<String> {
        let assignment = self.midi_map.for_target(key)?;
        Some(format!("{} · {}", assignment.control.label(), assignment.behaviour.label().to_lowercase()))
    }

    /// Whether `key` is waiting for a control to be moved.
    #[must_use]
    pub fn midi_learning(&self, key: &str) -> bool {
        self.midi_learn.as_ref().is_some_and(|t| t.key == key)
    }

    /// Name of what a MIDI assignment drives, as it is called now.
    #[must_use]
    pub fn midi_label(&self, target: &MidiTarget) -> String {
        use crate::midi::Drives;
        let scene = |index: usize| self.scenes.get(index).map_or_else(|| "?".to_owned(), |s| s.name.clone());
        match &target.drives {
            Drives::Setting(setting) => self.setting_label(*setting),
            Drives::Scene(index) => format!("Scène « {} »", scene(*index)),
            Drives::SceneFade(index) => format!("Fondu de « {} »", scene(*index)),
            Drives::Cue(index) => self.cues.get(*index).map_or_else(|| "Cue ?".to_owned(), |c| format!("Cue « {} »", c.name)),
            _ => target.label.clone(),
        }
    }
}
