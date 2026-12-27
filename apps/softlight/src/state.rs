//! The state of every show setting, as one map from setting to value.
//! A scene stores a whole state; a cue stores a few entries; a timeline
//! animates some entries; the output is the live state with cues and
//! timelines applied on top. Geometry (shapes, positions, output regions)
//! is not part of it, so corrections apply to every scene; a big timeline
//! only says how far something is from its place (`moved.rs`).
//!
//! `model::Show` holds several states (`live`, `output`, each scene's and
//! cue's) and rebuilds its output from them every frame (`Show::update`),
//! on the window's thread, copying a few states each time. A show file
//! keeps them as lists of pairs (`document.rs`).

use std::collections::BTreeMap;

use egui::Color32;

use crate::fixtures::{Attribute, AttributeEffect};
pub use crate::moved::Place;
pub use crate::video_settings::VideoKey;

/// One effect applied to a surface's media: which library effect, how strong.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EffectSlot {
    /// The effect, by index into `Show::library`.
    pub media: usize,
    /// How strongly it mixes over the picture below, 0..1.
    pub amount: f32,
}

/// A setting that scenes, cues and timelines can change. The first number
/// names what it belongs to: a surface (index into `Show::surfaces`), a
/// canvas fixture (`Show::elements`) or a media (`Show::library`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Setting {
    /// What a surface plays (`Value::Media`).
    SurfaceMedia(usize),
    /// Effects stacked on a surface's media, in order (`Value::Effects`).
    SurfaceEffects(usize),
    /// 0..1; fully opaque when unset.
    SurfaceOpacity(usize),
    /// Shown unless set to `Flag(false)`.
    SurfaceVisible(usize),
    /// A media setting for one surface only (same media, other speed elsewhere).
    SurfaceParam(usize, ParamKey),
    /// A tempo-synced oscillation on one of a surface's media settings.
    SurfaceParamFx(usize, ParamKey),
    /// Group whose whole area one picture is spread over, if any.
    SurfaceSpan(usize),
    /// One colour correction of a surface, 0..1 (`Adjust::neutral` when
    /// unset).
    SurfaceAdjust(usize, Adjust),
    /// Blend mode with the layers below (index in `BLEND_MODES`).
    SurfaceBlend(usize),
    /// Tempo-synced oscillations on a surface's opacity or colour correction.
    SurfaceOpacityFx(usize),
    /// A tempo-synced oscillation on one colour correction of a surface.
    SurfaceAdjustFx(usize, Adjust),
    /// 0..1; dark when unset. It is also the `Attribute::Dimmer` value.
    FixtureIntensity(usize),
    /// White when unset.
    FixtureColor(usize),
    /// Whether the fixture takes its colour from the picture under it.
    FixturePixelMap(usize),
    /// Any other attribute of a fixture (pan, zoom, gobo…).
    Attr(usize, Attribute),
    /// An effect running on one attribute of a fixture.
    AttrFx(usize, Attribute),
    /// A media's own setting, for every surface that plays it (a surface
    /// may still override it: `SurfaceParam`).
    MediaParam(usize, ParamKey),
    /// A tempo-synced oscillation on a media's default setting.
    MediaParamFx(usize, ParamKey),
    /// How a video plays (speed, mode, in and out points…), for every
    /// surface that plays it (a surface may still override it:
    /// `SurfaceVideo`).
    MediaVideo(usize, VideoKey),
    /// A tempo-synced oscillation on one of those.
    MediaVideoFx(usize, VideoKey),
    /// How the video of one surface plays.
    SurfaceVideo(usize, VideoKey),
    /// A tempo-synced oscillation on one of those.
    SurfaceVideoFx(usize, VideoKey),
    /// How far a surface is from its place on the plan, in metres, times
    /// or degrees. Only the curves of the big timelines hold one: the place
    /// itself is the whole show's (`moved.rs`).
    SurfacePlace(usize, Place),
    /// The same for a fixed fixture. These two stay the last ones
    /// (`State::moves_places`).
    FixturePlace(usize, Place),
}

impl Setting {
    /// The playback setting of a video this is, if it is one.
    #[must_use]
    pub const fn video_key(self) -> Option<VideoKey> {
        match self {
            Self::MediaVideo(_, key) | Self::SurfaceVideo(_, key) => Some(key),
            _ => None,
        }
    }

