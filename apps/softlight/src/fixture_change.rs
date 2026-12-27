//! Changing fixtures that are already there, without deleting them: their
//! name, their mode, where they start in DMX. The plan and the patch
//! change together, one step of the undo history each time. What a fixture
//! keeps in another mode (its place on the plan, its groups, what its
//! channels still do in the scenes, the cues, the curves and the MIDI
//! assignments) and what is forgotten: `real_types/new_places.rs`.
//!
//! A mode or an address that does not fit changes nothing: it comes back
//! as a refusal in French, with what is in the way and, when there is one,
//! the same change at the first free place, for a button to ask again.
//!
//! Called on the user's action by the fixtures' card
//! (`inspector_fixtures/card.rs`) and by the Patch view, on the window's
//! thread, under the application's lock. Never in Live, which locks the
//! patch (`Show::patch_editable`).

use sl_show::{Address, Command, Fixture, FixtureId, Mode, Patch, PatchError};

use crate::model::Show;

/// Characters kept at most in a fixture's name.
pub const MAX_NAME: usize = 64;

/// What is asked of fixtures of the patch: another mode, another place in
/// DMX, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    /// The fixtures, in the order they are addressed.
    pub fixtures: Vec<FixtureId>,
    /// The mode they all take, by its place in their type; `None`: each
    /// keeps its own.
    pub mode: Option<usize>,
    /// Where the first one starts, the others right after it, in the next
    /// universe when one is full; `None`: each stays where it is.
    pub start: Option<Address>,
}

/// Why a change was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// In French, for the user.
    pub why: String,
    /// The same change at the first free place, when there is one.
    pub instead: Option<Wanted>,
}

/// « 1.052 »: the universe and the channel, as the patch's columns say it.
#[must_use]
pub fn place_text(at: Address) -> String {
    format!("{}.{:03}", at.universe, at.channel)
}

/// « Standard (11 canaux) »: a mode and what it takes, as the menus list
/// it; « 3 canaux » for one named so.
#[must_use]
pub fn mode_text(mode: &Mode) -> String {
    let count = mode.footprint();
    let count = format!("{count} {}", if count > 1 { "canaux" } else { "canal" });
    if mode.name == count { count } else { format!("{} ({count})", mode.name) }
}

/// Renames canvas fixture `index`, on the plan and in the patch, when what
/// was typed is a name: trimmed, `MAX_NAME` characters at most.
pub fn rename(show: &mut Show, patch: &mut sl_show::Show, index: usize, typed: &str) {
    let name: String = typed.trim().chars().take(MAX_NAME).collect();
    let editable = show.patch_editable();
    let Some(element) = show.elements.get_mut(index).filter(|_| editable && !name.is_empty()) else { return };
    let other_in_patch = element.fixture.map(FixtureId).filter(|id| patch.patch().fixture(*id).is_some_and(|f| f.name != name));
    // A number the patch does not have is left alone: « hors patch ».
    if let Some(id) = other_in_patch
        && patch.apply(Command::Rename(id, name.clone())).is_err()
    {
        return;
    }
    element.name = name;
}

/// Where fixtures of the patch could go as they are, one after the other:
/// the first free place from `universe` on, their own channels being free.
#[must_use]
pub fn first_place(patch: &Patch, fixtures: &[FixtureId], universe: u16) -> Option<Address> {
    patch.room_for(universe, &footprints(patch, &Wanted { fixtures: fixtures.to_vec(), ..Wanted::default() }), fixtures)
}

/// Makes the change, all of it or nothing (see the module's header).
pub fn change(show: &mut Show, patch: &mut sl_show::Show, wanted: &Wanted) -> Result<(), Refusal> {
    if !show.patch_editable() {
        return Err(Refusal { why: crate::edit_rules::PATCH_LOCKED.to_owned(), instead: None });
    }
    let footprints = footprints(patch.patch(), wanted);
    let Some(commands) = commands(patch.patch(), wanted, &footprints) else { return Ok(()) };
    // The mirror as the patch still is: it sees each mode change.
    crate::real_types::sync(show, patch);
    patch.apply(Command::Batch(commands)).map_err(|e| refusal(patch.patch(), wanted, &footprints, &e))?;
    crate::real_types::sync(show, patch);
    if wanted.mode.is_some() {
        for element in &mut show.elements {
            let fixture = element.fixture.map(FixtureId).filter(|id| wanted.fixtures.contains(id)).and_then(|id| patch.patch().fixture(id));
            if let Some(mode) = fixture.and_then(|f| patch.patch().mode_of(f).ok()) {
                element.profile = crate::real_types::fallback_profile(mode);
            }
        }
    }
    crate::patch_bridge::sync_addresses(show, patch);
    Ok(())
}

