//! What may be moved on the plan, so nothing changes by accident:
//! - only in Edit mode (Live locks everything);
//! - only what the open tab is about: surfaces in the Surfaces tab, spots
//!   in Lyres, washes in Wash, bars in Barres LED, outputs in Sorties, and
//!   the members of the selected group in Groupes;
//! - never an element that is locked, or that belongs to a locked group.
//!
//! Selecting and inspecting stay possible everywhere; the inspector's own
//! fields remain usable (they are deliberate), but respect the locks.

use crate::model::{Focus, Kind, Member, Show, Tab};

/// Something placed on the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanItem {
    Surface(usize),
    Fixture(usize),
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
            (Tab::Spots | Tab::Washes | Tab::Bars, PlanItem::Fixture(i)) => self.elements.get(i).is_some_and(|e| tab_of(e.kind) == self.tab),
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

    /// What the open tab lets you move on the plan, for the toolbar hint.
    #[must_use]
    pub fn plan_scope(&self) -> &'static str {
        match self.tab {
            Tab::Surfaces => "surfaces",
            Tab::Spots => "lyres spot",
            Tab::Washes => "wash",
            Tab::Bars => "barres LED",
            Tab::Outputs => "sorties",
            Tab::Groups => "membres du groupe choisi",
            Tab::Media => "rien (glisser un média sur une surface)",
        }
    }
}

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
        Kind::Spot => Tab::Spots,
        Kind::Wash => Tab::Washes,
        Kind::LedBar => Tab::Bars,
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
    fn a_fixture_tab_moves_only_its_kind() {
        let mut show = demo();
        let spot = show.kind_members(Kind::Spot).next().unwrap_or(0);
        let wash = show.kind_members(Kind::Wash).next().unwrap_or(0);
        show.tab = Tab::Spots;
        assert!(show.can_edit_on_plan(PlanItem::Fixture(spot)));
        assert!(!show.can_edit_on_plan(PlanItem::Fixture(wash)));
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
}