    /// The surface whose media this sets one input of, if it does.
    #[must_use]
    pub const fn surface_of_param(self) -> Option<usize> {
        match self {
            Self::SurfaceParam(surface, _) | Self::SurfaceParamFx(surface, _) => Some(surface),
            _ => None,
        }
    }

    /// What of a place this moves, if it does.
    #[must_use]
    pub const fn place(self) -> Option<Place> {
        match self {
            Self::SurfacePlace(_, place) | Self::FixturePlace(_, place) => Some(place),
            _ => None,
        }
    }
}

/// Blend modes offered for surfaces.
pub const BLEND_MODES: [&str; 4] = ["Normal", "Addition", "Produit", "Écran"];

/// Colour correction of a surface's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Adjust {
    /// 0 is black.
    Brightness,
    /// 0 is flat grey.
    Contrast,
    /// 0 is grey.
    Saturation,
    /// A turn of the colour wheel, 0..1.
    Hue,
}

impl Adjust {
    /// Every correction, in the inspector's order (also the order of the
    /// correction shader's inputs, `layers.rs`).
    pub const ALL: [Self; 4] = [Self::Brightness, Self::Contrast, Self::Saturation, Self::Hue];

    /// The name the inspector shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Brightness => "Luminosité",
            Self::Contrast => "Contraste",
            Self::Saturation => "Saturation",
            Self::Hue => "Teinte",
        }
    }

    /// Neutral value (no change).
    #[must_use]
    pub const fn neutral(self) -> f32 {
        match self {
            Self::Hue => 0.0,
            _ => 0.5,
        }
    }
}

/// One setting of a media: the position of the input in its shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub struct ParamKey(pub u8);

impl ParamKey {
    /// The key of input number `index`.
    #[must_use]
    pub fn of(index: usize) -> Self {
        Self(u8::try_from(index).unwrap_or(u8::MAX))
    }

    /// The input's position in its shader.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// The value of one setting.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Value {
    /// Most settings: 0..1 (a place: see `Place`).
    Number(f32),
    /// A fixture's colour, or a media's colour input.
    Color(Color32),
    /// On or off (visibility, pixel mapping).
    Flag(bool),
    /// What a surface plays, by index into `Show::library`; `None`: nothing.
    Media(Option<usize>),
    /// A surface's effects, applied in order.
    Effects(Vec<EffectSlot>),
    /// A tempo effect, held by the `…Fx` settings.
    Effect(AttributeEffect),
    /// A choice among a list (blend mode, span group…).
    Index(Option<usize>),
}

impl Value {
    /// Value between `self` (t = 0) and `to` (t = 1). Numbers and colours
    /// blend, and so does a tempo effect's swing (its wave, speed and phase
    /// switch half-way); other values switch half-way.
    #[must_use]
    pub fn blend(&self, to: &Self, t: f32) -> Self {
        match (self, to) {
            (Self::Number(a), Self::Number(b)) => Self::Number(a + (b - a) * t),
            (Self::Color(a), Self::Color(b)) => Self::Color(lerp_color(*a, *b, t)),
            (Self::Effect(a), Self::Effect(b)) => {
                let shape = if t < 0.5 { *a } else { *b };
                Self::Effect(AttributeEffect { size: a.size + (b.size - a.size) * t, ..shape })
            }
            _ if t < 0.5 => self.clone(),
            _ => to.clone(),
        }
    }
}

/// Values of settings; missing settings use their element's default.
/// Saved as a list of (setting, value) pairs: a show file's text format
/// only takes text as table keys.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "Vec<(Setting, Value)>", into = "Vec<(Setting, Value)>")]
pub struct State {
    values: BTreeMap<Setting, Value>,
}

impl From<Vec<(Setting, Value)>> for State {
    fn from(pairs: Vec<(Setting, Value)>) -> Self {
        Self { values: pairs.into_iter().collect() }
    }
}

impl From<State> for Vec<(Setting, Value)> {
    fn from(state: State) -> Self {
        state.values.into_iter().collect()
    }
}

impl State {
    /// The value set for `setting`, if any.
    #[must_use]
    pub fn get(&self, setting: Setting) -> Option<&Value> {
        self.values.get(&setting)
    }

