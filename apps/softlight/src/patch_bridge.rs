//! Between the canvas and the real patch: each fixture of the canvas can
//! drive a fixture of the patch (its type from a GDTF file or built in, its
//! mode, its DMX address). What the canvas gives it every frame (intensity,
//! colour, pan/tilt, beam…) becomes DMX values; master and blackout apply
//! on the way out.
//!
//! Not sent yet, on purpose: strobe (the meaning of a shutter channel's
//! values depends on the fixture; sending the canvas' 0 would close it),
//! and the pixels of LED bars (one colour for the whole bar for now).

use egui::Pos2;
use sl_engine::Frames;
use sl_show::{Address, Attribute as Real, Command, Fixture, FixtureId, Values};

use crate::fixtures::{self, Attribute as Canvas};
use crate::model::{Element, Group, Kind, Member, Show};
use crate::state::Setting;

/// Canvas attributes and the patch attributes they drive (strobe aside).
const ATTRIBUTES: [(Canvas, Real); 14] = [
    (Canvas::Pan, Real::Pan),
    (Canvas::Tilt, Real::Tilt),
    (Canvas::PanTiltSpeed, Real::PanTiltSpeed),
    (Canvas::ColorWheel, Real::ColorWheel),
    (Canvas::Cto, Real::Cto),
    (Canvas::Gobo1, Real::Gobo1),
    (Canvas::Gobo1Rotation, Real::Gobo1Rotation),
    (Canvas::Gobo2, Real::Gobo2),
    (Canvas::Prism, Real::Prism),
    (Canvas::PrismRotation, Real::PrismRotation),
    (Canvas::Iris, Real::Iris),
    (Canvas::Frost, Real::Frost),
    (Canvas::Zoom, Real::Zoom),
    (Canvas::Focus, Real::Focus),
];

/// Where new fixtures of each kind go on the canvas (stage metres).
const ROW_Y: [(Kind, f32); 3] = [(Kind::Spot, 9.5), (Kind::Wash, 5.0), (Kind::LedBar, 7.2)];
const ROW_X: (f32, f32) = (2.0, 18.0);

/// The values every patched fixture is given right now.
#[must_use]
pub fn live_values(show: &Show, patch: &sl_show::Show) -> Values {
    let mut values = Values::default();
    for (index, element) in show.elements.iter().enumerate() {
        let Some(id) = element.fixture.map(FixtureId) else { continue };
        let Some(mode) = patch.patch().fixture(id).and_then(|f| patch.patch().mode_of(f).ok()) else { continue };
        let has = |a: &Real| mode.channel(a).is_some();
        let mut set = |a: Real, v: f32| values.set(id, a, Some(v));
        let level = show.output.number(Setting::FixtureIntensity(index), 0.0);
        if has(&Real::Dimmer) {
            set(Real::Dimmer, level);
        }
        // Without a dimmer channel, the colour carries the intensity.
        let scale = if has(&Real::Dimmer) { 1.0 } else { level };
        let color = show.fixture_color(index);
        let [mut r, mut g, mut b] = [color.r(), color.g(), color.b()].map(|c| f32::from(c) / 255.0 * scale);
        let rgb = has(&Real::Red) && has(&Real::Green) && has(&Real::Blue);
        if has(&Real::White) {
            // The white the three colours share goes to the white LED (all
            // of it on a fixture that only has white).
            let white = r.min(g).min(b);
            if rgb {
                [r, g, b] = [r - white, g - white, b - white];
            }
            set(Real::White, white);
        }
        if rgb {
            set(Real::Red, r);
            set(Real::Green, g);
            set(Real::Blue, b);
        }
        for (canvas, real) in ATTRIBUTES {
            // Only what the canvas actually sets: the rest stays at the
            // fixture's own resting value (from its GDTF file), so patching
            // a moving head never makes it move or close its iris.
            if has(&real) && show.output.contains(crate::model::attr_setting(index, canvas)) {
                set(real, show.attr(index, canvas));
            }
        }
    }
    values
}

/// The DMX frames of the canvas as it is now, master included (the
/// blackout is applied by the output itself, so it acts at once).
#[must_use]
pub fn frames(show: &Show, patch: &sl_show::Show) -> Frames {
    sl_show::render::render(patch.patch(), &live_values(show, patch), show.master)
}

