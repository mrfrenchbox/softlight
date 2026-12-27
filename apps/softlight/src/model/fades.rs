//! The fade from what was out to the scene just launched, and the value a
//! setting has when nothing sets it. Called by `Show::update`
//! (`playback.rs`) at every tick while a fade runs.
//!
//! What a surface does depends on its media on both sides:
//! - the same: its settings fade, and what cannot fade switches half-way;
//! - another: the picture switches half-way, and the settings of the
//!   material go with it (the third setting of one is not that of another);
//! - none before: the picture is there at once, as the scene sets it, and
//!   its opacity comes up from 0;
//! - none after: it stays as it was while its opacity goes down to 0.

use std::collections::BTreeMap;

use super::*;

/// How the media of a surface changes during a fade (not listed: it stays).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Arrives,
    Leaves,
    Replaced,
}

impl Show {
    /// `target` mixed with the output the fade started from, as far as the
    /// fade has gone; the fade ends once its time is over.
    pub(super) fn apply_fade(&mut self, target: State) -> State {
        let Some((from, started, duration)) = &self.fade else {
            return target;
        };
        #[allow(clippy::cast_possible_truncation)] // a fade fraction
        let t = ((self.now - started) as f32 / duration.max(0.01)).clamp(0.0, 1.0);
        if t >= 1.0 {
            self.fade = None;
            return target;
        }
        let changes = changes(from, &target);
        let (from, target) = self.both_sides(from.clone(), target, &changes);
        let mut out = from.blend(&target, t);
        super::video::settings_of_videos_that_stay(&mut out, &from, &target);
        take_whole(&mut out, (&from, &target), &changes, t);
        out
    }

    /// The two ends of a fade with a value for every setting that either
    /// sets: one set on one side only fades from or to its resting value
    /// (an intensity missing from the new scene fades to 0, not at once),
    /// or switches half-way like the others of its kind. A tempo effect has
    /// no resting value: it grows from, or shrinks to, the same effect with
    /// no swing, instead of starting or stopping at once.
    fn both_sides(&self, mut from: State, mut target: State, changes: &BTreeMap<usize, Change>) -> (State, State) {
        // What goes with a picture is taken whole (`take_whole`): no mixing.
        let mixed = |setting: Setting| goes_with(setting, changes).is_none();
        let missing_in_target: Vec<Setting> = from.iter().map(|(s, _)| *s).filter(|s| !target.contains(*s) && mixed(*s)).collect();
        let missing_in_from: Vec<Setting> = target.iter().map(|(s, _)| *s).filter(|s| !from.contains(*s) && mixed(*s)).collect();
        let rest = |setting: Setting, other: Option<&Value>| self.resting_value(setting).or_else(|| silent(other)).or_else(|| unset(setting));
        for setting in missing_in_target {
            let from_there = setting.place().map(|place| Value::Number(place.rest_near(from.number(setting, 0.0))));
            if let Some(value) = from_there.or_else(|| rest(setting, from.get(setting))) {
                target.set(setting, value);
            }
        }
        for setting in missing_in_from {
            if let Some(value) = rest(setting, target.get(setting)) {
                from.set(setting, value);
            }
        }
        for (surface, change) in changes {
            let opacity = Setting::SurfaceOpacity(*surface);
            let (empty, playing) = match change {
                Change::Arrives => (&mut from, &mut target),
                Change::Leaves => (&mut target, &mut from),
                Change::Replaced => continue,
            };
            playing.set(opacity, Value::Number(playing.number(opacity, 1.0)));
            empty.set(opacity, Value::Number(0.0));
        }
        (from, target)
    }

    /// The value a setting has when nothing sets it, for settings that can
    /// fade; `None` for the others (media, lists), which switch. A fixture
    /// attribute rests where its real channel does (`Show::attr_default`),
    /// so a fade to nothing ends where the DMX then stays.
    pub(super) fn resting_value(&self, setting: Setting) -> Option<Value> {
        let number = |v: f32| Some(Value::Number(v));
        match setting {
            Setting::FixtureIntensity(_) => number(0.0),
            Setting::FixtureColor(_) => Some(Value::Color(Color32::WHITE)),
            Setting::SurfaceOpacity(_) => number(1.0),
            Setting::SurfaceAdjust(_, a) => number(a.neutral()),
            Setting::Attr(i, a) => number(self.attr_default(i, a)),
            Setting::SurfacePlace(_, place) | Setting::FixturePlace(_, place) => number(place.rest()),
            Setting::MediaParam(m, key) => self.library.get(m).map(|media| input_value(media, &media.defaults, key)),
            Setting::MediaVideo(_, key) => number(key.default_unit()),
            Setting::SurfaceVideo(s, key) => number(self.base_output.media(Setting::SurfaceMedia(s)).map_or_else(|| key.default_unit(), |m| self.media_video(m, key))),
            Setting::SurfaceParam(s, key) => {
                let media = self.base_output.media(Setting::SurfaceMedia(s))?;
                Some(input_value(self.library.get(media)?, &self.media_params(media), key))
            }
            _ => None,
        }
    }
}

