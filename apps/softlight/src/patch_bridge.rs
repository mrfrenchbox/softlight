//! Between the canvas and the real patch: each fixture of the canvas can
//! drive a fixture of the patch (its type from a GDTF file or built in, its
//! mode, its DMX address). What the canvas gives it every frame (intensity,
//! colour or the picture under it, pan/tilt, beam…) becomes DMX values;
//! master and blackout apply on the way out.
//!
//! The canvas' Strobe drives the shutter channel, as its raw value (the
//! inspector shows it through the shutter's functions: closed, open,
//! strobe in flashes per second). Left alone, a shutter whose GDTF file
//! says where it is open is held open, whatever the file's resting value.
//! A laser's shutter follows its intensity instead (`laser::shutter`), and
//! the lasers are cut last while they may not light up (`laser::gather`).
//! Control commands (reset…) are held a few seconds, never stored
//! (`control_hold.rs`).
//!
//! What a mode can be given is decided once, by `ATTRIBUTES` and
//! `offered` (and where its light goes, cell by cell, by `light::Layout`),
//! and kept per type in the mirror of the patch (`real_types`):
//! `live_values` sends exactly that, and the inspector, the plan and the
//! timeline show exactly that.
//!
//! The link is the patch fixture's number, kept in `Element::fixture`.
//! Everything here runs under the application's lock. At every tick
//! (`tick.rs`: each frame of the window, and the playback thread when the
//! window is slow or hidden) `real_types::sync`, `sync_addresses` (which
//! works only when the patch or the element count changed) and `frames`
//! are called; `frames` builds
//! every patched universe anew each time. `add` runs when the add dialog confirms
//! (`add_fixtures.rs`): each new element keeps the typical profile its real
//! mode suggests (`real_types::fallback_profile`), whatever its tab, and
//! lands in rows across the stage (`patch_bridge/rows.rs`).
//! `repair_links` runs when a show file opens (`files.rs`), and the group
//! helpers serve the add dialog and the side bar.

use std::collections::HashMap;

use sl_engine::Frames;
use sl_show::{Address, Attribute as Real, CellLights, Command, Fixture, FixtureId, Lasers, Values};

use crate::fixtures::{self, Attribute as Canvas};
use crate::model::{Element, Group, Kind, Member, Show};
use crate::pixel_map::{PixelMap, Placements, Sampled};

