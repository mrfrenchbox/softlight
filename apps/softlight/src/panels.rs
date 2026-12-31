//! Bottom panel, MadMapper-style: a menu chooses what it shows — scenes,
//! cues and timelines; the big timelines (`timelines_ui.rs`); the Palettes panel (tiles to play, `tiles_ui.rs`);
//! the control list (MIDI assignments, `midi_list.rs`);
//! the DMX monitor; the show's notes (`Show::notes`, saved with it); and
//! the editors that come later.
//!
//! `bottom_panel` is drawn by `DesignApp::side_panels` (`main.rs`) every
//! frame, on the window's thread. The DMX monitor draws 512 cells each
//! frame it is shown, from the frames `DesignApp::send_dmx` computed at
//! the end of the frame before.

use egui::{CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::Show;
use crate::theme;
use crate::widgets::{choice_button, empty_state};

/// Columns of the DMX monitor grid (512 = 32 × 16).
const DMX_COLUMNS: usize = 32;
/// Size of one DMX cell.
const DMX_CELL: f32 = 18.0;

/// What the bottom panel can show, chosen in its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottomPanel {
    /// Scene and cue lists, and the timeline of the one chosen
    /// (`scenes_ui`).
    Scenes,
    /// The big timelines, one per song (`timelines_ui`).
    Timelines,
    /// Tiles to play: colours, gobos, beam, positions and movements of
    /// the group, intensity (`tiles_ui`).
    Palettes,
    /// Every MIDI assignment, each removable.
    ControlList,
    /// Not written yet: the Médias tab of the sidebar meanwhile.
    Library,
    /// Not written yet: a code editor for materials.
    CodeEditor,
    /// Fixture types and packs: made, corrected, tried (`fixture_editor`).
    FixtureEditor,
    /// The levels of one universe as they go out, channel by channel.
    DmxMonitor,
    /// The show's notes (`Show::notes`).
    Notes,
}

impl BottomPanel {
    /// Every panel, in the menu's order.
    pub const ALL: [Self; 9] = [
        Self::Scenes,
        Self::Timelines,
        Self::Palettes,
        Self::ControlList,
        Self::Library,
        Self::CodeEditor,
        Self::FixtureEditor,
        Self::DmxMonitor,
        Self::Notes,
    ];

    /// The panel's name in the menu.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Scenes => "Scènes · Cues · Timelines",
            Self::Timelines => "Grandes timelines",
            Self::Palettes => "Palettes",
            Self::ControlList => "Liste de contrôle",
            Self::Library => "Bibliothèque",
            Self::CodeEditor => "Éditeur de matériaux (code)",
            Self::FixtureEditor => "Éditeur de projecteurs",
            Self::DmxMonitor => "Moniteur DMX",
            Self::Notes => "Notes",
        }
    }

    /// The panel's icon in the menu.
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Scenes => icon::GRID_FOUR,
            Self::Timelines => icon::CHART_LINE_UP,
            Self::Palettes => icon::SWATCHES,
            Self::ControlList => icon::KEYBOARD,
            Self::Library => icon::BOOK_OPEN,
            Self::CodeEditor => icon::CODE,
            Self::FixtureEditor => icon::LIGHTNING,
            Self::DmxMonitor => icon::DOTS_NINE,
            Self::Notes => icon::NOTE_PENCIL,
        }
    }
}

/// What the bottom panel shows. The notes are not here: they belong to the
/// show (`Show::notes`), saved with it.
#[derive(Debug)]
pub struct PanelState {
    /// The panel shown.
    pub current: BottomPanel,
    /// The universe the DMX monitor shows (numbered from 1); moved to the
    /// first universe computed when it is not one of them.
    universe: u16,
    /// The big timelines' panel.
    pub timelines: crate::timelines_ui::TimelinesPanel,
    /// The fixture editor and the library.
    pub fixtures: crate::fixture_editor::FixtureEditor,
}

impl Default for PanelState {
    fn default() -> Self {
        Self { current: BottomPanel::Scenes, universe: 1, timelines: crate::timelines_ui::TimelinesPanel::default(), fixtures: crate::fixture_editor::FixtureEditor::default() }
    }
}

/// The panel chooser, drawn at the top of the bottom panel.
pub fn chooser(ui: &mut Ui, state: &mut PanelState) {
    let current = state.current;
    ui.menu_button(
        RichText::new(format!(
            "{}  {}  {}",
            current.icon(),
            current.label(),
            icon::CARET_DOWN
        ))
        .strong(),
        |ui| {
            for panel in BottomPanel::ALL {
                if ui
                    .add(egui::Button::selectable(
                        panel == current,
                        format!("{}   {}", panel.icon(), panel.label()),
                    ))
                    .clicked()
                {
                    state.current = panel;
                    ui.close();
                }
            }
        },
    );
}

