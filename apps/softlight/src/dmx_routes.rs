//! The DMX output section of the "Interfaces" view: its state, the network
//! card it goes through, and for every universe of the patch where it is
//! sent (a node found, Art-Net broadcast, an IP typed by hand, sACN).
//! Destinations are part of the show and undoable with the patch.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_dmx::artnet::PortAddress;
use sl_dmx::sacn::SacnUniverse;
use sl_engine::{Route, Target};
use sl_show::{Command, OutputSettings};

use crate::discovery::{Card, Node};
use crate::dmx_output::Status;
use crate::theme;

/// Universes the patch uses, and those that already have a destination.
#[must_use]
pub fn universes(patch: &sl_show::Show) -> BTreeSet<u16> {
    let patched = patch.patch().fixtures.iter().filter_map(|f| f.address.map(|a| a.universe));
    patched.chain(patch.outputs().routes.iter().map(|r| r.universe)).collect()
}

/// "Art-Net → 2.0.0.10, univers 0", "sACN 1 (multicast)"…
#[must_use]
pub fn describe(target: &Target) -> String {
    match *target {
        Target::ArtNet { node, port } if node == Ipv4Addr::BROADCAST => format!("Art-Net en diffusion, univers {}", port.value()),
        Target::ArtNet { node, port } => format!("Art-Net → {node}, univers {}", port.value()),
        Target::Sacn { universe, unicast: None } => format!("sACN {} (multicast)", universe.value()),
        Target::Sacn { universe, unicast: Some(ip) } => format!("sACN {} → {ip}", universe.value()),
    }
}

/// softlight's universe n usually goes to Art-Net universe n − 1 (Art-Net
/// counts from 0).
fn art_net_port(universe: u16) -> Option<PortAddress> {
    PortAddress::new(universe.saturating_sub(1)).ok()
}

/// The section. Returns whether the output button was clicked.
pub fn dmx_section(ui: &mut Ui, patch: &mut sl_show::Show, status: &Status, nodes: &[Node], cards: &[Card]) -> bool {
    let toggled = state_line(ui, status);
    card_choice(ui, patch, cards);
    let used = universes(patch);
    if used.is_empty() {
        ui.label(RichText::new("Aucun univers : ajoute des projecteurs dans la vue Patch.").small().color(theme::TEXT_FAINT));
    }
    for universe in used {
        universe_block(ui, patch, universe, nodes);
    }
    toggled
}

fn state_line(ui: &mut Ui, status: &Status) -> bool {
    let (text, color) = match status {
        Status::Off => ("Arrêtée : rien n'est envoyé".to_owned(), theme::TEXT_MUTED),
        Status::Running { frames_per_second, errors, late } => (format!("Envoyée : {frames_per_second} images/s · {errors} erreur(s) d'envoi · {late} en retard"), if *errors > 0 { theme::WARN } else { theme::OK }),
        Status::Stopped => ("Arrêtée toute seule : la lumière ne suit plus".to_owned(), theme::DANGER),
        Status::Failed(e) => (e.clone(), theme::DANGER),
    };
    let mut toggled = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).color(color));
        let label = if matches!(status, Status::Running { .. }) { "Arrêter" } else { "Démarrer" };
        toggled = ui.button(label).clicked();
    });
    toggled
}

fn card_choice(ui: &mut Ui, patch: &mut sl_show::Show, cards: &[Card]) {
    let current = patch.outputs().interface;
    let label = |ip: Option<Ipv4Addr>| ip.map_or_else(|| "carte choisie par le système".to_owned(), |ip| cards.iter().find(|c| c.ip == ip).map_or_else(|| format!("{ip} (absente)"), |c| format!("{} — {}", c.name, c.ip)));
    let mut chosen = current;
    ui.horizontal(|ui| {
        ui.label("Par");
        egui::ComboBox::from_id_salt("carte-dmx").selected_text(label(current)).width(320.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, None, label(None));
            for card in cards {
                ui.selectable_value(&mut chosen, Some(card.ip), label(Some(card.ip)));
            }
        });
    });
    if chosen != current {
        let settings = OutputSettings { interface: chosen, ..patch.outputs().clone() };
        apply(patch, Command::SetOutputs(settings));
    }
}