/// Whether softlight can set how much light a mode gives: through a
/// dimmer, colour or white channel. A fixture with only a shutter (or
/// amber) stays as its resting values say, whatever the intensity, the
/// master or the blackout: the patch view warns about it.
#[must_use]
pub fn light_controllable(mode: &sl_show::Mode) -> bool {
    [Real::Dimmer, Real::White].iter().any(|a| mode.channel(a).is_some()) || [Real::Red, Real::Green, Real::Blue].iter().all(|a| mode.channel(a).is_some())
}

/// "U1.001", or a dash for a fixture not patched.
#[must_use]
pub fn address_text(address: Option<Address>) -> String {
    address.map_or_else(|| "—".to_owned(), |a| format!("U{}.{:03}", a.universe, a.channel))
}

/// Keeps each element's address label in line with the patch.
pub fn sync_addresses(show: &mut Show, patch: &sl_show::Show) {
    for element in &mut show.elements {
        let Some(id) = element.fixture else { continue };
        let text = patch.patch().fixture(FixtureId(id)).map_or_else(|| "hors patch".to_owned(), |f| address_text(f.address));
        if element.address != text {
            element.address = text;
        }
    }
}

/// Two canvas fixtures driving the same patch fixture (a file edited by
/// hand) would fight over it: the second one lets go, with a warning.
pub fn repair_links(show: &mut Show) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut warnings = Vec::new();
    for element in &mut show.elements {
        if let Some(number) = element.fixture
            && !seen.insert(number)
        {
            warnings.push(format!("« {} » pilotait aussi le projecteur {number} : lien retiré", element.name));
            element.fixture = None;
        }
    }
    warnings
}

/// The canvas tab a kind of fixture lives in, as named to the user.
#[must_use]
pub const fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Spot => "Lyres",
        Kind::Wash => "Wash",
        Kind::LedBar => "Barres LED",
    }
}

/// Puts `fixtures` (already checked by the caller's dialog) in the patch,
/// in one undo step, and on the canvas in the group of their kind, in a
/// row. Returns their elements' indices.
pub fn add(show: &mut Show, patch: &mut sl_show::Show, fixtures: Vec<Fixture>, kind: Kind) -> Result<Vec<usize>, String> {
    let commands = fixtures.iter().cloned().map(Command::AddFixture).collect();
    patch.apply(Command::Batch(commands)).map_err(|e| e.to_string())?;
    // A number freed earlier (fixture removed) may still be on an old
    // canvas element: the new fixture belongs to its new element only.
    for element in &mut show.elements {
        if element.fixture.is_some_and(|n| fixtures.iter().any(|f| f.id.0 == n)) {
            element.fixture = None;
            element.address = "—".to_owned();
        }
    }
    let group = group_of(show, kind);
    let already = show.elements.iter().filter(|e| e.kind == kind && e.fixture.is_some()).count();
    let mut added = Vec::with_capacity(fixtures.len());
    for (i, fixture) in fixtures.into_iter().enumerate() {
        let Pos2 { x, y } = slot(kind, already + i);
        added.push(show.elements.len());
        if let Some(g) = show.groups.get_mut(group) {
            g.members.push(Member::Fixture(show.elements.len()));
        }
        show.elements.push(Element {
            name: fixture.name.clone(),
            kind,
            profile: profile(kind),
            group,
            pos: Pos2::new(x, y),
            address: address_text(fixture.address),
            locked: false,
            fixture: Some(fixture.id.0),
        });
    }
    Ok(added)
}

/// The canvas profile shown for a kind (the inspector's attribute list).
#[must_use]
pub const fn profile(kind: Kind) -> fixtures::Profile {
    match kind {
        Kind::Spot => fixtures::SPOT,
        Kind::Wash => fixtures::WASH,
        Kind::LedBar => fixtures::BAR,
    }
}

/// The group holding fixtures of `kind`, made if there is none yet.
fn group_of(show: &mut Show, kind: Kind) -> usize {
    if let Some(index) = show.groups.iter().position(|g| g.kind == Some(kind)) {
        return index;
    }
    show.groups.push(Group { name: kind_label(kind).to_owned(), kind: Some(kind), members: Vec::new(), locked: false });
    show.groups.len() - 1
}