/// Canvas attributes and the patch attributes they drive (the intensity
/// aside):
/// the one table both the DMX (`live_values`) and the inspector (through
/// `offered` and `real_types`) read, so what the inspector offers is what
/// reaches the fixture.
pub const ATTRIBUTES: [(Canvas, Real); 15] = [
    (Canvas::Strobe, Real::Shutter),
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

/// Where a fixture's light goes, cell by cell.
pub mod light;

/// Where added fixtures land: rows across the stage (`rows::place`).
mod rows;

/// Control commands (reset…) held a few seconds, never stored.
pub mod control_hold;

/// A show made before pixel cells sends the same DMX as before.
#[cfg(test)]
mod old_shows;

/// The user's Varytec Hero Spot 90: named ranges, shutter, reset.
#[cfg(test)]
mod hero_spot;

/// A fixture whose light is its shutter, with several command channels.
#[cfg(test)]
mod shutter_and_commands;

/// The patch attribute a canvas attribute drives (`ATTRIBUTES`); `None`
/// for the dimmer (the intensity, handled with the colour).
#[must_use]
pub fn real_attribute(canvas: Canvas) -> Option<Real> {
    ATTRIBUTES.iter().find(|(c, _)| *c == canvas).map(|(_, real)| real.clone())
}

/// GDTF names of a mode's other channels that get a row of their own
/// (`Attribute::EXTRAS`): names softlight has no attribute for (kept as
/// `Other`), of the whole fixture, each once, in channel order, at most
/// eight; « NoFeature » aside, and never a command channel (reset, lamp…:
/// `courses::is_command`, the confirmed path only). The rest stay in
/// « Autres canaux ».
#[must_use]
pub fn extra_channels(mode: &sl_show::Mode) -> Vec<Real> {
    let mut found: Vec<Real> = Vec::new();
    for channel in mode.channels.iter().filter(|c| c.cell == 0) {
        if matches!(&channel.attribute, Real::Other(name) if name != "NoFeature") && !crate::real_types::courses::is_command(&channel.attribute) && !found.contains(&channel.attribute) && found.len() < Canvas::EXTRAS.len() {
            found.push(channel.attribute.clone());
        }
    }
    found
}

/// The patch attribute a canvas attribute drives on a type whose other
/// channels are `extras` (`extra_channels`).
#[must_use]
pub fn real_of(canvas: Canvas, extras: &[Real]) -> Option<Real> {
    real_attribute(canvas).or_else(|| canvas.extra_index().and_then(|k| extras.get(k).cloned()))
}

/// What softlight can set on a fixture of this mode: each canvas attribute
/// of `ATTRIBUTES` whose channel the mode has, plus the intensity (the
/// canvas `Dimmer`) when its light can be set (`light_controllable`).
/// The strobe when it has a shutter; its other channels (`extra_channels`).
/// `live_values` sends exactly these.
#[must_use]
pub fn offered(mode: &sl_show::Mode) -> fixtures::AttrSet {
    let base = if light_controllable(mode) { fixtures::AttrSet::EMPTY.with(Canvas::Dimmer) } else { fixtures::AttrSet::EMPTY };
    let set = ATTRIBUTES.iter().filter(|(_, real)| mode.channel(real).is_some()).fold(base, |set, (canvas, _)| set.with(*canvas));
    Canvas::EXTRAS.iter().zip(extra_channels(mode)).fold(set, |set, (canvas, _)| set.with(*canvas))
}

/// Which of a mode's channels (or of some of its cells') carry its light:
/// where `live_values` sends the intensity and the colour. Kept per type in
/// the mirror of the patch, split by cell (`light::Layout`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Emitters {
    /// A dimmer channel: the intensity goes there.
    pub dimmer: bool,
    /// A white emitter.
    pub white: bool,
    /// Red, green and blue emitters, all three (fewer send no colour).
    pub rgb: bool,
    /// An amber emitter: it takes the warm part of the colour, with red,
    /// green and blue only.
    pub amber: bool,
    /// Cyan, magenta and yellow flags, all three (`sl_show::CMY_FLAGS`):
    /// they take the colour's hue, the dimmer its brightness.
    pub cmy: bool,
}

impl Emitters {
    /// The emitters a mode's channels give, in any cell.
    #[must_use]
    pub fn of(mode: &sl_show::Mode) -> Self {
        Self::of_cells(mode, |_| true)
    }

    /// The emitters a mode's channels give, among those of the cells
    /// `keep` tells.
    #[must_use]
    pub fn of_cells(mode: &sl_show::Mode, keep: impl Fn(u16) -> bool) -> Self {
        let has = |a: Real| mode.channels.iter().any(|c| keep(c.cell) && c.attribute == a);
        let flag = |name: &str| mode.channels.iter().any(|c| keep(c.cell) && matches!(&c.attribute, Real::Other(n) if n == name));
        Self {
            dimmer: has(Real::Dimmer),
            white: has(Real::White),
            rgb: has(Real::Red) && has(Real::Green) && has(Real::Blue),
            amber: has(Real::Amber),
            cmy: sl_show::CMY_FLAGS.iter().all(|name| flag(name)),
        }
    }

    /// The emitters of each of a mode's cells, cell 1 first. One walk of
    /// the channels: the mirror of the patch asks it for every fixture.
    #[must_use]
    pub fn per_cell(mode: &sl_show::Mode) -> Vec<Self> {
        let mut found = vec![[false; 9]; usize::from(mode.cells())];
        for channel in mode.channels.iter().filter(|c| c.cell > 0) {
            let kind = match &channel.attribute {
                Real::Dimmer => 0,
                Real::White => 1,
                Real::Red => 2,
                Real::Green => 3,
                Real::Blue => 4,
                Real::Amber => 5,
                Real::Other(name) => match sl_show::CMY_FLAGS.iter().position(|flag| flag == name) {
                    Some(flag) => 6 + flag,
                    None => continue,
                },
                _ => continue,
            };
            if let Some(cell) = found.get_mut(usize::from(channel.cell) - 1) {
                cell[kind] = true;
            }
        }
        found
            .into_iter()
            .map(|[dimmer, white, red, green, blue, amber, cyan, magenta, yellow]| Self { dimmer, white, rgb: red && green && blue, amber, cmy: cyan && magenta && yellow })
            .collect()
    }