fn universe_block(ui: &mut Ui, patch: &mut sl_show::Show, universe: u16, nodes: &[Node]) {
    ui.add_space(theme::UNIT * 0.5);
    let routes: Vec<(usize, Route)> = patch.outputs().routes.iter().copied().enumerate().filter(|(_, r)| r.universe == universe).collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("Univers {universe}")).strong());
        if routes.is_empty() {
            ui.label(RichText::new("rien n'est envoyé").color(theme::WARN));
        }
        add_menu(ui, patch, universe, nodes);
    });
    for (index, route) in routes {
        destination_row(ui, patch, index, route);
    }
}

fn add_menu(ui: &mut Ui, patch: &mut sl_show::Show, universe: u16, nodes: &[Node]) {
    let mut chosen = None;
    ui.menu_button(format!("{} Destination", icon::PLUS), |ui| {
        for node in nodes {
            let ports = if node.info.outputs.is_empty() { art_net_port(universe).into_iter().collect() } else { node.info.outputs.clone() };
            for port in ports {
                if ui.button(format!("{} {} ({}), univers {}", icon::BROADCAST, node.info.short_name, node.info.ip, port.value())).clicked() {
                    chosen = Some(Target::ArtNet { node: node.info.ip, port });
                }
            }
        }
        if let Some(port) = art_net_port(universe)
            && ui.button(format!("Art-Net en diffusion, univers {}", port.value())).on_hover_text("Vers tout le réseau : marche avec tous les nodes").clicked()
        {
            chosen = Some(Target::ArtNet { node: Ipv4Addr::BROADCAST, port });
        }
        if let Ok(sacn) = SacnUniverse::new(universe)
            && ui.button(format!("sACN {universe} (multicast)")).clicked()
        {
            chosen = Some(Target::Sacn { universe: sacn, unicast: None });
        }
        by_hand(ui, universe, &mut chosen);
        if chosen.is_some() {
            ui.close();
        }
    });
    if let Some(target) = chosen {
        edit_routes(patch, |routes| {
            let route = Route { universe, target };
            if !routes.contains(&route) {
                routes.push(route);
            }
        });
    }
}

/// Art-Net to an address typed by hand.
fn by_hand(ui: &mut Ui, universe: u16, chosen: &mut Option<Target>) {
    let id = ui.id().with(("ip à la main", universe));
    let mut typed: String = ui.data_mut(|d| d.get_temp_mut_or_default::<String>(id).clone());
    ui.horizontal(|ui| {
        ui.label("Art-Net vers");
        ui.add(egui::TextEdit::singleline(&mut typed).hint_text("2.0.0.10").desired_width(110.0));
        let valid = typed.trim().parse::<Ipv4Addr>().ok();
        if ui.add_enabled(valid.is_some(), egui::Button::new("Ajouter")).clicked()
            && let (Some(node), Some(port)) = (valid, art_net_port(universe))
        {
            *chosen = Some(Target::ArtNet { node, port });
        }
    });
    ui.data_mut(|d| d.insert_temp(id, typed));
}

fn destination_row(ui: &mut Ui, patch: &mut sl_show::Show, index: usize, route: Route) {
    ui.horizontal(|ui| {
        ui.add_space(theme::UNIT * 2.0);
        ui.label(RichText::new(describe(&route.target)).color(theme::TEXT_MUTED));
        if ui.small_button(icon::X).on_hover_text("Retirer cette destination (le node reçoit d'abord la lumière coupée)").clicked() {
            edit_routes(patch, |routes| {
                if index < routes.len() {
                    routes.remove(index);
                }
            });
        }
    });
}

fn edit_routes(patch: &mut sl_show::Show, edit: impl FnOnce(&mut Vec<Route>)) {
    let mut settings = patch.outputs().clone();
    edit(&mut settings.routes);
    if settings != *patch.outputs() {
        apply(patch, Command::SetOutputs(settings));
    }
}

fn apply(patch: &mut sl_show::Show, command: Command) {
    patch.end_gesture();
    // Destinations are built from valid parts: the only refusal is more
    // routes than the engine sends, which these menus cannot reach.
    let _ = patch.apply(command);
    patch.end_gesture();
}
