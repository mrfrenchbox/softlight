//! The inspector, on the right. In the "Projecteurs" tab: the selection's
//! name and address, then every attribute it has, grouped by family, each
//! with a slider acting on all selected fixtures at once and a button to
//! return it to its resting value. In the "Sorties" tab: where the chosen
//! universe is sent.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Attribute, Command, Fixture, FixtureId, Show};

use super::attributes::{FAMILIES, describe};
use super::{Tab, UiState};
use crate::discovery::Node;
use crate::session::Session;
use crate::theme;

const LABEL_WIDTH: f32 = 120.0;
/// Room for a slider's value box, its reset button and the gaps.
const VALUE_AND_RESET: f32 = 135.0;

/// A setting's name, left-aligned in a fixed-width column.
fn row_label(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(LABEL_WIDTH, theme::ROW_HEIGHT), layout, |ui| {
        ui.set_min_width(LABEL_WIDTH);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

pub fn inspector(ui: &mut Ui, session: &mut Session, state: &mut UiState, nodes: &[Node]) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match state.tab {
        Tab::Outputs => super::outputs_panel::universe_inspector(ui, session, state, nodes),
        Tab::Fixtures => fixtures(ui, session, state),
    });
}

fn fixtures(ui: &mut Ui, session: &mut Session, state: &mut UiState) {
    let selected: Vec<Fixture> = state.selection.iter().filter_map(|id| session.show.patch().fixture(*id).cloned()).collect();
    let Some(first) = selected.first() else {
        ui.label(RichText::new("Sélectionne un ou plusieurs projecteurs (liste ou plan) pour les régler ici.").color(theme::TEXT_FAINT));
        return;
    };
    if selected.len() == 1 {
        one_fixture(ui, session, state, first);
    } else {
        ui.heading(format!("{} projecteurs", selected.len()));
        address_in_sequence(ui, session, state, &selected);
    }
    attributes(ui, session, state, &selected);
}

fn one_fixture(ui: &mut Ui, session: &mut Session, state: &mut UiState, fixture: &Fixture) {
    let patch = session.show.patch();
    let kind = patch.types.get(fixture.fixture_type).map_or_else(String::new, |t| {
        let mode = t.modes.get(fixture.mode).map_or_else(String::new, |m| format!(" · {} ({} canaux)", m.name, m.footprint()));
        format!("{} {}{mode}", t.manufacturer, t.name)
    });
    ui.heading(format!("Projecteur {}", fixture.id.0));
    ui.label(RichText::new(kind).color(theme::TEXT_MUTED));
    ui.horizontal(|ui| {
        row_label(ui, "Nom");
        let mut name = fixture.name.clone();
        if ui.text_edit_singleline(&mut name).changed() {
            super::apply(&mut session.show, Command::Rename(fixture.id, name), &mut state.message);
        }
    });
    ui.horizontal(|ui| {
        row_label(ui, "Adresse");
        match fixture.address {
            Some(address) => {
                let id = ui.id().with(("adresse", fixture.id));
                let universe = super::settled_number(ui, id.with("univers"), address.universe, 1..=u16::MAX);
                let channel = super::settled_number(ui, id.with("canal"), address.channel, 1..=sl_dmx::DMX_SLOT_COUNT);
                let moved = match (universe, channel) {
                    (None, None) => None,
                    (u, c) => Some(Address { universe: u.unwrap_or(address.universe), channel: c.unwrap_or(address.channel) }),
                };
                if let Some(moved) = moved {
                    super::apply(&mut session.show, Command::SetAddress(fixture.id, Some(moved)), &mut state.message);
                }
                if ui.button("Dépatcher").on_hover_text("Garder le projecteur sans adresse DMX").clicked() {
                    super::apply(&mut session.show, Command::SetAddress(fixture.id, None), &mut state.message);
                }
            }
            None => {
                ui.label(RichText::new("non patché").color(theme::TEXT_MUTED));
                if ui.button("Patcher").on_hover_text("À la première adresse libre de l'univers 1").clicked() {
                    patch_first_free(session, state, fixture);
                }
            }
        }
    });
}

fn patch_first_free(session: &mut Session, state: &mut UiState, fixture: &Fixture) {
    let footprint = session.show.patch().mode_of(fixture).map_or(1, sl_show::Mode::footprint);
    match session.show.patch().first_free(1, footprint) {
        Some(address) => {
            super::apply(&mut session.show, Command::SetAddress(fixture.id, Some(address)), &mut state.message);
        }
        None => state.message = Some(super::Message::error("plus de place dans l'univers 1 : choisis l'adresse à la main")),
    }
}

