//! What must hold at any moment of a show, whatever plays: each check
//! gives the list of what is wrong, in French words for the report, empty
//! when all is well.

use std::collections::BTreeSet;

use sl_engine::{Frames, UniverseFrame};
use sl_show::fixture_type::Channel;
use sl_show::{Attribute, Fixture, Mode};

use crate::model::{Show, fixture_of, surface_of};
use crate::outputs::OutputKind;
use crate::state::{Setting, Value};

/// Rounding allowed around 0 and 1.
const ROUNDING: f32 = 1e-4;
/// An intensity under this may round to nothing.
const FAINT: f32 = 0.02;

/// Every value going out is a number within its bounds, and points at
/// something that exists. (The DMX clamps what it is given: a value that
/// overflowed would only show here.)
pub fn values(show: &Show) -> Vec<String> {
    show.output.iter().filter_map(|(setting, value)| fault(show, *setting, value).map(|why| format!("{setting:?} : {why} ({value:?})"))).collect()
}

/// What is wrong with one value, if anything.
fn fault(show: &Show, setting: Setting, value: &Value) -> Option<&'static str> {
    let within = |v: f32| (-ROUNDING..=1.0 + ROUNDING).contains(&v);
    let in_library = |media: usize| media < show.library.len();
    if surface_of(setting).is_some_and(|i| i >= show.surfaces.len()) {
        return Some("surface inconnue");
    }
    if fixture_of(setting).is_some_and(|i| i >= show.elements.len()) {
        return Some("projecteur inconnu");
    }
    match value {
        Value::Number(v) if !v.is_finite() => Some("pas un nombre"),
        // A place is in metres, times or degrees.
        Value::Number(v) if setting.place().is_none() && !within(*v) => Some("hors de 0 à 1"),
        Value::Media(Some(media)) if !in_library(*media) => Some("média inconnu"),
        Value::Effects(slots) if slots.iter().any(|s| !in_library(s.media)) => Some("effet inconnu"),
        Value::Effects(slots) if slots.iter().any(|s| !within(s.amount)) => Some("dose hors de 0 à 1"),
        Value::Effect(fx) if ![fx.bars, fx.size, fx.phase].iter().all(|v| v.is_finite()) => Some("effet qui n'est pas un nombre"),
        _ => None,
    }
}

/// The channels of `fixture` with their level in `levels`, two bytes
/// counting as lit when either is.
fn channels<'a>(fixture: &Fixture, mode: &'a Mode, level: impl Fn(u16) -> u8 + 'a) -> impl Iterator<Item = (&'a Channel, u16, u8)> + 'a {
    let start = fixture.address.map_or(0, |a| a.channel);
    mode.channels.iter().map(move |channel| {
        let first = start + channel.offset;
        let highest = (first..first + channel.resolution.width()).map(&level).max().unwrap_or(0);
        (channel, first, highest)
    })
}

/// Every patched fixture with its mode and its universe.
fn patched<'a>(patch: &'a sl_show::Show, frames: &'a Frames) -> impl Iterator<Item = (&'a Fixture, &'a Mode, &'a UniverseFrame)> {
    let data = patch.patch();
    data.fixtures.iter().filter_map(move |f| Some((f, data.mode_of(f).ok()?, frames.universe(f.address?.universe)?)))
}

/// Every patched universe is there, and nothing is sent on a channel that
/// belongs to no fixture.
pub fn dmx(patch: &sl_show::Show, frames: &Frames) -> Vec<String> {
    let data = patch.patch();
    let mut wrong = Vec::new();
    let mut owned: BTreeSet<(u16, u16)> = BTreeSet::new();
    for fixture in &data.fixtures {
        let (Some(address), Ok(mode)) = (fixture.address, data.mode_of(fixture)) else { continue };
        if frames.universe(address.universe).is_none() {
            wrong.push(format!("« {} » : univers {} absent", fixture.name, address.universe));
        }
        for channel in &mode.channels {
            let first = address.channel + channel.offset;
            owned.extend((first..first + channel.resolution.width()).map(|c| (address.universe, c)));
        }
    }
    for universe in &frames.universes {
        let stray = (1..=sl_dmx::DMX_SLOT_COUNT).filter(|c| universe.levels.get(*c).unwrap_or(0) > 0 && !owned.contains(&(universe.universe, *c)));
        wrong.extend(stray.map(|c| format!("univers {}, canal {c} : une valeur sans projecteur", universe.universe)));
    }
    wrong
}

