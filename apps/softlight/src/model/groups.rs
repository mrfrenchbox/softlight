//! Groups and the selection of the canvas show: a group's fixtures and
//! surfaces in the group's order, the area its surfaces cover (for a
//! picture spread over them), the fixtures of a kind, and the selection
//! the inspector edits, in group order when a group was picked: one for the
//! plan, the lists and the Patch view.
//!
//! Read every frame by the drawing and the inspector; `select_group`,
//! `click_fixtures` and `select_unless_selected` are called on the user's
//! actions in the panels.

use super::*;

impl Show {
    /// Fixtures of a group, in the group's order.
    pub fn group_members(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups.get(group).into_iter().flat_map(|g| g.members.iter()).filter_map(|m| match m {
            Member::Fixture(i) => Some(*i),
            Member::Surface(_) => None,
        })
    }

    /// Surfaces of a group, in the group's order.
    pub fn group_surfaces(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups.get(group).into_iter().flat_map(|g| g.members.iter()).filter_map(|m| match m {
            Member::Surface(i) => Some(*i),
            Member::Fixture(_) => None,
        })
    }

    /// Area covered by a group's surfaces, for a picture spread over them.
    #[must_use]
    pub fn group_bounds(&self, group: usize) -> Option<egui::Rect> {
        let points: Vec<Pos2> = self.group_surfaces(group).filter_map(|s| self.surfaces.get(s)).flat_map(|s| s.shape.outline()).collect();
        (!points.is_empty()).then(|| egui::Rect::from_points(&points))
    }

    /// Area a surface's picture is stretched over: the group's when the
    /// picture is spread, otherwise the surface's own bounds.
    #[must_use]
    pub fn picture_bounds(&self, surface: usize) -> egui::Rect {
        let own = || self.surfaces.get(surface).map_or(egui::Rect::NOTHING, |s| egui::Rect::from_points(&s.shape.outline()));
        self.output.index(Setting::SurfaceSpan(surface)).and_then(|g| self.group_bounds(g)).unwrap_or_else(own)
    }

    /// Real width per height of what a surface's picture covers: the group's
    /// area when the picture is spread, otherwise the surface itself.
    #[must_use]
    pub fn surface_aspect(&self, surface: usize) -> f32 {
        if self.output.index(Setting::SurfaceSpan(surface)).is_some() {
            let bounds = self.picture_bounds(surface);
            return (bounds.width() / bounds.height().max(1e-3)).max(1e-3);
        }
        self.surfaces.get(surface).map_or(1.0, Surface::physical_aspect)
    }

    /// Canvas fixtures of a kind, by index into `elements`.
    pub fn kind_members(&self, kind: Kind) -> impl Iterator<Item = usize> + '_ {
        self.elements
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.kind == kind)
            .map(|(i, _)| i)
    }

    /// Selects a group's fixtures (its surfaces aside) for the inspector.
    pub fn select_group(&mut self, group: usize) {
        self.selection = self.group_members(group).collect();
        self.focus = Focus::Fixtures;
    }

    /// Whether fixture `index` is selected, as the plan, the lists and the
    /// Patch view show it: the inspector is about it.
    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.focus == Focus::Fixtures && self.selection.contains(&index)
    }

    /// A click on fixtures that go together: one, or all those driving the
    /// same fixture of the patch. They are selected alone; when `adding`
    /// (Shift or Ctrl held), they join the selection, or leave it.
    pub fn click_fixtures(&mut self, fixtures: &[usize], adding: bool) {
        let leaving = adding && fixtures.iter().any(|i| self.is_selected(*i));
        if !adding || self.focus != Focus::Fixtures {
            self.selection.clear();
        }
        if leaving {
            self.selection.retain(|i| !fixtures.contains(i));
        } else {
            self.selection.extend(fixtures);
        }
        self.focus = Focus::Fixtures;
    }

    /// What a right press, a drag or « Localiser » on fixtures leaves
    /// selected: them alone, unless they already are (it is then about the
    /// whole selection).
    pub fn select_unless_selected(&mut self, fixtures: &[usize]) {
        if !fixtures.iter().any(|i| self.is_selected(*i)) {
            self.click_fixtures(fixtures, false);
        }
    }

    /// The fixtures selected, in group order when a group was picked.
    #[must_use]
    pub fn selection_in_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = Vec::with_capacity(self.selection.len());
        let in_groups = (0..self.groups.len()).flat_map(|g| self.group_members(g).collect::<Vec<_>>());
        for i in in_groups.chain(self.selection.iter().copied()) {
            if self.selection.contains(&i) && !order.contains(&i) {
                order.push(i);
            }
        }
        order
    }
}