    /// Whether any light can be given there.
    #[must_use]
    pub const fn any(self) -> bool {
        self.dimmer || self.white || self.rgb
    }
}

/// What making the DMX works out at each tick, kept from one to the next so
/// its memory is reused.
#[derive(Debug, Default)]
pub struct Buffers {
    /// What pixel mapping needs of the surfaces.
    placed: Placements,
    /// The values given to the whole fixtures.
    values: Values,
    /// The light given to their cells.
    cells: CellLights,
    /// The lasers among them, and whether they may light up.
    lasers: Lasers,
}

/// Works out the values every patched fixture is given right now, into
/// `values` and `cells` (emptied first). Reads the mirror of the patch
/// (`Show::real_types`, brought up to date by `real_types::sync` first):
/// each fixture's type there says what it is offered (`offered`) and where
/// its light goes (`light::Layout`), worked out once per type, so nothing is
/// searched or rebuilt per fixture here. `map`: the canvas pictures, for
/// pixel-mapped fixtures.
fn live_values(map: &PixelMap<'_>, values: &mut Values, cells: &mut CellLights) {
    let show = map.show();
    values.reset();
    cells.reset();
    for (index, element) in show.elements.iter().enumerate() {
        let (Some(id), Some(real)) = (element.fixture.map(FixtureId), show.real_types.of(index)) else { continue };
        light::light_values(map, (index, element), (id, &real.light), (values, cells));
        for (canvas, attribute) in ATTRIBUTES {
            // Only what the canvas actually sets: the rest stays at the
            // fixture's own resting value (from its GDTF file), so patching
            // a moving head never makes it move or close its iris.
            if canvas == Canvas::Strobe {
                let shutter = if real.laser { crate::laser::shutter(show, index, real) } else { shutter_value(show, index, real) };
                if let Some(shutter) = shutter {
                    values.set(id, attribute, Some(shutter));
                }
            } else if real.attributes.has(canvas) && show.output.contains(crate::model::attr_setting(index, canvas)) {
                values.set(id, attribute, Some(show.attr(index, canvas)));
            }
        }
        for (canvas, attribute) in Canvas::EXTRAS.iter().zip(&real.extras) {
            if real.attributes.has(*canvas) && show.output.contains(crate::model::attr_setting(index, *canvas)) {
                values.set(id, attribute.clone(), Some(show.attr(index, *canvas)));
            }
        }
        for control in &real.courses.controls {
            if let Some(command) = show.aids.controls.value(id.0, &control.attribute, show.now) {
                values.set(id, control.attribute.clone(), Some(command));
            }
        }
    }
}

/// What a fixture's shutter channel is given, if anything: what the canvas
/// sets, else held open when its file says where (constat 2). A fixture
/// whose only light control is its shutter (no dimmer, no colour) is
/// closed by the blackout and by the master at 0 when its file says where;
/// without a known closed position it is never forced open, it stays at
/// what the canvas sets or its resting value.
fn shutter_value(show: &Show, index: usize, real: &crate::real_types::RealType) -> Option<f32> {
    use crate::real_types::courses::unit;
    if !real.attributes.has(Canvas::Strobe) {
        return None;
    }
    let shutter_only = !real.attributes.has(Canvas::Dimmer);
    if shutter_only && (show.blackout || show.master <= 0.0) && let Some(closed) = real.courses.shutter_closed {
        return Some(unit(closed));
    }
    if show.output.contains(crate::model::attr_setting(index, Canvas::Strobe)) {
        return Some(show.attr(index, Canvas::Strobe));
    }
    let can_close = real.courses.shutter_closed.is_some();
    real.courses.shutter_open.filter(|_| !shutter_only || can_close).map(unit)
}

/// The DMX frames of the canvas as it is now, master included (the
/// blackout is applied by the output itself, so it acts at once). The
/// mirror of the patch must be up to date (`real_types::sync`); pixel-mapped
/// fixtures take the canvas pictures of `sampled`.
pub fn frames(show: &Show, patch: &sl_show::Show, sampled: &Sampled, buffers: &mut Buffers) -> Frames {
    let Buffers { placed, values, cells, lasers } = buffers;
    live_values(&PixelMap::new(show, sampled, placed), values, cells);
    crate::laser::gather(show, lasers);
    sl_show::render::render_cells(patch.patch(), values, cells, lasers, show.master)
}