    /// Sets `setting`, replacing its value.
    pub fn set(&mut self, setting: Setting, value: Value) {
        self.values.insert(setting, value);
    }

    /// The number set for `setting`; `default` when unset or not a number.
    #[must_use]
    pub fn number(&self, setting: Setting, default: f32) -> f32 {
        match self.values.get(&setting) {
            Some(Value::Number(v)) => *v,
            _ => default,
        }
    }

    /// The colour set for `setting`; `default` when unset or not a colour.
    #[must_use]
    pub fn color(&self, setting: Setting, default: Color32) -> Color32 {
        match self.values.get(&setting) {
            Some(Value::Color(c)) => *c,
            _ => default,
        }
    }

    /// Whether `setting` is set to `Flag(true)` (unset: false).
    #[must_use]
    pub fn flag(&self, setting: Setting) -> bool {
        matches!(self.values.get(&setting), Some(Value::Flag(true)))
    }

    /// The library entry set for `setting`, if any.
    #[must_use]
    pub fn media(&self, setting: Setting) -> Option<usize> {
        match self.values.get(&setting) {
            Some(Value::Media(m)) => *m,
            _ => None,
        }
    }

    /// The choice set for `setting` (`Value::Index`), if any.
    #[must_use]
    pub fn index(&self, setting: Setting) -> Option<usize> {
        match self.values.get(&setting) {
            Some(Value::Index(i)) => *i,
            _ => None,
        }
    }

    /// The tempo effect set for `setting`, if any.
    #[must_use]
    pub fn effect(&self, setting: Setting) -> Option<AttributeEffect> {
        match self.values.get(&setting) {
            Some(Value::Effect(e)) => Some(*e),
            _ => None,
        }
    }

    /// Removes a setting, so its default applies again.
    pub fn remove(&mut self, setting: Setting) {
        self.values.remove(&setting);
    }

    /// The effect list set for `setting` (empty when unset).
    #[must_use]
    pub fn effects(&self, setting: Setting) -> &[EffectSlot] {
        match self.values.get(&setting) {
            Some(Value::Effects(e)) => e,
            _ => &[],
        }
    }

    /// Replaces an effect list with an edited copy of it.
    pub fn edit_effects(&mut self, setting: Setting, edit: impl FnOnce(&mut Vec<EffectSlot>)) {
        let mut list = self.effects(setting).to_vec();
        edit(&mut list);
        self.set(setting, Value::Effects(list));
    }

    /// Puts `media` on `surface`. Another media than the one there comes
    /// without the settings made for that one on this surface: they are kept
    /// by position, so they would fall on settings of the new one that have
    /// nothing to do with them.
    pub fn play(&mut self, surface: usize, media: Option<usize>) {
        let setting = Setting::SurfaceMedia(surface);
        if self.media(setting) != media {
            self.values.retain(|s, _| s.surface_of_param() != Some(surface));
        }
        self.set(setting, Value::Media(media));
    }

    /// Writes every entry of `other` over this state. A surface it gives
    /// another media loses the settings of the one before (`play`).
    pub fn apply(&mut self, other: &Self) {
        for (setting, value) in &other.values {
            if let (Setting::SurfaceMedia(surface), Value::Media(media)) = (setting, value) {
                self.play(*surface, *media);
            }
        }
        for (setting, value) in &other.values {
            self.values.insert(*setting, value.clone());
        }
    }

    /// Only the entries whose setting matches `keep`.
    #[must_use]
    pub fn subset(&self, keep: impl Fn(Setting) -> bool) -> Self {
        Self {
            values: self
                .values
                .iter()
                .filter(|(s, _)| keep(**s))
                .map(|(s, v)| (*s, v.clone()))
                .collect(),
        }
    }

    /// The same values under other settings: `place` gives each setting's
    /// new one, `None` drops it (a layer moved, or went).
    #[must_use]
    pub fn rebound(&self, place: impl Fn(Setting) -> Option<Setting>) -> Self {
        Self { values: self.values.iter().filter_map(|(s, v)| place(*s).map(|to| (to, v.clone()))).collect() }
    }

