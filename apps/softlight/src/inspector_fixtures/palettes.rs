//! The palettes line at the top of the inspector's Couleur, Gobo,
//! Position and Faisceau sections: one button per palette of that pool (a
//! colour palette shows its colour), a click applies it to the selected
//! fixtures (`fixture_palettes::apply`: each its own value, only those
//! that have the pool's attributes), « + » records the selection's current
//! values as a new palette. A right click on a palette updates it with the
//! selection, renames it, moves it or deletes it.
//!
//! Drawn by `fixtures_panel` every frame while fixtures have the focus, on
//! the window's thread. The name being typed is kept in egui's memory (UI
//! state only).

use egui::{Color32, CornerRadius, Id, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixture_palettes::{self, Palette, Pool};
use crate::model::Show;
use crate::theme;
use crate::widgets::{choice_button, icon_button};

/// Side of a colour palette's square.
const SQUARE: f32 = 12.0;

/// What a click on the line asks.
enum Asked {
    /// Apply a palette (by its place in `Show::palettes`).
    Apply(usize),
    /// Record the selection as a new palette.
    Record,
    /// Record the selection into a palette.
    Update(usize),
    /// Start typing a palette's new name.
    StartRename(usize),
    /// Give a palette its typed name.
    Rename(usize, String),
    /// Move a palette before (`-1`) or after (`1`) the previous or next one
    /// of its pool.
    Move(usize, isize),
    /// Delete a palette.
    Delete(usize),
}

/// The key of the name being typed in egui's memory.
fn renaming_id() -> Id {
    Id::new("softlight-palette-renommee")
}

/// The palettes line of `pool` for the `selected` fixtures.
pub fn palette_line(ui: &mut Ui, show: &mut Show, selected: &[usize], pool: Pool) {
    // Kept as an `Option`, read back as one: egui keeps by type.
    let mut renaming = ui.data(|d| d.get_temp::<Option<(usize, String)>>(renaming_id())).flatten();
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Palettes").small().color(theme::TEXT_FAINT));
        for (i, palette) in show.palettes.iter().enumerate().filter(|(_, p)| p.pool == pool) {
            if let Some((_, text)) = renaming.as_mut().filter(|(r, _)| *r == i) {
                let edit = ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
                if edit.lost_focus() {
                    asked = Some(Asked::Rename(i, text.clone()));
                } else if !edit.has_focus() {
                    // Just opened: the name is typed at once. Asked again
                    // every frame, the field could never be left.
                    edit.request_focus();
                }
                continue;
            }
            let response = palette_button(ui, palette).on_hover_text("Clic : appliquer à la sélection · clic droit : mettre à jour, renommer, ranger, supprimer");
            if response.clicked() {
                asked = Some(Asked::Apply(i));
            }
            response.context_menu(|ui| palette_menu(ui, i, &mut asked));
        }
        if icon_button(ui, icon::PLUS, &format!("Enregistrer une palette {} avec les valeurs de la sélection", pool.label().to_lowercase()), false).clicked() {
            asked = Some(Asked::Record);
        }
    });
    if let Some(asked) = asked {
        renaming = act(show, selected, pool, asked, renaming);
    }
    ui.data_mut(|d| d.insert_temp(renaming_id(), renaming));
}

/// A palette's button: its colour square for a colour palette, its name.
fn palette_button(ui: &mut Ui, palette: &Palette) -> egui::Response {
    let response = ui.add(choice_button(false, &format!("{}{}", if palette.color.is_some() { "   " } else { "" }, palette.name)));
    if let Some(color) = palette.color {
        let at = egui::Rect::from_center_size(egui::pos2(response.rect.left() + 6.0 + SQUARE / 2.0, response.rect.center().y), Vec2::splat(SQUARE));
        ui.painter().rect_filled(at, CornerRadius::same(3), color);
        ui.painter().rect_stroke(at, CornerRadius::same(3), egui::Stroke::new(1.0, Color32::from_black_alpha(120)), egui::StrokeKind::Inside);
    }
    response.interact(Sense::click())
}

/// The right-click menu of a palette.
fn palette_menu(ui: &mut Ui, i: usize, asked: &mut Option<Asked>) {
    let items = [
        ("Mettre à jour avec la sélection", Asked::Update(i)),
        ("Renommer…", Asked::StartRename(i)),
        ("Avancer", Asked::Move(i, -1)),
        ("Reculer", Asked::Move(i, 1)),
        ("Supprimer", Asked::Delete(i)),
    ];
    for (label, what) in items {
        if ui.button(label).clicked() {
            *asked = Some(what);
            ui.close();
        }
    }
}