/// Whether softlight can set how much light a mode gives: through a
/// dimmer, colour or white channel. A fixture with only a shutter (or
/// amber) stays as its resting values say, whatever the intensity, the
/// master or the blackout: the patch view warns about it.
#[must_use]
pub fn light_controllable(mode: &sl_show::Mode) -> bool {
    let emitters = Emitters::of(mode);
    emitters.dimmer || emitters.white || emitters.rgb
}

/// "U1.001", or a dash for a fixture not patched.
#[must_use]
pub fn address_text(address: Option<Address>) -> String {
    address.map_or_else(|| "—".to_owned(), |a| format!("U{}.{:03}", a.universe, a.channel))
}

/// Keeps each element's address label in line with the patch ("hors
/// patch" once its fixture is removed). Called every frame, it works only
/// when the patch's revision or the number of elements changed
/// (`RealTypes::addresses_due`), then in O(n) with one map from fixture
/// numbers to addresses.
pub fn sync_addresses(show: &mut Show, patch: &sl_show::Show) {
    if !show.real_types.addresses_due(patch.revision(), show.elements.len()) {
        return;
    }
    let by_number: HashMap<u32, Option<Address>> = patch.patch().fixtures.iter().map(|f| (f.id.0, f.address)).collect();
    for element in &mut show.elements {
        let Some(id) = element.fixture else { continue };
        let text = by_number.get(&id).map_or_else(|| "hors patch".to_owned(), |address| address_text(*address));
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
        Kind::MovingHead => "Lyres",
        Kind::LedBar => "Fixes",
    }
}

/// The group fixtures being added join, as chosen in the add dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupChoice {
    /// A new group of their tab, with this name.
    New(String),
    /// A group that exists, by its index in `Show::groups`.
    Existing(usize),
    /// No group: the fixtures are only listed in their tab.
    Without,
}

/// The groups a fixture tab lists: those made for its kind, and any group
/// whose members are all fixtures of that kind (a block made from a
/// selection in the Groupes tab). Empty mixed groups belong to no tab.
#[must_use]
pub fn groups_in_tab(show: &Show, kind: Kind) -> Vec<usize> {
    let of_kind = |m: &Member| matches!(m, Member::Fixture(i) if show.elements.get(*i).is_some_and(|e| e.kind == kind));
    show.groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.kind == Some(kind) || (!group.members.is_empty() && group.members.iter().all(of_kind)))
        .map(|(g, _)| g)
        .collect()
}

/// The choice the add dialog starts with: the group of this tab named like
/// the fixtures (adding two more "MAC Aura" goes with the first ones),
/// otherwise a new group with that name. Never the first group of the tab
/// by default: the user sees the choice before adding.
#[must_use]
pub fn default_group(show: &Show, kind: Kind, name: &str) -> GroupChoice {
    let wanted = match name.trim() {
        "" => kind_label(kind),
        trimmed => trimmed,
    };
    let same = |g: &usize| show.groups.get(*g).is_some_and(|group| group.name.trim().to_lowercase() == wanted.to_lowercase());
    groups_in_tab(show, kind).into_iter().find(same).map_or_else(|| GroupChoice::New(unique_group_name(show, wanted)), GroupChoice::Existing)
}

/// `base`, or "base 2", "base 3"… if a group already has that name.
#[must_use]
pub fn unique_group_name(show: &Show, base: &str) -> String {
    let taken = |name: &str| show.groups.iter().any(|g| g.name.trim().to_lowercase() == name.to_lowercase());
    if !taken(base) {
        return base.to_owned();
    }
    // One more candidate than there are groups: one of them is free.
    (2..=show.groups.len() + 2).map(|n| format!("{base} {n}")).find(|name| !taken(name)).unwrap_or_else(|| base.to_owned())
}

/// The name a new group of the add dialog gets: the one typed, or the
/// tab's name when nothing is typed ("Lyres", or "Lyres 2" when that is
/// taken). The dialog announces this very name before adding.
#[must_use]
pub fn new_group_name(show: &Show, kind: Kind, typed: &str) -> String {
    match typed.trim() {
        "" => unique_group_name(show, kind_label(kind)),
        trimmed => trimmed.to_owned(),
    }
}

