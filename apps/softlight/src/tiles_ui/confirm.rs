//! « Tous les projecteurs ? »: with nothing selected a click plays on
//! every fixture, so beams at the audience, more than half intensity and
//! strobes are asked first (`tiles::needs_confirmation`). One click on
//! « Oui, tous » plays the tile; « Annuler », Escape or a click beside the
//! question drops it. The same modal as the deletion question
//! (`fixture_delete/ask.rs`); Enter does not answer it, so a key held for
//! something else can never strobe the room. While it is on screen
//! (`asking`) the window runs no shortcut, palette entry nor action.
//!
//! `ask` is called on the click, `serve` every frame the Palettes panel is
//! drawn, on the window's thread. The tile waiting is kept in egui's
//! memory (UI state only).

use egui::{Id, Key, RichText};
use egui_phosphor::regular as icon;

use crate::theme;
use crate::tiles::Tile;

/// The question's width, in points.
const WIDTH: f32 = 380.0;

/// Where the tile waiting for its answer is kept.
fn pending_id() -> Id {
    Id::new("softlight-palettes-tous")
}

/// Asks before playing `tile` on every fixture (`count` of them).
pub fn ask(ctx: &egui::Context, tile: Tile, count: usize) {
    ctx.data_mut(|d| d.insert_temp(pending_id(), (tile, count)));
}

/// Whether the question is on screen.
#[must_use]
pub fn asking(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<(Tile, usize)>(pending_id()).is_some())
}

/// Shows the question while a tile waits; the tile when « Oui, tous » was
/// clicked this frame.
pub fn serve(ctx: &egui::Context) -> Option<Tile> {
    let (tile, count) = ctx.data_mut(|d| d.get_temp::<(Tile, usize)>(pending_id()))?;
    let mut yes = false;
    let mut no = false;
    let modal = egui::Modal::new(Id::new("softlight-palettes-tous-question")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.heading(format!("« {} » sur tous les projecteurs ?", tile.label));
        ui.add_space(theme::UNIT * 0.5);
        ui.label(RichText::new(format!("Rien n'est sélectionné : le clic joue sur les {count} projecteur(s) du show qui savent le faire. Ctrl+Z le défait.")).color(theme::TEXT_MUTED));
        ui.add_space(theme::UNIT * 0.5);
        ui.horizontal(|ui| {
            let all = egui::Button::new(RichText::new(format!("{}  Oui, tous", icon::WARNING)).color(theme::BG_CANVAS)).fill(theme::DANGER);
            yes = ui.add(all).clicked();
            no = ui.add(egui::Button::new("Annuler").shortcut_text("Échap")).clicked();
        });
    });
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    if yes || no || escape || modal.should_close() {
        ctx.data_mut(|d| d.remove::<(Tile, usize)>(pending_id()));
    }
    (yes && !escape).then_some(tile)
}