/// Addresses the selection one after the other from a start address.
fn address_in_sequence(ui: &mut Ui, session: &mut Session, state: &mut UiState, selected: &[Fixture]) {
    let id = ui.id().with("adresser à la suite");
    let mut start = ui.data_mut(|d| *d.get_temp_mut_or(id, Address { universe: 1, channel: 1 }));
    ui.horizontal(|ui| {
        ui.label("Adresser à la suite depuis");
        ui.add(egui::DragValue::new(&mut start.universe).range(1..=u16::MAX));
        ui.add(egui::DragValue::new(&mut start.channel).range(1..=sl_dmx::DMX_SLOT_COUNT));
        if ui.button("Appliquer").on_hover_text("Dans l'ordre de sélection ; univers suivant quand l'un est plein").clicked() {
            let commands = sequence(&session.show, selected, start).into_iter().map(|(id, a)| Command::SetAddress(id, Some(a))).collect();
            // Unpatch first so fixtures can swap places among themselves.
            let unpatch = selected.iter().map(|f| Command::SetAddress(f.id, None)).collect();
            super::apply(&mut session.show, Command::Batch(vec![Command::Batch(unpatch), Command::Batch(commands)]), &mut state.message);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, start));
}

/// Consecutive addresses for `fixtures`, moving to the next universe when
/// one does not fit.
fn sequence(show: &Show, fixtures: &[Fixture], start: Address) -> Vec<(FixtureId, Address)> {
    let mut next = start;
    fixtures
        .iter()
        .map(|f| {
            let footprint = show.patch().mode_of(f).map_or(1, sl_show::Mode::footprint);
            if u32::from(next.channel) + u32::from(footprint) - 1 > u32::from(sl_dmx::DMX_SLOT_COUNT) {
                next = Address { universe: next.universe.saturating_add(1), channel: 1 };
            }
            let here = next;
            next.channel = next.channel.saturating_add(footprint);
            (f.id, here)
        })
        .collect()
}

/// Every attribute of the selection, by family.
fn attributes(ui: &mut Ui, session: &mut Session, state: &mut UiState, selected: &[Fixture]) {
    let mut found: Vec<Attribute> = Vec::new();
    for fixture in selected {
        let Ok(mode) = session.show.patch().mode_of(fixture) else { continue };
        for channel in &mode.channels {
            if !found.contains(&channel.attribute) {
                found.push(channel.attribute.clone());
            }
        }
    }
    if found.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        super::section(ui, "Valeurs");
        if ui.small_button(format!("{} Tout relâcher", icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("Revenir aux valeurs de repos de chaque projecteur").clicked() {
            let all = selected.iter().flat_map(|f| found.iter().map(|a| Command::SetValue { fixture: f.id, attribute: a.clone(), value: None })).collect();
            super::apply(&mut session.show, Command::Batch(all), &mut state.message);
        }
    });
    for (family, title) in FAMILIES.iter().enumerate() {
        let here: Vec<&Attribute> = found.iter().filter(|a| describe(a).0 == family).collect();
        if here.is_empty() {
            continue;
        }
        super::section(ui, title);
        for attribute in here {
            attribute_row(ui, session, state, selected, attribute);
        }
    }
}

fn attribute_row(ui: &mut Ui, session: &mut Session, state: &mut UiState, selected: &[Fixture], attribute: &Attribute) {
    let show = &session.show;
    let having: Vec<FixtureId> = selected.iter().filter(|f| show.patch().mode_of(f).is_ok_and(|m| m.channel(attribute).is_some())).map(|f| f.id).collect();
    let Some(&first) = having.first() else { return };
    let set = show.values().get(first, attribute);
    let rest = show.patch().fixture(first).and_then(|f| show.patch().mode_of(f).ok()).and_then(|m| m.channel(attribute)).map_or(0.0, |c| c.home.unit());
    let mut value = set.unwrap_or(rest);
    let row_width = ui.available_width();
    ui.horizontal(|ui| {
        let (_, name) = describe(attribute);
        let label = if set.is_some() { RichText::new(name).color(theme::ACCENT) } else { RichText::new(name) };
        row_label(ui, label).on_hover_text(if set.is_some() { "Réglé" } else { "Valeur de repos" });
        // From the row's width at its start, never from what is left after
        // the slider: that would make the panel widen frame after frame.
        ui.spacing_mut().slider_width = (row_width - LABEL_WIDTH - VALUE_AND_RESET).max(60.0);
        let slider = egui::Slider::new(&mut value, 0.0..=1.0).custom_formatter(|v, _| format!("{:.1} %", v * 100.0)).custom_parser(|t| t.trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok().map(|v| v / 100.0));
        if ui.add(slider).changed() {
            let commands = having.iter().map(|id| Command::SetValue { fixture: *id, attribute: attribute.clone(), value: Some(value) }).collect();
            super::apply(&mut session.show, Command::Batch(commands), &mut state.message);
        }
        if ui.add_enabled(set.is_some(), egui::Button::new(icon::ARROW_COUNTER_CLOCKWISE).small()).on_hover_text("Revenir à la valeur de repos").clicked() {
            let commands = having.iter().map(|id| Command::SetValue { fixture: *id, attribute: attribute.clone(), value: None }).collect();
            super::apply(&mut session.show, Command::Batch(commands), &mut state.message);
        }
    });
}
