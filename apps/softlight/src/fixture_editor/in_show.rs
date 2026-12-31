//! « Mettre dans le show »: the draft takes the place of the type it was
//! opened from (or of the show's type with the same maker and model),
//! under the fixtures that use it, each keeping its mode, its address and
//! its values; else it joins the show's types and the add dialog opens on
//! it. One step of the show's undo, like every change of the patch.

use sl_library::draft::Draft;
use sl_show::{Command, FixtureId, FixtureType, Patch};

use super::Open;
use crate::fixture_library::same;
use crate::model::Show;

/// What was done.
#[derive(Debug, PartialEq, Eq)]
pub struct Put {
    /// For the status bar.
    pub text: String,
    /// The place of a type that is new to the show: nothing uses it yet.
    pub add: Option<usize>,
}

/// The show's type the draft replaces, and whether the draft still knows
/// its modes by their places.
fn replaced(open: &Open, made: &FixtureType, patch: &Patch) -> Option<(usize, bool)> {
    let opened = open.origin.in_show.as_ref().filter(|(index, maker, name)| patch.types.get(*index).is_some_and(|t| (&t.manufacturer, &t.name) == (maker, name)));
    let counted = |index: usize| patch.types.get(index).is_some_and(|t| t.modes.iter().map(|m| &m.name).eq(&open.counted));
    opened.map(|(index, ..)| (*index, counted(*index))).or_else(|| Some((patch.types.iter().position(|t| same(t, made))?, false)))
}

/// The mode each fixture of type `index` takes in the draft, for those
/// whose mode changes place.
fn modes(draft: &Draft, patch: &Patch, index: usize, opened: bool) -> Result<Vec<(FixtureId, usize)>, String> {
    let names = patch.types.get(index).map_or(&[][..], |t| t.modes.as_slice());
    let mut moved = Vec::new();
    for fixture in patch.fixtures.iter().filter(|f| f.fixture_type == index) {
        let name = names.get(fixture.mode).map_or("", |m| m.name.as_str());
        let Some(mode) = draft.mode_for(fixture.mode, name, opened) else {
            let users = patch.fixtures.iter().filter(|f| f.fixture_type == index && f.mode == fixture.mode).count();
            return Err(format!("le mode « {name} » sert à {users} projecteur(s) du show et n'est plus dans la fiche : remets-le, ou change d'abord leur mode"));
        };
        if mode != fixture.mode {
            moved.push((fixture.id, mode));
        }
    }
    Ok(moved)
}

/// Puts the draft in the show, or says why it cannot.
pub fn put(open: &mut Open, show: &mut Show, patch: &mut sl_show::Show) -> Result<Put, String> {
    if !show.patch_editable() {
        return Err(crate::edit_rules::PATCH_LOCKED.to_owned());
    }
    let made = open.draft.build();
    if sl_show::builtin::types().iter().any(|t| same(t, &made)) {
        return Err(format!("« {} » est un projecteur intégré à softlight : donne un autre nom au tien", made.name));
    }
    let called = format!("{} {}", made.manufacturer, made.name);
    let put = match replaced(open, &made, patch.patch()) {
        Some((index, opened)) => {
            if patch.patch().types.iter().enumerate().any(|(i, t)| i != index && same(t, &made)) {
                return Err(format!("le show a déjà un autre « {called} »"));
            }
            let modes = modes(&open.draft, patch.patch(), index, opened)?;
            let ids: Vec<u32> = patch.patch().fixtures.iter().filter(|f| f.fixture_type == index).map(|f| f.id.0).collect();
            patch.apply(Command::ReplaceType { index, fixture_type: made.clone(), modes }).map_err(|e| e.to_string())?;
            mark_lasers(show, &open.draft, &made, &ids);
            Put { text: format!("« {called} » corrigé dans le show, pour {} projecteur(s)", ids.len()), add: None }
        }
        None => {
            patch.apply(Command::AddType(made.clone())).map_err(|e| e.to_string())?;
            Put { text: format!("« {called} » est dans le show : choisis combien en ajouter"), add: patch.patch().types.len().checked_sub(1) }
        }
    };
    show.motion_live.file_read(&made.manufacturer, &made.name, open.draft.motion);
    let index = put.add.or_else(|| patch.patch().types.iter().position(|t| same(t, &made)));
    open.origin.in_show = index.map(|i| (i, made.manufacturer.clone(), made.name.clone()));
    for (i, mode) in open.draft.modes.iter_mut().enumerate() {
        mode.was = Some(i);
    }
    open.counted = made.modes.iter().map(|m| m.name.clone()).collect();
    // Finding a mode again is no change to undo.
    open.settled = open.draft.clone();
    open.kept = open.draft.clone();
    Ok(put)
}

/// A type that has just been said to be a laser, and whose name does not
/// say so: its fixtures obey the « Laser » switch from now on. The other
/// way round is left to their menu: nothing here gives a laser back its
/// light.
fn mark_lasers(show: &mut Show, draft: &Draft, made: &FixtureType, ids: &[u32]) {
    if draft.laser && !crate::laser::named(&made.manufacturer, &made.name) {
        let elements: Vec<usize> = show.elements.iter().enumerate().filter(|(_, e)| e.fixture.is_some_and(|id| ids.contains(&id))).map(|(i, _)| i).collect();
        show.set_laser(&elements, true);
    }
}