/// The bottom panel: its menu, then the panel chosen.
/// `frames`: what is computed for the DMX output right now (at the end of
/// the previous frame, by `DesignApp::send_dmx`). `around`: what the
/// fixture editor needs besides.
pub fn bottom_panel(ui: &mut Ui, show: &mut Show, state: &mut PanelState, frames: &sl_engine::Frames, around: &mut crate::fixture_editor::Around<'_>) {
    chooser(ui, state);
    if state.current != BottomPanel::FixtureEditor {
        // The channels are only tried while their faders are in sight.
        show.channel_test = None;
    }
    ui.separator();
    match state.current {
        BottomPanel::Scenes => crate::scenes_ui::bottom_panel(ui, show),
        BottomPanel::Timelines => crate::timelines_ui::panel(ui, show, &mut state.timelines),
        BottomPanel::Palettes => crate::tiles_ui::palettes_panel(ui, show),
        BottomPanel::ControlList => crate::midi_list::control_list(ui, show),
        BottomPanel::DmxMonitor => dmx_monitor(ui, show, state, frames),
        BottomPanel::Notes => {
            ui.add(
                egui::TextEdit::multiline(&mut show.notes)
                    .hint_text("Notes du show : conduite, contacts, réglages de la salle…")
                    .desired_width(f32::INFINITY)
                    .desired_rows(8),
            );
        }
        BottomPanel::Library => {
            empty_state(
                ui,
                icon::BOOK_OPEN,
                "Bibliothèque",
                "En grand format ici plus tard ; en attendant, onglet Médias à gauche.",
            );
        }
        BottomPanel::CodeEditor => {
            empty_state(
                ui,
                icon::CODE,
                "Éditeur de matériaux",
                "Écrire ses propres matériaux en GLSL, compatible ISF : prévu (voir docs/creer-des-effets.md).",
            );
        }
        BottomPanel::FixtureEditor => crate::fixture_editor::panel(ui, show, &mut state.fixtures, around),
    }
}

/// The 512 levels of `universe` as they go out: the patch's frames, with
/// the blackout applied the way the output applies it (intensities at
/// zero, positions kept).
fn universe_values(frames: &sl_engine::Frames, universe: u16, blackout: bool) -> Vec<u8> {
    let Some(frame) = frames.universe(universe) else { return vec![0; 512] };
    let mut levels = frame.levels.clone();
    if blackout {
        frame.blacked_out_into(&mut levels);
    }
    (1..=sl_dmx::DMX_SLOT_COUNT).map(|c| levels.get(c).unwrap_or(0)).collect()
}

/// The DMX monitor: a button per universe computed, then one cell per
/// channel of the chosen one, brighter for a higher level.
fn dmx_monitor(ui: &mut Ui, show: &mut Show, state: &mut PanelState, frames: &sl_engine::Frames) {
    let universes: Vec<u16> = frames.universes.iter().map(|u| u.universe).collect();
    if !universes.contains(&state.universe)
        && let Some(first) = universes.first()
    {
        state.universe = *first;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Univers").color(theme::TEXT_MUTED));
        for u in &universes {
            if ui.add(choice_button(state.universe == *u, &format!("U{u}"))).clicked() {
                state.universe = *u;
            }
        }
        let hint = if universes.is_empty() { "· aucun projecteur patché (vue Patch)" } else { "· ce qui sort réellement, canal par canal, master et noir compris" };
        ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT));
    });
    let values = universe_values(frames, state.universe, show.blackout);
    egui::Grid::new("dmx")
        .spacing(Vec2::splat(2.0))
        .show(ui, |ui| {
            for (channel, value) in values.iter().enumerate() {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(DMX_CELL), Sense::hover());
                let fill = if *value == 0 {
                    theme::BG_CARD
                } else {
                    theme::dim(theme::ACCENT, f32::from(*value) / 255.0 * 0.85 + 0.15)
                };
                ui.painter().rect_filled(rect, CornerRadius::same(2), fill);
                response.on_hover_text(format!("Canal {} = {value}", channel + 1));
                if (channel + 1) % DMX_COLUMNS == 0 {
                    ui.end_row();
                }
            }
        });
    let used = values.iter().filter(|v| **v > 0).count();
    ui.label(
        RichText::new(format!(
            "{used} canal(aux) actifs sur 512 · univers U{}",
            state.universe
        ))
        .small()
        .color(theme::TEXT_FAINT),
    );
}
