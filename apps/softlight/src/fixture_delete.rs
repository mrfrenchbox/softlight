//! « Supprimer » for fixtures: takes them off the plan and out of the real
//! patch together, in one step of the undo history (Ctrl+Z brings them
//! back with their patch, addresses, groups, scene values and MIDI
//! assignments). One rule both ways: deleting from the plan removes from
//! the patch, and « Supprimer » in the Patch view, on the same selection,
//! removes from the plan. A patch fixture no plan fixture drives is deleted
//! from its row there (`Wanted::from_patch`). Only « Dépatcher » keeps a
//! fixture, without an address.
//!
//! Rules: refused in Live (the patch is locked there) and for a fixture
//! with a padlock (its own or its group's), with a line in the status bar.
//! The canvas side, everything renumbered, is `Show::delete_fixtures`
//! (`model/fixture_ops.rs`). Asking first (« Supprimer 3 projecteurs ? »,
//! which the user can turn off) is `ask.rs`: every view that offers
//! « Supprimer » (the plan's and the lists' right-click menus, the Delete
//! and Backspace keys, the inspector, the palette, the Patch view) only
//! leaves a request there (`request`, `request_from_patch`), served once
//! per frame by `DesignApp::frame` (`serve_delete`, after the actions,
//! before the history looks).
//!
//! All on the window's thread, under the application's lock.

mod ask;

pub use ask::{asking, request, request_from_patch, serve};

use sl_show::{Command, FixtureId};

use crate::edit_rules::PlanItem;
use crate::model::Show;

/// What one deletion takes away.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    /// Fixtures of the plan, by canvas number (sorted, each once).
    pub indices: Vec<usize>,
    /// Fixtures of the patch that no fixture of the plan drives.
    pub patch_only: Vec<FixtureId>,
}

impl Wanted {
    /// The plan's fixtures at `indices` (those not there are dropped).
    #[must_use]
    pub fn on_plan(show: &Show, indices: impl IntoIterator<Item = usize>) -> Self {
        let mut indices: Vec<usize> = indices.into_iter().filter(|i| *i < show.elements.len()).collect();
        indices.sort_unstable();
        indices.dedup();
        Self { indices, patch_only: Vec::new() }
    }

    /// The patch fixtures numbered `ids`: the plan's fixtures driving
    /// them, and those no plan fixture drives. Numbers not in the patch
    /// are dropped.
    #[must_use]
    pub fn from_patch(show: &Show, patch: &sl_show::Show, ids: &[FixtureId]) -> Self {
        let mut patch_only = Vec::new();
        let mut indices = Vec::new();
        for id in ids.iter().filter(|id| patch.patch().fixture(**id).is_some()) {
            let driving: Vec<usize> = (0..show.elements.len()).filter(|i| show.elements[*i].fixture == Some(id.0)).collect();
            if driving.is_empty() {
                patch_only.push(*id);
            }
            indices.extend(driving);
        }
        patch_only.sort_unstable_by_key(|id| id.0);
        patch_only.dedup();
        Self { patch_only, ..Self::on_plan(show, indices) }
    }

    /// Nothing to delete.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.indices.is_empty() && self.patch_only.is_empty()
    }

    /// The names the question lists: the plan's, then the patch's.
    #[must_use]
    pub fn names(&self, show: &Show, patch: &sl_show::Show) -> Vec<String> {
        let plan = self.indices.iter().map(|i| show.elements.get(*i).map_or_else(|| "?".to_owned(), |e| e.name.clone()));
        let in_patch = self.patch_only.iter().map(|id| patch.patch().fixture(*id).map_or_else(|| "?".to_owned(), |f| f.name.clone()));
        plan.chain(in_patch).collect()
    }
}

/// Why the fixtures at `indices` cannot be deleted now, in French for the
/// status bar: Live mode, or a padlock. `None`: they can.
#[must_use]
pub fn refusal(show: &Show, indices: &[usize]) -> Option<String> {
    if !show.patch_editable() {
        return Some(crate::edit_rules::DELETE_LOCKED.to_owned());
    }
    let locked: Vec<&str> = indices.iter().filter(|i| show.is_locked(PlanItem::Fixture(**i))).filter_map(|i| show.elements.get(*i)).map(|e| e.name.as_str()).collect();
    match locked.as_slice() {
        [] => None,
        [one] => Some(format!("« {one} » est verrouillé (cadenas, le sien ou celui de son groupe) : déverrouille-le pour le supprimer")),
        [first, ..] => Some(format!("{} projecteurs sont verrouillés (cadenas), dont « {first} » : déverrouille-les pour les supprimer", locked.len())),
    }
}

/// Deletes what `wanted` names from the plan and from the patch, as one
/// patch command and one change of the plan (one step of the history).
/// Returns the status bar's line, or why nothing was deleted.
pub fn delete_wanted(show: &mut Show, patch: &mut sl_show::Show, wanted: &Wanted) -> Result<String, String> {
    let indices: Vec<usize> = wanted.indices.iter().copied().filter(|i| *i < show.elements.len()).collect();
    let patch_only: Vec<FixtureId> = wanted.patch_only.iter().copied().filter(|id| patch.patch().fixture(*id).is_some()).collect();
    if indices.is_empty() && patch_only.is_empty() {
        return Err("Aucun projecteur à supprimer : sélectionne-les d'abord".to_owned());
    }
    if let Some(why) = refusal(show, &indices) {
        return Err(why);
    }
    let driven = indices.iter().filter_map(|i| show.elements.get(*i).and_then(|e| e.fixture)).map(FixtureId);
    let mut numbers: Vec<FixtureId> = driven.chain(patch_only.iter().copied()).filter(|id| patch.patch().fixture(*id).is_some()).collect();
    numbers.sort_unstable_by_key(|id| id.0);
    numbers.dedup();
    if !numbers.is_empty() {
        let commands = numbers.into_iter().map(Command::RemoveFixture).collect();
        patch.apply(Command::Batch(commands)).map_err(|e| format!("Le patch a refusé la suppression : {e}"))?;
    }
    let gone = show.delete_fixtures(indices);
    crate::real_types::sync(show, patch);
    crate::patch_bridge::sync_addresses(show, patch);
    Ok(done_message(gone.len() + patch_only.len()))
}

/// The status bar's line once `count` fixtures are deleted.
#[must_use]
pub fn done_message(count: usize) -> String {
    if count == 1 { "1 projecteur supprimé (Ctrl+Z pour annuler)".to_owned() } else { format!("{count} projecteurs supprimés (Ctrl+Z pour annuler)") }
}

/// The confirmation's question for the fixtures named `names`.
#[must_use]
pub fn question(names: &[String]) -> String {
    match names {
        [one] => format!("Supprimer le projecteur « {one} » ?"),
        _ => format!("Supprimer {} projecteurs ?", names.len()),
    }
}

#[cfg(test)]
mod tests;
