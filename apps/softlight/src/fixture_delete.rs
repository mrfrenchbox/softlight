//! « Supprimer » for fixtures: takes them off the plan and out of the real
//! patch together, in one step of the undo history (Ctrl+Z brings them
//! back with their patch, addresses, groups, scene values and MIDI
//! assignments). « Retirer » in the Patch view only unpatches, leaving the
//! fixture on the plan « hors patch »; this removes it for good.
//!
//! Rules: refused in Live (the patch is locked there) and for a fixture
//! with a padlock (its own or its group's), with a line in the status bar.
//! The canvas side, everything renumbered, is `Show::delete_fixtures`
//! (`model/fixture_ops.rs`). Asking first (« Supprimer 3 projecteurs ? »,
//! which the user can turn off) is `ask.rs`: every view that offers
//! « Supprimer » (the plan's and the lists' right-click menus, the Delete
//! and Backspace keys, the inspector, the palette) only leaves a request
//! there (`request`), served once per frame by `DesignApp::frame`
//! (`serve_delete`, after the actions, before the history looks).
//!
//! All on the window's thread, under the application's lock.

mod ask;

pub use ask::{request, serve};

use sl_show::{Command, FixtureId};

use crate::edit_rules::PlanItem;
use crate::model::Show;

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

/// Deletes the fixtures at `indices` from the plan and from the patch.
/// Returns the status bar's line, or why nothing was deleted.
pub fn delete(show: &mut Show, patch: &mut sl_show::Show, indices: &[usize]) -> Result<String, String> {
    let wanted: Vec<usize> = indices.iter().copied().filter(|i| *i < show.elements.len()).collect();
    if wanted.is_empty() {
        return Err("Aucun projecteur à supprimer : sélectionne-les d'abord".to_owned());
    }
    if let Some(why) = refusal(show, &wanted) {
        return Err(why);
    }
    let numbers: Vec<Command> = wanted
        .iter()
        .filter_map(|i| show.elements.get(*i).and_then(|e| e.fixture))
        .filter(|n| patch.patch().fixture(FixtureId(*n)).is_some())
        .map(|n| Command::RemoveFixture(FixtureId(n)))
        .collect();
    if !numbers.is_empty() {
        patch.apply(Command::Batch(numbers)).map_err(|e| format!("Le patch a refusé la suppression : {e}"))?;
    }
    let gone = show.delete_fixtures(wanted);
    crate::real_types::sync(show, patch);
    crate::patch_bridge::sync_addresses(show, patch);
    Ok(done_message(gone.len()))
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
