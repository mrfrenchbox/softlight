//! What may be moved on the plan, so nothing changes by accident:
//! - only in Edit mode (Live locks everything);
//! - only what the open tab is about: surfaces in the Surfaces tab, every
//!   moving head (spots and washes together) in Lyres, fixed fixtures in
//!   Fixes, outputs in Sorties, and the members of the selected group in
//!   Groupes;
//! - never an element that is locked, or that belongs to a locked group.
//!
//! The patch follows the same Live lock (`patch_editable`): no fixture is
//! added, removed or re-addressed during the show. Live also opens no file
//! dialog of the system and puts no other show in place
//! (`file_actions_allowed`): while a dialog is open the output windows
//! freeze and the blackout key is dead; another show cuts everything.
//!
//! Selecting and inspecting stay possible everywhere; the inspector's own
//! fields remain usable (they are deliberate), but respect the locks.
//! One stated exception: changing the stage's size around a fixed point
//! (`Show::resize_stage`, Edit mode only) moves everything placed together,
//! locked items and locked groups included, otherwise the rig would tear
//! apart.
//!
//! Methods of `model::Show`, asked by the plan (`canvas.rs`,
//! `canvas_grab.rs`) on the window's thread, every frame while it is drawn.

use crate::model::{Focus, Kind, Member, Show, Tab};

/// Something placed on the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanItem {
    /// By index into `Show::surfaces`.
    Surface(usize),
    /// A canvas fixture, by index into `Show::elements`.
    Fixture(usize),
    /// An output's zone, by index into `Show::outputs`.
    Output(usize),
}

impl Show {
    /// Whether the element, or a group it belongs to, is locked.
    #[must_use]
    pub fn is_locked(&self, item: PlanItem) -> bool {
        let own = match item {
            PlanItem::Surface(i) => self.surfaces.get(i).is_some_and(|s| s.locked),
            PlanItem::Fixture(i) => self.elements.get(i).is_some_and(|e| e.locked),
            PlanItem::Output(i) => self.outputs.get(i).is_some_and(|o| o.locked),
        };
        own || self.groups.iter().any(|g| g.locked && member_of(item).is_some_and(|m| g.members.contains(&m)))
    }

    /// Whether the open tab is about this element.
    #[must_use]
    pub fn tab_allows(&self, item: PlanItem) -> bool {
        match (self.tab, item) {
            (Tab::Surfaces, PlanItem::Surface(_)) | (Tab::Outputs, PlanItem::Output(_)) => true,
            (Tab::MovingHeads | Tab::Fixed, PlanItem::Fixture(i)) => self.elements.get(i).is_some_and(|e| tab_of(e.kind) == self.tab),
            (Tab::Groups, PlanItem::Surface(_) | PlanItem::Fixture(_)) => {
                let Focus::Group(g) = self.focus else { return false };
                self.groups.get(g).is_some_and(|group| member_of(item).is_some_and(|m| group.members.contains(&m)))
            }
            _ => false,
        }
    }

    /// Whether this element may be moved or reshaped on the plan now.
    #[must_use]
    pub fn can_edit_on_plan(&self, item: PlanItem) -> bool {
        self.layout_editable() && self.tab_allows(item) && !self.is_locked(item)
    }

    /// Whether the patch may change now: adding, removing, re-addressing,
    /// patching or unpatching fixtures, and undoing or redoing patch
    /// changes. Live locks it, like the layout (`layout_editable`).
    #[must_use]
    pub fn patch_editable(&self) -> bool {
        self.layout_editable()
    }

    /// Whether a file dialog of the system may open now (« Ouvrir… »,
    /// « Enregistrer sous… », a GDTF file, SVG import and export), or
    /// another show take the place of this one (« Nouveau show », the
    /// demonstration, a show file dropped on the window). Not in Live:
    /// while a dialog is open the window's thread draws nothing, so the
    /// output windows freeze on their last picture and the blackout key
    /// (Ctrl+B) is dead, though the light keeps playing; and another show
    /// cuts the light and the video. Saving a show to
    /// its own file opens no dialog and stays possible.
    #[must_use]
    pub fn file_actions_allowed(&self) -> bool {
        self.mode == crate::model::Mode::Edit
    }

