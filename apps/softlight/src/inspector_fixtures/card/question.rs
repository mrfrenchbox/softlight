//! The card's question: a mode or an address that does not fit where it
//! was asked, what is in the way, and « Le mettre en 1.052 » or « Ne rien
//! changer ». Kept in egui's memory while it waits; gone once the
//! selection or the patch is no longer what it was asked of.
//!
//! Drawn by `card` every frame while it waits, on the window's thread.

use egui::{Id, RichText, Stroke, Ui};
use egui_phosphor::regular as icon;
use sl_show::FixtureId;

use crate::fixture_change::{Refusal, Wanted, place_text};
use crate::theme;

/// A change that waits for an answer.
#[derive(Debug, Clone)]
pub struct Question {
    /// The change asked, and why it was not made.
    wanted: Wanted,
    refusal: Refusal,
    /// The selection it was asked of, and the patch's revision.
    of: (Vec<FixtureId>, u64),
}

/// Where the question waits in egui's memory.
fn place() -> Id {
    Id::new("fiche-question")
}

impl Question {
    /// Keeps the question of a change refused, until it is answered.
    pub fn keep(ui: &Ui, patch: &sl_show::Show, selected: Vec<FixtureId>, wanted: Wanted, refusal: Refusal) {
        let question = Self { wanted, refusal, of: (selected, patch.revision()) };
        ui.data_mut(|d| d.insert_temp(place(), question));
    }

    /// No question waits any more.
    pub fn forget(ui: &Ui) {
        ui.data_mut(|d| d.remove::<Self>(place()));
    }

    /// The question that waits, about these fixtures as the patch is.
    pub fn waiting(ui: &Ui, patch: &sl_show::Show, selected: &[FixtureId]) -> Option<Self> {
        let question = ui.data(|d| d.get_temp::<Self>(place()))?;
        if question.of.0 == selected && question.of.1 == patch.revision() {
            return Some(question);
        }
        Self::forget(ui);
        None
    }

    /// The mode it asks for these fixtures, if it is about their mode.
    pub fn mode_of(&self, fixtures: &[FixtureId]) -> Option<usize> {
        self.wanted.mode.filter(|_| self.wanted.fixtures == fixtures)
    }

    /// The same change at the first free place.
    pub fn instead(&self) -> Option<Wanted> {
        self.refusal.instead.clone()
    }

    /// Draws it. `Some(true)`: at the first free place; `Some(false)`:
    /// nothing changes; `None` while it waits.
    pub fn ask(&self, ui: &mut Ui) -> Option<bool> {
        let mut answer = None;
        egui::Frame::new().stroke(Stroke::new(1.0, theme::WARN)).corner_radius(theme::RADIUS).inner_margin(theme::UNIT).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{}  {}", icon::WARNING, self.refusal.why)).color(theme::TEXT));
            ui.horizontal_wrapped(|ui| {
                if let Some(start) = self.refusal.instead.as_ref().and_then(|w| w.start) {
                    let text = if self.wanted.fixtures.len() == 1 { format!("Le mettre en {}", place_text(start)) } else { format!("Les mettre à partir de {}", place_text(start)) };
                    let yes = egui::Button::new(RichText::new(text).color(theme::BG_CANVAS)).fill(theme::ACCENT);
                    if ui.add(yes).clicked() {
                        answer = Some(true);
                    }
                }
                if ui.button("Ne rien changer").clicked() {
                    answer = Some(false);
                }
            });
        });
        answer
    }
}