/// What `frames` still lights once the blackout is applied, as the output
/// threads apply it. Read from each fixture's own channels, not from the
/// mask the blackout uses, so a channel the mask forgot is seen.
/// softlight has no way to cut a fixture without any light channel, unless
/// it is a laser: nothing is told about those (the patch view warns).
pub fn still_lit(show: &Show, patch: &sl_show::Show, frames: &Frames) -> Vec<String> {
    let mut wrong = Vec::new();
    for (fixture, mode, universe) in patched(patch, frames) {
        let mut cut = sl_dmx::DmxFrame::default();
        universe.blacked_out_into(&mut cut);
        let level = |c: u16| cut.get(c).unwrap_or(0);
        if show.real_types.drives_laser(fixture.id.0) {
            let masked = channels(fixture, mode, level).any(|(_, first, _)| universe.intensities.contains(first));
            if !masked {
                wrong.push(format!("« {} » : laser que le noir ne coupe pas", fixture.name));
            }
            continue;
        }
        wrong.extend(channels(fixture, mode, level).filter(|(c, _, v)| c.attribute.is_intensity() && *v > 0).map(|(c, first, v)| format!("« {} », canal {first} ({:?}) : {v} pendant le noir", fixture.name, c.attribute)));
    }
    wrong
}

/// How many fixtures the show asks light of (their intensity up, a colour
/// that is not black, not taken from a picture), and those of them that
/// are sent none. Lasers are left out: their switch decides.
pub fn unlit(show: &Show, patch: &sl_show::Show, frames: &Frames) -> (usize, Vec<String>) {
    let mut asked = 0;
    let mut wrong = Vec::new();
    if show.blackout || show.master < 1.0 {
        return (asked, wrong);
    }
    for (fixture, mode, universe) in patched(patch, frames) {
        let Some(index) = show.elements.iter().position(|e| e.fixture == Some(fixture.id.0)) else { continue };
        let plain = !show.is_laser(index) && !show.output.flag(Setting::FixturePixelMap(index));
        let bright = show.output.number(Setting::FixtureIntensity(index), 0.0) > FAINT && show.fixture_color(index).to_array()[..3].iter().any(|c| *c > 64);
        if !plain || !bright || !crate::patch_bridge::light_controllable(mode) {
            continue;
        }
        asked += 1;
        let lit = channels(fixture, mode, |c| universe.levels.get(c).unwrap_or(0)).any(|(c, _, v)| c.attribute.is_intensity() && v > 0);
        if !lit {
            wrong.push(format!("« {} » devrait être allumé", fixture.name));
        }
    }
    (asked, wrong)
}

/// What the « Laser » outputs would send against their own rules: a lit
/// point out of the field or in a forbidden zone, or in a blackout.
pub fn lasers(show: &Show) -> Vec<String> {
    let mut wrong = Vec::new();
    for output in show.outputs.iter().filter(|o| o.kind == OutputKind::Laser) {
        let zones: Vec<_> = output.laser_box().zones.iter().map(|z| z.in_field()).collect();
        let sent = crate::laser_draw::sent(show, output);
        let lit = || sent.points.iter().filter(|p| p.is_lit());
        if lit().any(|p| !sl_laser::guard::allowed(p.at, &zones)) {
            wrong.push(format!("« {} » : le laser éclaire une zone interdite", output.name));
        }
        if show.blackout && lit().next().is_some() {
            wrong.push(format!("« {} » : le laser trace pendant le noir", output.name));
        }
    }
    wrong
}