/// The surfaces whose media is not the same at both ends of a fade.
fn changes(from: &State, target: &State) -> BTreeMap<usize, Change> {
    let surfaces = from.iter().chain(target.iter()).filter_map(|(setting, _)| match setting {
        Setting::SurfaceMedia(surface) => Some(*surface),
        _ => None,
    });
    surfaces
        .filter_map(|surface| {
            let media = Setting::SurfaceMedia(surface);
            let change = match (from.media(media), target.media(media)) {
                (None, Some(_)) => Change::Arrives,
                (Some(_), None) => Change::Leaves,
                (Some(before), Some(after)) if before != after => Change::Replaced,
                _ => return None,
            };
            Some((surface, change))
        })
        .collect()
}

/// Puts in `out` the settings that go with a surface's picture and must not
/// be mixed: taken whole from the side whose picture shows.
fn take_whole(out: &mut State, (from, target): (&State, &State), changes: &BTreeMap<usize, Change>, t: f32) {
    let whole = |side: &State| -> Vec<(Setting, Change)> { side.iter().filter_map(|(s, _)| Some((*s, goes_with(*s, changes)?))).collect() };
    for (setting, change) in whole(from).into_iter().chain(whole(target)) {
        let side = match change {
            Change::Arrives => target,
            Change::Leaves => from,
            Change::Replaced if t < 0.5 => from,
            Change::Replaced => target,
        };
        match side.get(setting) {
            Some(value) => out.set(setting, value.clone()),
            None => out.remove(setting),
        }
    }
}

/// How the picture changes on the surface of `setting`, for the settings
/// that belong to that picture and are never mixed: all but the opacity and
/// the tempo effects when it arrives or leaves, the material's own when
/// another replaces it (the others then fade or switch as usual).
fn goes_with(setting: Setting, changes: &BTreeMap<usize, Change>) -> Option<Change> {
    let material = setting.surface_of_param();
    let surface = match setting {
        Setting::SurfaceMedia(i)
        | Setting::SurfaceEffects(i)
        | Setting::SurfaceVisible(i)
        | Setting::SurfaceSpan(i)
        | Setting::SurfaceBlend(i)
        | Setting::SurfaceAdjust(i, _)
        | Setting::SurfaceVideo(i, _) => i,
        _ => material?,
    };
    changes.get(&surface).copied().filter(|change| *change != Change::Replaced || material.is_some())
}

