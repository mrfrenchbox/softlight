//! The window's parts, in the mock-up's frame: top bar, list on the left
//! (one tab per kind), plan in the centre, inspector on the right, DMX
//! monitor at the bottom, status bar. Only what works is shown; other tabs
//! appear as they become real.

pub mod add_fixtures;
pub mod attributes;
pub mod dialogs;
pub mod dmx_monitor;
pub mod fixture_list;
pub mod inspector;
pub mod outputs_panel;
pub mod plan;
pub mod status_bar;
pub mod top_bar;

use std::time::{Duration, Instant};

use sl_show::{Command, FixtureId, Show};

/// How long a message stays in the status bar.
const MESSAGE_FOR: Duration = Duration::from_secs(6);

/// Tabs of the left column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Fixtures,
    Outputs,
}

/// Things the window asks the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    New,
    Open,
    Save,
    SaveAs,
    Undo,
    Redo,
    ToggleOutput,
    ToggleBlackout,
}

/// A line for the status bar: a confirmation or an error.
#[derive(Debug, Clone)]
pub struct Message {
    pub text: String,
    pub error: bool,
    at: Instant,
}

impl Message {
    #[must_use]
    pub fn info(text: impl Into<String>) -> Self {
        Self { text: text.into(), error: false, at: Instant::now() }
    }

    #[must_use]
    pub fn error(text: impl Into<String>) -> Self {
        Self { text: text.into(), error: true, at: Instant::now() }
    }

    /// Errors stay until replaced; confirmations fade after a while.
    #[must_use]
    pub fn expired(&self) -> bool {
        !self.error && self.at.elapsed() > MESSAGE_FOR
    }
}

/// What the window remembers between frames.
#[derive(Debug, Default)]
pub struct UiState {
    pub tab: Tab,
    /// Selected fixtures, in the order they were selected.
    pub selection: Vec<FixtureId>,
    /// The universe shown in the outputs inspector and the DMX monitor.
    pub universe: Option<u16>,
    pub plan: plan::PlanView,
    pub add: Option<add_fixtures::AddDialog>,
    pub message: Option<Message>,
}

impl UiState {
    /// Forgets selected fixtures that no longer exist (after an undo).
    pub fn prune_selection(&mut self, show: &Show) {
        self.selection.retain(|id| show.patch().fixture(*id).is_some());
    }

    /// Clicking a fixture: alone, or added/removed with Ctrl, added with Shift.
    pub fn click(&mut self, id: FixtureId, modifiers: egui::Modifiers) {
        let selected = self.selection.contains(&id);
        if modifiers.command {
            if selected {
                self.selection.retain(|s| *s != id);
            } else {
                self.selection.push(id);
            }
        } else if modifiers.shift {
            if !selected {
                self.selection.push(id);
            }
        } else {
            self.selection = vec![id];
        }
    }
}

/// Applies a command; a refusal becomes the status bar message.
pub fn apply(show: &mut Show, command: Command, message: &mut Option<Message>) -> bool {
    match show.apply(command) {
        Ok(()) => true,
        Err(e) => {
            *message = Some(Message::error(e.to_string()));
            false
        }
    }
}

/// A number edited by dragging or typing, given back only once the
/// gesture ends (drag released, field left): addresses and destinations
/// in between never reach the show, so no light is sent to them and one
/// edit is one undo step.
pub fn settled_number(ui: &mut egui::Ui, id: egui::Id, current: u16, range: std::ops::RangeInclusive<u16>) -> Option<u16> {
    let mut value = ui.data_mut(|d| d.get_temp::<u16>(id)).unwrap_or(current);
    let response = ui.add(egui::DragValue::new(&mut value).range(range));
    let ended = response.drag_stopped() || response.lost_focus() || (response.changed() && !response.dragged() && !response.has_focus());
    if ended {
        ui.data_mut(|d| d.remove::<u16>(id));
        return (value != current).then_some(value);
    }
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, value));
    }
    None
}

/// A heading for a group of settings.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(crate::theme::UNIT);
    ui.label(egui::RichText::new(title).strong().color(crate::theme::TEXT_MUTED));
}