/// Puts `fixtures` (already checked by the caller's dialog) in the patch,
/// in one undo step, and on the canvas in a row, in the group chosen.
/// Returns their elements' indices. A group that no longer exists is
/// refused before anything is patched.
pub fn add(show: &mut Show, patch: &mut sl_show::Show, fixtures: Vec<Fixture>, kind: Kind, group: &GroupChoice) -> Result<Vec<usize>, String> {
    if let GroupChoice::Existing(index) = group
        && show.groups.get(*index).is_none()
    {
        return Err("ce groupe n'existe plus : choisis-en un autre".to_owned());
    }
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
    let group = join_group(show, kind, group);
    let places = rows::place(show, kind, fixtures.len());
    let mut added = Vec::with_capacity(fixtures.len());
    for (fixture, pos) in fixtures.into_iter().zip(places) {
        let index = show.elements.len();
        added.push(index);
        if let Some(g) = group.and_then(|g| show.groups.get_mut(g)) {
            g.members.push(Member::Fixture(index));
        }
        let profile = patch.patch().mode_of(&fixture).map_or(fallback_of_kind(kind), crate::real_types::fallback_profile);
        show.elements.push(Element {
            name: fixture.name.clone(),
            kind,
            profile,
            group,
            pos,
            address: address_text(fixture.address),
            locked: false,
            fixture: Some(fixture.id.0),
            bar: crate::model::Bar::DEFAULT,
            laser: None,
            mount: crate::model::Mount::DEFAULT,
        });
    }
    // What their GDTF file said of the movement, now that the type is used.
    crate::motion::adopt_pending(show, patch.patch());
    Ok(added)
}

/// The index of the group new fixtures go to, making it when it is new.
fn join_group(show: &mut Show, kind: Kind, choice: &GroupChoice) -> Option<usize> {
    match choice {
        GroupChoice::New(typed) => {
            let name = new_group_name(show, kind, typed);
            show.groups.push(Group { name, kind: Some(kind), members: Vec::new(), locked: false });
            Some(show.groups.len() - 1)
        }
        GroupChoice::Existing(index) => Some(*index),
        GroupChoice::Without => None,
    }
}