/// The place of the `n`-th patched fixture of `kind` on the canvas: rows
/// of one per metre across the stage, the next row a little further.
fn slot(kind: Kind, n: usize) -> Pos2 {
    let base = ROW_Y.iter().find(|(k, _)| *k == kind).map_or(6.0, |(_, y)| *y);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a stage is a few tens of metres
    let per_row = (ROW_X.1 - ROW_X.0) as usize + 1;
    #[allow(clippy::cast_precision_loss)] // small counts
    let (column, row) = ((n % per_row) as f32, (n / per_row) as f32);
    Pos2::new(ROW_X.0 + column, base + row * 0.8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_show::{Position, builtin};
    use std::path::Path;

    fn rig() -> (Show, sl_show::Show) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let fixture = |id: u32, ty: usize, mode: usize, channel: u16| Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode, address: Some(Address { universe: 1, channel }), position: Position::default() };
        add(&mut show, &mut patch, vec![fixture(1, builtin::RGBW, 0, 1)], Kind::LedBar).unwrap();
        add(&mut show, &mut patch, vec![fixture(2, builtin::MOVING_HEAD, 0, 10)], Kind::Spot).unwrap();
        (show, patch)
    }

    #[test]
    fn adding_puts_fixtures_in_the_patch_and_on_the_canvas() {
        let (show, patch) = rig();
        assert_eq!(patch.patch().fixtures.len(), 2);
        assert_eq!(show.elements.len(), 2);
        assert_eq!(show.groups.len(), 2, "one group per kind");
        assert_eq!(show.elements[1].address, "U1.010");
        assert!(show.groups.iter().any(|g| g.kind == Some(Kind::Spot) && g.members == vec![Member::Fixture(1)]));
    }

    #[test]
    fn what_the_canvas_gives_reaches_dmx() {
        let (mut show, patch) = rig();
        show.output.set(Setting::FixtureIntensity(0), crate::state::Value::Number(1.0));
        show.output.set(Setting::FixtureColor(0), crate::state::Value::Color(egui::Color32::from_rgb(255, 255, 0)));
        show.output.set(Setting::FixtureIntensity(1), crate::state::Value::Number(0.5));
        let frames = frames(&show, &patch);
        let u = frames.universe(1).unwrap();
        // RGBW bar without dimmer: yellow = red + green, no shared white.
        assert_eq!((u.levels.get(1), u.levels.get(2), u.levels.get(3), u.levels.get(4)), (Ok(255), Ok(255), Ok(0), Ok(0)));
        // Moving head: dimmer at half; pan at the canvas' resting middle.
        assert_eq!(u.levels.get(10 + 5), Ok(128), "dimmer");
        assert_eq!(u.levels.get(10), Ok(128), "pan coarse");
    }

    #[test]
    fn what_the_canvas_does_not_set_stays_at_the_fixtures_rest() {
        let (show, patch) = rig();
        let u = frames(&show, &patch).universes.remove(0);
        // Built-in moving head: zoom rests at half (the canvas' own default
        // would be 40 %), the shutter rests open, dimmer at zero.
        assert_eq!(u.levels.get(10 + 9), Ok(128), "zoom at its rest, not the canvas default");
        assert_eq!(u.levels.get(10 + 6), Ok(255), "shutter open");
        assert_eq!(u.levels.get(10 + 5), Ok(0), "dark until the canvas lights it");
    }

    #[test]
    fn a_reused_number_belongs_to_the_new_fixture_only() {
        let (mut show, mut patch) = rig();
        patch.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
        let again = Fixture { id: FixtureId(1), name: "Nouvelle".to_owned(), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe: 2, channel: 1 }), position: Position::default() };
        add(&mut show, &mut patch, vec![again], Kind::LedBar).unwrap();
        assert_eq!(show.elements.iter().filter(|e| e.fixture == Some(1)).count(), 1);
        assert_eq!(show.elements[0].fixture, None, "the old element lets go");
    }

    #[test]
    fn a_fixture_with_only_a_shutter_is_flagged() {
        use sl_show::fixture_type::{Home, Resolution, mode};
        assert!(!light_controllable(&mode("M", &[(Real::Shutter, Resolution::Coarse, Home::FULL), (Real::Pan, Resolution::Coarse, Home::HALF)])));
        assert!(light_controllable(&mode("M", &[(Real::White, Resolution::Coarse, Home::ZERO)])));
    }

    #[test]
    fn white_shared_by_the_three_colours_goes_to_the_white_led() {
        let (mut show, patch) = rig();
        show.output.set(Setting::FixtureIntensity(0), crate::state::Value::Number(1.0));
        show.output.set(Setting::FixtureColor(0), crate::state::Value::Color(egui::Color32::WHITE));
        let u = frames(&show, &patch).universes.remove(0);
        assert_eq!((u.levels.get(1), u.levels.get(4)), (Ok(0), Ok(255)));
    }
}