    /// State between `self` and `to`, for fades.
    #[must_use]
    pub fn blend(&self, to: &Self, t: f32) -> Self {
        let mut out = to.clone();
        for (setting, from) in &self.values {
            if let Some(target) = to.values.get(setting) {
                // Most of a video's playback settings switch, like a media.
                let switches = setting.video_key().is_some_and(|key| !key.glides());
                let t = if switches { t.round() } else { t };
                out.values.insert(*setting, from.blend(target, t));
            }
        }
        out
    }

    /// Every setting set, with its value, in a fixed order.
    pub fn iter(&self) -> impl Iterator<Item = (&Setting, &Value)> {
        self.values.iter()
    }

    /// Whether anything is moved from its place: these settings are the
    /// last in order, so this is known at once.
    #[must_use]
    pub fn moves_places(&self) -> bool {
        self.values.last_key_value().is_some_and(|(setting, _)| setting.place().is_some())
    }

    /// How many settings are set.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether `setting` is set.
    #[must_use]
    pub fn contains(&self, setting: Setting) -> bool {
        self.values.contains_key(&setting)
    }
}

/// Interpolates two colours channel by channel.
#[must_use]
pub fn lerp_color(from: Color32, to: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| {
        // Interpolation between two bytes stays within 0..=255.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0)).round() as u8;
        v
    };
    Color32::from_rgb(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_colours_fade_others_switch_half_way() {
        assert_eq!(
            Value::Number(0.0).blend(&Value::Number(1.0), 0.25),
            Value::Number(0.25)
        );
        assert_eq!(
            Value::Flag(false).blend(&Value::Flag(true), 0.4),
            Value::Flag(false)
        );
        assert_eq!(
            Value::Flag(false).blend(&Value::Flag(true), 0.6),
            Value::Flag(true)
        );
        let mid = Value::Color(Color32::BLACK).blend(&Value::Color(Color32::WHITE), 0.5);
        assert_eq!(mid, Value::Color(Color32::from_rgb(128, 128, 128)));
    }

    #[test]
    fn applying_a_cue_only_changes_its_settings() {
        let mut scene = State::default();
        scene.set(Setting::FixtureIntensity(1), Value::Number(1.0));
        scene.set(Setting::FixtureColor(1), Value::Color(Color32::RED));
        let mut cue = State::default();
        cue.set(Setting::FixtureColor(1), Value::Color(Color32::BLUE));
        scene.apply(&cue);
        assert_eq!(
            scene.color(Setting::FixtureColor(1), Color32::WHITE),
            Color32::BLUE
        );
        assert!((scene.number(Setting::FixtureIntensity(1), 0.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_cue_with_another_media_drops_the_settings_of_the_one_before() {
        let param = |surface, key| Setting::SurfaceParam(surface, ParamKey(key));
        let mut scene = State::default();
        scene.play(0, Some(1));
        for setting in [param(0, 0), param(0, 1), param(1, 0)] {
            scene.set(setting, Value::Number(0.2));
        }
        let mut cue = State::default();
        cue.play(0, Some(1));
        let mut same = scene.clone();
        same.apply(&cue);
        assert_eq!(same, scene, "the same media keeps its settings");
        cue.play(0, Some(2));
        cue.set(param(0, 1), Value::Number(0.7));
        scene.apply(&cue);
        assert_eq!(scene.get(param(0, 0)), None);
        assert_eq!(scene.get(param(0, 1)), Some(&Value::Number(0.7)), "the cue's own");
        assert_eq!(scene.get(param(1, 0)), Some(&Value::Number(0.2)), "another surface");
    }

    #[test]
    fn subset_keeps_only_matching_settings() {
        let mut state = State::default();
        state.set(Setting::FixtureIntensity(1), Value::Number(1.0));
        state.set(Setting::SurfaceOpacity(0), Value::Number(0.5));
        let only_fixtures = state.subset(|s| matches!(s, Setting::FixtureIntensity(_)));
        assert_eq!(only_fixtures.len(), 1);
    }

    #[test]
    fn effects_list_is_created_on_demand() {
        let mut state = State::default();
        state.edit_effects(Setting::SurfaceEffects(0), |list| {
            list.push(EffectSlot {
                media: 3,
                amount: 0.5,
            })
        });
        assert_eq!(state.effects(Setting::SurfaceEffects(0)).len(), 1);
    }
}