/// The heads that a blackout would move: pan or tilt not the same with it.
pub fn moved_by_blackout(patch: &sl_show::Show, frames: &Frames) -> Vec<String> {
    let mut wrong = Vec::new();
    for (fixture, mode, universe) in patched(patch, frames) {
        let mut cut = sl_dmx::DmxFrame::default();
        universe.blacked_out_into(&mut cut);
        let turns = channels(fixture, mode, |_| 0).filter(|(c, _, _)| matches!(c.attribute, Attribute::Pan | Attribute::Tilt));
        wrong.extend(turns.filter(|(_, first, _)| cut.get(*first) != universe.levels.get(*first)).map(|(c, _, _)| format!("« {} » : le noir bouge {:?}", fixture.name, c.attribute)));
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Attribute as Canvas;
    use crate::model::{Kind, attr_setting};
    use crate::patch_bridge::{GroupChoice, add};
    use crate::pixel_map::Sampled;
    use crate::show_trial::Bench;
    use sl_show::fixture_type::{FixtureType, Home, Resolution};
    use sl_show::{Address, Command, FixtureId, Position, builtin};

    /// One fixture of `fixture_type` at channel 11, fully lit.
    fn lit(fixture_type: usize, patch: sl_show::Show) -> Bench {
        let mut bench = Bench::new(Show::empty(std::path::Path::new("pas-de-materiaux")), patch);
        let fixture = Fixture { id: FixtureId(1), name: "Essai".to_owned(), fixture_type, mode: 0, address: Some(Address { universe: 1, channel: 11 }), position: Position::default() };
        add(&mut bench.show, &mut bench.patch, vec![fixture], Kind::LedBar, &GroupChoice::Without).unwrap();
        bench.show.live.set(attr_setting(0, Canvas::Dimmer), Value::Number(1.0));
        bench.tick(&Sampled::default());
        bench
    }

    #[test]
    fn values_out_of_bounds_or_pointing_at_nothing_are_told() {
        let mut show = lit(builtin::RGB, sl_show::Show::new()).show;
        assert_eq!(values(&show), Vec::<String>::new());
        for (setting, value) in [
            (Setting::FixtureIntensity(0), Value::Number(1.2)),
            (Setting::FixtureIntensity(0), Value::Number(f32::NAN)),
            (Setting::FixtureIntensity(7), Value::Number(0.5)),
            (Setting::SurfaceOpacity(9), Value::Number(0.5)),
        ] {
            let before = show.output.clone();
            show.output.set(setting, value);
            assert_eq!(values(&show).len(), 1, "{setting:?}");
            show.output = before;
        }
    }

    #[test]
    fn a_value_on_a_channel_of_no_fixture_is_told() {
        let mut bench = lit(builtin::RGB, sl_show::Show::new());
        assert_eq!(dmx(&bench.patch, &bench.frames), Vec::<String>::new());
        bench.frames.universes[0].levels.set(40, 9).unwrap();
        assert_eq!(dmx(&bench.patch, &bench.frames), ["univers 1, canal 40 : une valeur sans projecteur"]);
        assert_eq!(dmx(&bench.patch, &Frames::default()), ["« Essai » : univers 1 absent"]);
    }

    #[test]
    fn a_channel_the_blackout_forgets_is_told() {
        let mut bench = lit(builtin::RGB, sl_show::Show::new());
        assert_eq!(bench.frames.universe(1).unwrap().levels.get(11), Ok(255), "lit before the blackout");
        assert_eq!(still_lit(&bench.show, &bench.patch, &bench.frames), Vec::<String>::new());
        bench.frames.universes[0].intensities = sl_engine::ChannelMask::default();
        assert_eq!(still_lit(&bench.show, &bench.patch, &bench.frames).len(), 3, "red, green, blue");
    }

    #[test]
    fn a_fixture_asked_light_of_and_sent_none_is_told() {
        let mut bench = lit(builtin::RGB, sl_show::Show::new());
        assert_eq!(unlit(&bench.show, &bench.patch, &bench.frames), (1, Vec::new()));
        bench.frames.universes[0].levels = sl_dmx::DmxFrame::default();
        assert_eq!(unlit(&bench.show, &bench.patch, &bench.frames), (1, vec!["« Essai » devrait être allumé".to_owned()]));
        bench.show.output.set(Setting::FixtureIntensity(0), Value::Number(0.0));
        assert_eq!(unlit(&bench.show, &bench.patch, &bench.frames), (0, Vec::new()), "nothing asked");
    }

    #[test]
    fn a_head_the_blackout_would_move_is_told() {
        let mut bench = lit(builtin::MOVING_HEAD, sl_show::Show::new());
        assert_eq!(moved_by_blackout(&bench.patch, &bench.frames), Vec::<String>::new());
        bench.frames.universes[0].intensities.insert(11);
        assert_eq!(moved_by_blackout(&bench.patch, &bench.frames).len(), 1, "pan is its first channel");
    }

    #[test]
    fn an_uv_source_without_a_dimmer_is_cut_by_the_blackout() {
        let channel = |attribute, offset, home| Channel::plain(attribute, offset, Resolution::Coarse, home, 0);
        let uv = Attribute::Other("ColorAdd_UV".to_owned());
        let mode = Mode { name: "4 canaux".to_owned(), channels: vec![channel(Attribute::Red, 0, Home::ZERO), channel(Attribute::Green, 1, Home::ZERO), channel(Attribute::Blue, 2, Home::ZERO), channel(uv, 3, Home::FULL)] };
        let mut patch = sl_show::Show::new();
        let index = patch.patch().types.len();
        patch.apply(Command::AddType(FixtureType { manufacturer: "Essai".to_owned(), name: "PAR UV".to_owned(), modes: vec![mode], wheels: Vec::new() })).unwrap();
        let bench = lit(index, patch);
        assert_eq!(bench.frames.universe(1).unwrap().levels.get(14), Ok(255), "lit before the blackout");
        assert_eq!(still_lit(&bench.show, &bench.patch, &bench.frames), Vec::<String>::new());
    }
}