    /// What the open tab lets you move on the plan, for the toolbar hint.
    #[must_use]
    pub fn plan_scope(&self) -> &'static str {
        match self.tab {
            Tab::Surfaces => "surfaces",
            Tab::MovingHeads => "lyres",
            Tab::Fixed => "fixes",
            Tab::Outputs => "sorties",
            Tab::Groups => "membres du groupe choisi",
            Tab::Media => "rien (glisser un média sur une surface)",
        }
    }
}

/// What the patch's buttons say while Live locks the patch.
pub const PATCH_LOCKED: &str = "Patch verrouillé en Live : repasse en Édition (touche E) pour ajouter, retirer ou réadresser des projecteurs.";

/// What the status bar and the greyed « Supprimer » entries say while Live
/// locks the patch (`fixture_delete`).
pub const DELETE_LOCKED: &str = "Mode Live : repasse en Édition (touche E) pour supprimer des projecteurs.";

/// What the status bar and the greyed menu entries say when Live refuses
/// a file action (`Show::file_actions_allowed`).
pub const FILE_ACTION_LOCKED: &str = "Mode Live : repasse en Édition (touche E) pour changer de show, enregistrer sous, importer ou exporter un fichier.";

/// The item as a group member; outputs never belong to groups.
const fn member_of(item: PlanItem) -> Option<Member> {
    match item {
        PlanItem::Surface(i) => Some(Member::Surface(i)),
        PlanItem::Fixture(i) => Some(Member::Fixture(i)),
        PlanItem::Output(_) => None,
    }
}

/// The tab that lists fixtures of a kind.
#[must_use]
pub const fn tab_of(kind: Kind) -> Tab {
    match kind {
        Kind::MovingHead => Tab::MovingHeads,
        Kind::LedBar => Tab::Fixed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn demo() -> Show {
        Show::demo(Path::new("does-not-exist"), Path::new("does-not-exist"))
    }

    #[test]
    fn only_what_the_tab_is_about_can_move() {
        let mut show = demo();
        show.tab = Tab::Surfaces;
        assert!(show.can_edit_on_plan(PlanItem::Surface(0)));
        assert!(!show.can_edit_on_plan(PlanItem::Fixture(0)));
        assert!(!show.can_edit_on_plan(PlanItem::Output(0)));
        show.tab = Tab::Outputs;
        assert!(show.can_edit_on_plan(PlanItem::Output(0)));
        assert!(!show.can_edit_on_plan(PlanItem::Surface(0)));
    }

    #[test]
    fn the_lyres_tab_moves_spots_and_washes_but_not_bars() {
        let mut show = demo();
        // The demo: « Lyres face » are spots, « Lyres contre » washes.
        let spot = show.group_members(0).next().unwrap_or(0);
        let wash = show.group_members(1).next().unwrap_or(0);
        let bar = show.kind_members(Kind::LedBar).next().unwrap_or(0);
        assert_eq!(show.elements[wash].profile, crate::fixtures::WASH);
        show.tab = Tab::MovingHeads;
        assert!(show.can_edit_on_plan(PlanItem::Fixture(spot)));
        assert!(show.can_edit_on_plan(PlanItem::Fixture(wash)));
        assert!(!show.can_edit_on_plan(PlanItem::Fixture(bar)));
        show.tab = Tab::Fixed;
        assert!(show.can_edit_on_plan(PlanItem::Fixture(bar)));
        assert!(!show.can_edit_on_plan(PlanItem::Fixture(spot)));
    }

    #[test]
    fn a_locked_element_or_group_stays_put() {
        let mut show = demo();
        show.tab = Tab::Surfaces;
        show.surfaces[0].locked = true;
        assert!(!show.can_edit_on_plan(PlanItem::Surface(0)));
        show.surfaces[0].locked = false;
        let group = show.groups.iter().position(|g| g.members.contains(&Member::Surface(0))).unwrap_or(0);
        show.groups[group].locked = true;
        assert!(show.is_locked(PlanItem::Surface(0)));
        assert!(!show.can_edit_on_plan(PlanItem::Surface(0)));
    }

    #[test]
    fn live_mode_locks_everything() {
        let mut show = demo();
        show.tab = Tab::Surfaces;
        show.mode = crate::model::Mode::Live;
        assert!(!show.can_edit_on_plan(PlanItem::Surface(0)));
    }

    #[test]
    fn live_mode_locks_the_patch_too() {
        let mut show = demo();
        show.mode = crate::model::Mode::Edit;
        assert!(show.patch_editable());
        show.mode = crate::model::Mode::Live;
        assert!(!show.patch_editable());
    }
}