/// The profile a new fixture keeps when its mode cannot be read (never for
/// a fixture the patch just took): the spot for Lyres, the bar for Fixes.
const fn fallback_of_kind(kind: Kind) -> fixtures::Profile {
    match kind {
        Kind::MovingHead => fixtures::SPOT,
        Kind::LedBar => fixtures::BAR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Setting;
    use sl_show::{Position, builtin};
    use std::path::Path;

    fn fixture(id: u32, ty: usize, mode: usize, channel: u16) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode, address: Some(Address { universe: 1, channel }), position: Position::default() }
    }

    fn rig() -> (Show, sl_show::Show) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        add(&mut show, &mut patch, vec![fixture(1, builtin::RGBW, 0, 1)], Kind::LedBar, &GroupChoice::New("Barres".to_owned())).unwrap();
        add(&mut show, &mut patch, vec![fixture(2, builtin::MOVING_HEAD, 0, 10)], Kind::MovingHead, &GroupChoice::New("Lyres face".to_owned())).unwrap();
        (show, patch)
    }

    #[test]
    fn adding_puts_fixtures_in_the_patch_and_on_the_canvas() {
        let (show, patch) = rig();
        assert_eq!(patch.patch().fixtures.len(), 2);
        assert_eq!(show.elements.len(), 2);
        assert_eq!(show.groups.len(), 2, "one new group per batch");
        assert_eq!(show.elements[1].address, "U1.010");
        assert!(show.groups.iter().any(|g| g.name == "Lyres face" && g.kind == Some(Kind::MovingHead) && g.members == vec![Member::Fixture(1)]));
        assert_eq!(show.elements[1].group, Some(1), "its own group, for double-click");
    }

    #[test]
    fn new_fixtures_join_the_group_chosen_not_the_first_of_their_tab() {
        let (mut show, mut patch) = rig();
        // A second group of moving heads, made after "Lyres face".
        add(&mut show, &mut patch, vec![fixture(3, builtin::MOVING_HEAD, 0, 30)], Kind::MovingHead, &GroupChoice::New("Lyres contre".to_owned())).unwrap();
        add(&mut show, &mut patch, vec![fixture(4, builtin::MOVING_HEAD, 0, 50)], Kind::MovingHead, &GroupChoice::Existing(2)).unwrap();
        assert_eq!(show.groups[2].members, vec![Member::Fixture(2), Member::Fixture(3)]);
        assert_eq!(show.groups[1].members, vec![Member::Fixture(1)], "Lyres face is left alone");
        assert_eq!(show.elements[3].group, Some(2));
    }

    #[test]
    fn fixtures_added_without_a_group_are_only_listed_in_their_tab() {
        let (mut show, mut patch) = rig();
        add(&mut show, &mut patch, vec![fixture(3, builtin::RGB, 0, 40)], Kind::LedBar, &GroupChoice::Without).unwrap();
        assert_eq!(show.groups.len(), 2);
        assert_eq!(show.elements[2].group, None);
        assert!(show.groups.iter().all(|g| !g.members.contains(&Member::Fixture(2))));
    }

    #[test]
    fn a_group_that_no_longer_exists_is_refused_before_patching() {
        let (mut show, mut patch) = rig();
        assert!(add(&mut show, &mut patch, vec![fixture(3, builtin::RGB, 0, 40)], Kind::LedBar, &GroupChoice::Existing(9)).is_err());
        assert_eq!(patch.patch().fixtures.len(), 2, "nothing patched");
        assert_eq!(show.elements.len(), 2);
    }

    #[test]
    fn the_group_offered_first_is_the_one_named_like_the_fixtures() {
        let (show, _) = rig();
        assert_eq!(default_group(&show, Kind::MovingHead, " lyres FACE "), GroupChoice::Existing(1));
        assert_eq!(default_group(&show, Kind::MovingHead, "Lyre basique"), GroupChoice::New("Lyre basique".to_owned()));
        // A group of the same name in another tab is not offered.
        assert_eq!(default_group(&show, Kind::LedBar, "Lyres face"), GroupChoice::New("Lyres face 2".to_owned()));
        assert_eq!(default_group(&show, Kind::LedBar, "  "), GroupChoice::New("Fixes".to_owned()));
    }

    #[test]
    fn a_tab_lists_its_groups_and_blocks_of_its_fixtures_only() {
        let (mut show, _) = rig();
        show.groups.push(Group { name: "Mixte".to_owned(), kind: None, members: vec![Member::Fixture(1)], locked: false });
        show.groups.push(Group { name: "Vide".to_owned(), kind: None, members: Vec::new(), locked: false });
        assert_eq!(groups_in_tab(&show, Kind::MovingHead), vec![1, 2], "the patch group and a block of moving heads");
        assert_eq!(groups_in_tab(&show, Kind::LedBar), vec![0]);
    }

    #[test]
    fn added_fixtures_keep_the_profile_their_mode_suggests_whatever_the_tab() {
        let (mut show, mut patch) = rig();
        assert_eq!(show.elements[0].profile, fixtures::BAR, "an RGBW bar");
        assert_eq!(show.elements[1].profile, fixtures::SPOT, "Lyre basique has a gobo");
        add(&mut show, &mut patch, vec![fixture(3, builtin::MOVING_HEAD, 0, 40)], Kind::LedBar, &GroupChoice::Without).unwrap();
        assert_eq!((show.elements[2].kind, show.elements[2].profile), (Kind::LedBar, fixtures::SPOT), "the tab chosen by hand stays");
    }

    /// `count` patch fixtures of type `ty`, numbered from `first`, each on
    /// its own 16 channels from universe `universe`.
    fn batch(first: u32, count: u32, ty: usize, universe: u16) -> Vec<Fixture> {
        (0..count)
            .map(|i| {
                let (u, slot) = (universe + u16::try_from(i / 32).unwrap(), u16::try_from(i % 32).unwrap());
                Fixture { address: Some(Address { universe: u, channel: 1 + slot * 16 }), ..fixture(first + i, ty, 0, 1) }
            })
            .collect()
    }

    #[test]
    fn sixty_bars_then_sixty_lyres_added_to_the_demo_overlap_nothing() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let before = show.elements.len();
        add(&mut show, &mut patch, batch(1, 60, builtin::RGB, 1), Kind::LedBar, &GroupChoice::Without).unwrap();
        add(&mut show, &mut patch, batch(101, 60, builtin::MOVING_HEAD, 5), Kind::MovingHead, &GroupChoice::Without).unwrap();
        assert_eq!(show.elements.len(), before + 120);
        let bodies: Vec<egui::Rect> = (0..show.elements.len()).map(|i| crate::canvas_draw::element_body(&show.elements[i], show.fixture_look(i))).collect();
        for new in before..bodies.len() {
            for other in (0..bodies.len()).filter(|o| *o != new) {
                assert!(!bodies[new].intersects(bodies[other]), "« {} » at {:?} overlaps « {} » at {:?}", show.elements[new].name, show.elements[new].pos, show.elements[other].name, show.elements[other].pos);
            }
        }
        // Each batch starts after what was already on the plan.
        assert!(show.elements[before].pos.y > 7.2, "the first bar goes after the demo's bars");
    }

    #[test]
    fn a_second_batch_goes_on_where_the_first_stopped() {
        let (mut show, mut patch) = rig();
        add(&mut show, &mut patch, batch(10, 3, builtin::MOVING_HEAD, 2), Kind::MovingHead, &GroupChoice::Without).unwrap();
        let heads: Vec<egui::Pos2> = show.kind_members(Kind::MovingHead).map(|i| show.elements[i].pos).collect();
        assert_eq!(heads, [2.0, 3.0, 4.0, 5.0].map(|x| egui::Pos2::new(x, 9.5)), "on the same row, one per metre");
    }

    #[test]
    fn what_the_canvas_gives_reaches_dmx() {
        let (mut show, patch) = rig();
        show.output.set(Setting::FixtureIntensity(0), crate::state::Value::Number(1.0));
        show.output.set(Setting::FixtureColor(0), crate::state::Value::Color(egui::Color32::from_rgb(255, 255, 0)));
        show.output.set(Setting::FixtureIntensity(1), crate::state::Value::Number(0.5));
        let frames = dmx(&mut show, &patch);
        let u = frames.universe(1).unwrap();
        // RGBW bar without dimmer: yellow = red + green, no shared white.
        assert_eq!((u.levels.get(1), u.levels.get(2), u.levels.get(3), u.levels.get(4)), (Ok(255), Ok(255), Ok(0), Ok(0)));
        // Moving head: dimmer at half; pan at the canvas' resting middle.
        assert_eq!(u.levels.get(10 + 5), Ok(128), "dimmer");
        assert_eq!(u.levels.get(10), Ok(128), "pan coarse");
    }

    #[test]
    fn what_the_canvas_does_not_set_stays_at_the_fixtures_rest() {
        let (mut show, patch) = rig();
        let u = dmx(&mut show, &patch).universes.remove(0);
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
        add(&mut show, &mut patch, vec![again], Kind::LedBar, &GroupChoice::Existing(0)).unwrap();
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
        let u = dmx(&mut show, &patch).universes.remove(0);
        assert_eq!((u.levels.get(1), u.levels.get(4)), (Ok(0), Ok(255)));
    }

    /// The frames as `DesignApp::send_dmx` computes them: the mirror of
    /// the patch brought up to date first.
    fn dmx(show: &mut Show, patch: &sl_show::Show) -> Frames {
        crate::real_types::sync(show, patch);
        frames(show, patch, &Sampled::default(), &mut Buffers::default())
    }

    #[test]
    fn emitters_say_where_the_light_goes() {
        let types = sl_show::builtin::types();
        let emitters = |ty: usize| types.get(ty).and_then(|t| t.modes.first()).map(Emitters::of).unwrap();
        assert_eq!(emitters(builtin::RGBW), Emitters { white: true, rgb: true, ..Emitters::default() });
        assert_eq!(emitters(builtin::MOVING_HEAD), Emitters { dimmer: true, ..Emitters::default() });
    }

    #[test]
    fn address_labels_follow_the_patch_only_when_it_changes() {
        let (mut show, mut patch) = rig();
        show.elements[0].address = "écrit à la main".to_owned();
        sync_addresses(&mut show, &patch);
        assert_eq!(show.elements[0].address, "U1.001", "first sync: written");
        show.elements[0].address = "écrit à la main".to_owned();
        sync_addresses(&mut show, &patch);
        assert_eq!(show.elements[0].address, "écrit à la main", "nothing changed: nothing rewritten");
        patch.apply(Command::RemoveFixture(FixtureId(1))).unwrap();
        sync_addresses(&mut show, &patch);
        assert_eq!(show.elements[0].address, "hors patch");
        assert_eq!(show.elements[1].address, "U1.010");
    }
}