/// The value of input `key` of `media` in `params`, as a scene holds it.
fn input_value(media: &Media, params: &crate::media::Params, key: ParamKey) -> Value {
    match media.inputs().get(key.index()).map(|input| &input.kind) {
        Some(crate::isf::InputKind::Color { .. }) => {
            let [r, g, b, a] = params.values[key.index()].map(crate::render::byte);
            Value::Color(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => Value::Number(params.number(key.index())),
    }
}

/// What a setting that switches is when nothing sets it, so that it
/// switches half-way through a fade and not at its start.
fn unset(setting: Setting) -> Option<Value> {
    match setting {
        Setting::SurfaceMedia(_) => Some(Value::Media(None)),
        Setting::SurfaceEffects(_) => Some(Value::Effects(Vec::new())),
        Setting::SurfaceVisible(_) => Some(Value::Flag(true)),
        Setting::FixturePixelMap(_) => Some(Value::Flag(false)),
        Setting::SurfaceSpan(_) | Setting::SurfaceBlend(_) => Some(Value::Index(None)),
        _ => None,
    }
}

/// The same tempo effect with no swing: what an effect fades from when it
/// appears in a scene, and to when it leaves one. `None` for anything else.
fn silent(value: Option<&Value>) -> Option<Value> {
    match value {
        Some(Value::Effect(fx)) => Some(Value::Effect(crate::fixtures::AttributeEffect { size: 0.0, ..*fx })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: usize = 0;
    const KEY: ParamKey = ParamKey(0);

    /// A show of one surface, and the library's index of a name.
    fn show() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Mur", crate::surfaces::Shape::Ellipse { center: egui::Pos2::ZERO, radius: egui::Vec2::splat(1.0), turn: 0.0 }));
        show
    }

    fn media(show: &Show, name: &str) -> usize {
        show.library.iter().position(|m| m.name == name).unwrap()
    }

    /// Plays `before`, then half a second of a two second fade to `after`
    /// at each of `at` seconds; what is out then.
    fn fade(show: &mut Show, before: &[(Setting, Value)], after: &[(Setting, Value)], at: &[f64]) -> Vec<State> {
        let state = |list: &[(Setting, Value)]| State::from(list.to_vec());
        for (values, fade) in [(before, 0.0), (after, 2.0)] {
            show.scenes.push(Scene { name: "Scène".to_owned(), state: state(values), timeline: Timeline::default(), fade, skip_auto: false, cell: None });
        }
        let first = show.scenes.len() - 2;
        show.launch_scene(first);
        show.update(1.0);
        show.launch_scene(first + 1);
        at.iter()
            .map(|seconds| {
                show.update(1.0 + seconds);
                show.output.clone()
            })
            .collect()
    }

    fn close(value: f32, wanted: f32) {
        assert!((value - wanted).abs() < 1e-3, "{value} instead of {wanted}");
    }

    #[test]
    fn a_picture_on_an_empty_surface_comes_up_instead_of_popping() {
        let mut show = show();
        let waves = media(&show, "Vagues");
        let after = [(Setting::SurfaceMedia(S), Value::Media(Some(waves))), (Setting::SurfaceOpacity(S), Value::Number(0.8)), (Setting::SurfaceBlend(S), Value::Index(Some(1)))];
        let out = fade(&mut show, &[], &after, &[0.1, 1.0, 2.1]);
        for (state, opacity) in out.iter().zip([0.04, 0.4, 0.8]) {
            assert_eq!(state.media(Setting::SurfaceMedia(S)), Some(waves));
            assert_eq!(state.index(Setting::SurfaceBlend(S)), Some(1), "as the scene sets it, from the start");
            close(state.number(Setting::SurfaceOpacity(S), 1.0), opacity);
        }
    }

    #[test]
    fn a_picture_the_next_scene_does_not_have_goes_down_to_nothing() {
        let mut show = show();
        let waves = media(&show, "Vagues");
        let out = fade(&mut show, &[(Setting::SurfaceMedia(S), Value::Media(Some(waves)))], &[], &[0.5, 1.5, 2.1]);
        for (state, opacity) in out.iter().zip([0.75, 0.25]) {
            assert_eq!(state.media(Setting::SurfaceMedia(S)), Some(waves));
            close(state.number(Setting::SurfaceOpacity(S), 1.0), opacity);
        }
        assert_eq!(out[2], State::default(), "nothing is left of the fade");
    }

    #[test]
    fn what_cannot_fade_waits_for_half_of_the_fade_when_only_the_new_scene_sets_it() {
        let mut show = show();
        let playing = (Setting::SurfaceMedia(S), Value::Media(Some(media(&show, "Vagues"))));
        let slot = EffectSlot { media: media(&show, "Miroir"), amount: 1.0 };
        let after = [playing.clone(), (Setting::SurfaceEffects(S), Value::Effects(vec![slot])), (Setting::SurfaceVisible(S), Value::Flag(false)), (Setting::FixturePixelMap(0), Value::Flag(true))];
        let out = fade(&mut show, &[playing], &after, &[0.9, 1.1]);
        let seen = |state: &State| (state.effects(Setting::SurfaceEffects(S)).len(), state.get(Setting::SurfaceVisible(S)).cloned(), state.flag(Setting::FixturePixelMap(0)));
        assert_eq!(seen(&out[0]), (0, Some(Value::Flag(true)), false));
        assert_eq!(seen(&out[1]), (1, Some(Value::Flag(false)), true));
    }

    #[test]
    fn a_colour_set_by_the_new_scene_only_fades_from_the_material_s_own() {
        let mut show = show();
        let plain = media(&show, "Couleur unie");
        let colour = show.library[plain].inputs().iter().position(|i| matches!(i.kind, crate::isf::InputKind::Color { .. })).map(ParamKey::of).unwrap();
        show.library[plain].defaults.values[colour.index()] = [0.0, 0.0, 0.0, 1.0];
        let playing = (Setting::SurfaceMedia(S), Value::Media(Some(plain)));
        let after = [playing.clone(), (Setting::SurfaceParam(S, colour), Value::Color(Color32::WHITE))];
        let out = fade(&mut show, &[playing], &after, &[0.5]);
        assert_eq!(out[0].color(Setting::SurfaceParam(S, colour), Color32::RED), Color32::from_rgb(64, 64, 64));
    }

    #[test]
    fn the_settings_of_a_material_switch_with_it() {
        let mut show = show();
        let (waves, checks) = (media(&show, "Vagues"), media(&show, "Damier"));
        let side = |m: usize, v: f32| vec![(Setting::SurfaceMedia(S), Value::Media(Some(m))), (Setting::SurfaceParam(S, KEY), Value::Number(v))];
        let only_waves = (Setting::SurfaceParam(S, ParamKey(1)), Value::Number(0.3));
        let mut before = side(waves, 0.2);
        before.push(only_waves.clone());
        let out = fade(&mut show, &before, &side(checks, 0.9), &[0.9, 1.1]);
        close(out[0].number(Setting::SurfaceParam(S, KEY), -1.0), 0.2);
        assert_eq!(out[0].get(only_waves.0), Some(&only_waves.1));
        close(out[1].number(Setting::SurfaceParam(S, KEY), -1.0), 0.9);
        let shown = show.surface_params(S, checks);
        close(shown.number(1), show.library[checks].defaults.number(1));
    }
}