/// Does what was asked; returns the name being typed afterwards.
fn act(show: &mut Show, selected: &[usize], pool: Pool, asked: Asked, renaming: Option<(usize, String)>) -> Option<(usize, String)> {
    match asked {
        Asked::Apply(i) => {
            let Some(palette) = show.palettes.get(i).cloned() else { return renaming };
            for (setting, value) in fixture_palettes::apply(show, selected, &palette) {
                show.set_by_hand(setting, value);
            }
        }
        Asked::Record => {
            let name = fixture_palettes::next_name(&show.palettes, pool);
            if let Some(palette) = fixture_palettes::record(show, selected, pool, name) {
                show.palettes.push(palette);
                return Some((show.palettes.len() - 1, show.palettes.last().map_or_else(String::new, |p| p.name.clone())));
            }
        }
        Asked::Update(i) => {
            let name = show.palettes.get(i).map(|p| p.name.clone()).unwrap_or_default();
            if let Some(new) = fixture_palettes::record(show, selected, pool, name)
                && let Some(slot) = show.palettes.get_mut(i)
            {
                *slot = new;
            }
        }
        Asked::StartRename(i) => return show.palettes.get(i).map(|p| (i, p.name.clone())),
        Asked::Rename(i, name) => {
            if let (Some(palette), false) = (show.palettes.get_mut(i), name.trim().is_empty()) {
                palette.name = name.trim().chars().take(64).collect();
            }
            return None;
        }
        Asked::Move(i, step) => move_within_pool(&mut show.palettes, i, step),
        Asked::Delete(i) => {
            if i < show.palettes.len() {
                show.palettes.remove(i);
            }
            return None;
        }
    }
    renaming
}

/// Swaps a palette with the previous (`step` -1) or next (1) one of its
/// pool.
fn move_within_pool(palettes: &mut [Palette], i: usize, step: isize) {
    let Some(pool) = palettes.get(i).map(|p| p.pool) else { return };
    let mut others = palettes.iter().enumerate().filter(|(_, p)| p.pool == pool).map(|(j, _)| j);
    let neighbour = if step < 0 { others.rev().find(|j| *j < i) } else { others.find(|j| *j > i) };
    if let Some(j) = neighbour {
        palettes.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(name: &str, pool: Pool) -> Palette {
        Palette { name: name.to_owned(), pool, color: None, values: Vec::new() }
    }

    #[test]
    fn a_palette_moves_among_its_pool_only() {
        let mut palettes = vec![palette("A", Pool::Gobo), palette("Rouge", Pool::Color), palette("B", Pool::Gobo)];
        move_within_pool(&mut palettes, 2, -1);
        let names: Vec<&str> = palettes.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["B", "Rouge", "A"]);
        move_within_pool(&mut palettes, 0, -1);
        assert_eq!(palettes[0].name, "B", "already first");
    }

    /// The demonstration show, its first group selected, its colour
    /// palettes drawn frame after frame.
    struct Line {
        ctx: egui::Context,
        show: Show,
        selected: Vec<usize>,
        time: f64,
    }

    impl Line {
        fn new() -> Self {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
            show.launch_scene(0);
            show.update(10.0);
            show.select_group(0);
            let selected = show.selection_in_order();
            Self { ctx, show, selected, time: 0.0 }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            self.time += 0.03;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(340.0, 200.0));
            let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
            let (show, selected) = (&mut self.show, &self.selected);
            let mut output = self.ctx.run_ui(input, |ui| palette_line(ui, show, selected, Pool::Color));
            output.textures_delta.clear();
            output
        }

        /// A click on the first text holding `text`.
        fn click(&mut self, text: &str) {
            let output = self.frame(Vec::new());
            let at = crate::off_screen::places_in(&output, text)[0];
            self.click_at(at);
        }

        fn click_at(&mut self, at: egui::Pos2) {
            for events in crate::off_screen::click(at) {
                self.frame(events);
            }
            self.frame(Vec::new());
        }

        /// The name of the last palette.
        fn last(&self) -> &str {
            self.show.palettes.last().map_or("", |p| p.name.as_str())
        }
    }

    #[test]
    fn a_new_palette_s_name_is_typed_at_once_and_kept_with_enter_or_a_click_elsewhere() {
        for by_enter in [true, false] {
            let mut line = Line::new();
            line.click(icon::PLUS);
            let first = line.last().to_owned();
            assert!(line.ctx.text_edit_focused(), "its name can be typed at once");
            line.frame(vec![egui::Event::Text(" vive".to_owned())]);
            if by_enter {
                let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: Some(egui::Key::Enter), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
                line.frame(vec![key(true)]);
                line.frame(vec![key(false)]);
            } else {
                line.click_at(egui::Pos2::new(300.0, 180.0));
            }
            line.frame(Vec::new());
            assert_ne!(line.last(), first, "the name typed is the palette's, by Enter: {by_enter}");
            assert!(line.last().contains("vive"), "{}", line.last());
            assert!(!line.ctx.text_edit_focused(), "the keyboard is free again: the shortcuts work");
        }
    }
}