/// The mode `fixture` would be in.
fn mode_wanted<'a>(patch: &'a Patch, wanted: &Wanted, fixture: &Fixture) -> Option<&'a Mode> {
    patch.types.get(fixture.fixture_type)?.modes.get(wanted.mode.unwrap_or(fixture.mode))
}

/// The channels each fixture would take, in order (1 when not known: the
/// patch then refuses the change).
fn footprints(patch: &Patch, wanted: &Wanted) -> Vec<u16> {
    wanted.fixtures.iter().map(|id| patch.fixture(*id).and_then(|f| mode_wanted(patch, wanted, f)).map_or(1, Mode::footprint)).collect()
}

/// The patch commands making the change; `None` when everything is
/// already so. Every address is let go first: fixtures moved together
/// never meet on the way, only where they end.
fn commands(patch: &Patch, wanted: &Wanted, footprints: &[u16]) -> Option<Vec<Command>> {
    let now: Vec<Option<&Fixture>> = wanted.fixtures.iter().map(|id| patch.fixture(*id)).collect();
    let own = || now.iter().map(|f| f.and_then(|f| f.address));
    let to: Vec<Option<Address>> = match wanted.start {
        // The first one goes where it is asked, or nowhere: never to the
        // next universe without a word.
        Some(start) => sl_show::in_a_row(start, footprints.iter().copied()).enumerate().map(|(n, at)| Some(if n == 0 { start } else { at })).collect(),
        None => own().collect(),
    };
    let same_mode = wanted.mode.is_none_or(|mode| now.iter().all(|f| f.is_some_and(|f| f.mode == mode)));
    if same_mode && own().eq(to.iter().copied()) {
        return None;
    }
    let ids = || wanted.fixtures.iter().copied();
    let let_go = ids().map(|id| Command::SetAddress(id, None));
    let modes = wanted.mode.into_iter().flat_map(|mode| ids().map(move |id| Command::SetMode(id, mode)));
    let placed = ids().zip(to).map(|(id, at)| Command::SetAddress(id, at));
    Some(let_go.chain(modes).chain(placed).collect())
}

/// Why the patch refused the change, and the same change where there is
/// room.
fn refusal(patch: &Patch, wanted: &Wanted, footprints: &[u16], error: &PatchError) -> Refusal {
    let (PatchError::Overlap { .. } | PatchError::OutOfUniverse { .. }) = error else { return Refusal { why: error.to_string(), instead: None } };
    let own = || wanted.fixtures.iter().find_map(|id| patch.fixture(*id)?.address);
    let universe = wanted.start.or_else(own).map_or(1, |at| at.universe);
    let room = patch.room_for(universe, footprints, &wanted.fixtures);
    let end = room.map_or_else(|| "Il n'y a plus de place.".to_owned(), |at| format!("La première place libre est {}.", place_text(at)));
    Refusal { why: format!("{}. {end}", in_the_way(patch, wanted, footprints, error)), instead: room.map(|start| Wanted { start: Some(start), ..wanted.clone() }) }
}

/// What is in the way: another fixture, or the end of the universe.
fn in_the_way(patch: &Patch, wanted: &Wanted, footprints: &[u16], error: &PatchError) -> String {
    let name = |id: FixtureId| patch.fixture(id).map_or_else(|| format!("n° {}", id.0), |f| format!("« {} »", f.name));
    let alone = wanted.fixtures.len() == 1;
    // Several: which one of them does not fit.
    let who = |id: FixtureId| if alone { String::new() } else { format!("{} ", name(id)) };
    let problem = match error {
        PatchError::Overlap { id, with } => format!("{}chevauche {}", who(*id), name(*with)),
        PatchError::OutOfUniverse { id, .. } => format!("{}dépasse le canal 512", who(*id)),
        other => other.to_string(),
    };
    let first = wanted.fixtures.first().and_then(|id| patch.fixture(*id));
    let mode = first.filter(|f| wanted.mode.is_some_and(|mode| mode != f.mode)).and_then(|f| mode_wanted(patch, wanted, f));
    match (mode, wanted.start) {
        (Some(mode), _) if alone => format!("« {} » prend {} canaux et {problem}", mode.name, mode.footprint()),
        (Some(mode), _) => format!("« {} » prend {} canaux : {problem}", mode.name, footprints.first().copied().unwrap_or(1)),
        (None, Some(start)) if alone => format!("{} {problem}", place_text(start)),
        (None, Some(start)) => format!("À partir de {}, {problem}", place_text(start)),
        (None, None) => problem,
    }
}

#[cfg(test)]
pub(crate) mod tests;
