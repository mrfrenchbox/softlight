//! The review pictures' scenario (`SOFTLIGHT_APERCU_VUE`): what the window
//! shows before the screenshot, one view per name (`capture::Step`).
//! `DesignApp::frame` (`main.rs`) calls `apply_capture_step` every frame with
//! the step `Capture::update` gave; it does something once, on the window's
//! thread, a second after launch. Without `SOFTLIGHT_APERCU` the step is
//! always `Step::Nothing` and nothing here runs.

use crate::capture::Step;
use crate::model::{self, Focus, Tab, View};
use crate::{outputs, panels, patch_bridge, surfaces, warp};

impl crate::DesignApp {
    /// Applies the screenshot scenario: the verse scene playing, one view.
    pub(crate) fn apply_capture_step(&mut self, step: Step) {
        let Step::Script { help, palette, focus } = step else {
            return;
        };
        self.show.launch_scene(1);
        self.palette.help_open = help;
        self.palette.open = palette;
        match focus {
            Some("output") => self.capture_output(),
            Some("warp") => self.capture_warp(),
            Some("interfaces") => self.show.view = View::Outputs,
            Some("patch") => self.capture_patch(),
            Some("inspecteur") => self.capture_inspector(),
            Some("plateau") => self.capture_stage(),
            Some("fit") => self.capture_fit(),
            Some("performances") => {
                self.perf_view.open = true;
                self.capture_selection(None);
            }
            other => self.capture_selection(other),
        }
    }

    /// The views that only select something and open its tab.
    fn capture_selection(&mut self, focus: Option<&str>) {
        let show = &mut self.show;
        let (focus, tab) = match focus {
            Some("surface") => (Focus::Surface(1), Tab::Surfaces),
            Some("media") => (show.find_media("Plasma").map_or(Focus::Fixtures, Focus::Media), Tab::Media),
            Some("look") => (Focus::Output(0), Tab::Outputs),
            Some("group") => (show.groups.iter().position(|g| g.kind.is_none()).map_or(Focus::Fixtures, Focus::Group), Tab::Groups),
            Some("lyres") => {
                // Spots and washes selected together: a mixed selection.
                show.selection = show.kind_members(model::Kind::MovingHead).collect();
                (Focus::Fixtures, Tab::MovingHeads)
            }
            // « Lyres face », the spots, or else « Lyres contre », the washes.
            other => {
                show.select_group(if other == Some("spots") { 0 } else { 1 });
                (show.focus, Tab::MovingHeads)
            }
        };
        show.focus = focus;
        show.tab = tab;
    }

    /// The "output" view: the second output with its grid and a soft edge.
    fn capture_output(&mut self) {
        if let Some(output) = self.show.outputs.get_mut(1) {
            output.settings.pattern = outputs::Pattern::Grid;
            output.settings.edges.right.width = 0.15;
        }
        self.show.focus = Focus::Output(1);
        self.show.tab = Tab::Outputs;
    }

    /// The "fit" view: the central screen shows its fractal whole, with bars.
    fn capture_fit(&mut self) {
        if let Some(screen) = self.show.surfaces.get_mut(0) {
            screen.frame.fit = surfaces::Fit::Contain;
        }
        self.show.focus = Focus::Surface(0);
        self.show.tab = Tab::Surfaces;
    }

    /// The "warp" view: the wall bent by a fine 3 × 3 grid, feathered.
    fn capture_warp(&mut self) {
        if let Some(wall) = self.show.surfaces.get_mut(1) {
            wall.warp = Some(warp::WarpGrid::new(3, 3));
            let bulge = wall.local_to_stage(egui::Pos2::new(1.0 / 3.0, 2.0 / 3.0)) + egui::vec2(-0.35, 0.25);
            wall.set_warp_point(9, bulge);
            wall.feather = 0.04;
        }
        self.show.focus = Focus::Surface(1);
        self.show.tab = Tab::Surfaces;
    }

    /// The "plateau" view: the demo on a 60 × 40 m stage, grown around
    /// « axe + nez de scène », framed by « Tout voir », with the inspector's
    /// « Plateau » section (nothing selected).
    fn capture_stage(&mut self) {
        if let Err(e) = self.show.resize_stage(model::Stage::new(60.0, 40.0), model::Anchor::default()) {
            crate::error_report::note(format!("aperçu : {e}"));
        }
        self.show.selection.clear();
        self.show.focus = Focus::Fixtures;
        self.show.tab = Tab::Surfaces;
        self.canvas.show_all();
    }

    /// The "patch" view: two real moving heads (in Lyres) and a LED bar (in
    /// Fixes), lit by the demo's scene, with the DMX monitor open.
    fn capture_patch(&mut self) {
        let fixture = |id: u32, ty: usize, channel: u16| sl_show::Fixture {
            id: sl_show::FixtureId(id),
            name: format!("Test {id}"),
            fixture_type: ty,
            mode: 0,
            address: Some(sl_show::Address { universe: 1, channel }),
            position: sl_show::Position::default(),
        };
        let heads = vec![fixture(301, sl_show::builtin::MOVING_HEAD, 1), fixture(302, sl_show::builtin::MOVING_HEAD, 12)];
        let group = |name: &str| patch_bridge::GroupChoice::New(name.to_owned());
        if let Err(e) = patch_bridge::add(&mut self.show, &mut self.patch, heads, model::Kind::MovingHead, &group("Lyres test")) {
            crate::error_report::note(format!("aperçu : {e}"));
        }
        if let Err(e) = patch_bridge::add(&mut self.show, &mut self.patch, vec![fixture(401, sl_show::builtin::RGBW, 30)], model::Kind::LedBar, &group("Barre test")) {
            crate::error_report::note(format!("aperçu : {e}"));
        }
        self.show.view = View::Patch;
        self.panels.current = panels::BottomPanel::DmxMonitor;
    }

    /// The "inspecteur" view: the "patch" view's fixtures, then its two
    /// Lyre basique and the demo's first wash (« hors patch ») selected
    /// together on the plan: model chips, rows with counts, the colour
    /// line and « Autres canaux ».
    fn capture_inspector(&mut self) {
        self.capture_patch();
        let heads = self.show.elements.iter().enumerate().filter(|(_, e)| matches!(e.fixture, Some(301 | 302))).map(|(i, _)| i);
        let first_wash = self.show.group_members(1).next();
        self.show.selection = heads.chain(first_wash).collect();
        self.show.focus = Focus::Fixtures;
        self.show.tab = Tab::MovingHeads;
        self.show.view = View::Canvas;
    }
}
