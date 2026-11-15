//! The "Sorties" tab: which network card sends, every universe the show
//! uses with where it goes, and the Art-Net nodes found on the network.
//! The inspector then edits the chosen universe's destinations: a node
//! found (one click), Art-Net broadcast, an IP typed by hand, or sACN.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_dmx::artnet::PortAddress;
use sl_dmx::sacn::SacnUniverse;
use sl_engine::{Route, Target};
use sl_show::{Command, OutputSettings, Show};

use super::{Message, UiState};
use crate::discovery::{Card, Node};
use crate::session::Session;
use crate::theme;

/// Universes the show uses: patched ones and those with a destination.
#[must_use]
pub fn universes(show: &Show) -> BTreeSet<u16> {
    let patched = show.patch().fixtures.iter().filter_map(|f| f.address.map(|a| a.universe));
    patched.chain(show.outputs().routes.iter().map(|r| r.universe)).collect()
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

/// The Art-Net universe usually matching softlight's universe n: n − 1
/// (Art-Net counts from 0).
fn art_net_port(universe: u16) -> Option<PortAddress> {
    PortAddress::new(universe.saturating_sub(1)).ok()
}

pub fn outputs_tab(ui: &mut Ui, session: &mut Session, state: &mut UiState, nodes: &[Node], cards: &[Card], discovery_error: Option<&str>) {
    card_choice(ui, session, state, cards);
    super::section(ui, "Univers");
    let used = universes(&session.show);
    if used.is_empty() {
        ui.label(RichText::new("Aucun univers : patche des projecteurs d'abord.").color(theme::TEXT_FAINT));
    }
    for universe in &used {
        let routes: Vec<String> = session.show.outputs().routes_of(*universe).map(|r| describe(&r.target)).collect();
        let summary = if routes.is_empty() { "aucune destination".to_owned() } else { routes.join(" + ") };
        let text = RichText::new(format!("Univers {universe}"));
        let button = egui::Button::selectable(state.universe == Some(*universe), text).right_text(RichText::new(summary).color(if routes.is_empty() { theme::WARN } else { theme::TEXT_MUTED }));
        if ui.add(button.min_size(egui::vec2(ui.available_width(), theme::ROW_HEIGHT))).clicked() {
            state.universe = Some(*universe);
        }
    }
    let without: Vec<u16> = used.iter().copied().filter(|u| session.show.outputs().routes_of(*u).next().is_none()).collect();
    if !without.is_empty() && ui.button("Envoyer les univers sans destination en Art-Net diffusion").on_hover_text("Univers n → univers Art-Net n − 1, vers tout le réseau : le plus simple pour un premier essai").clicked() {
        let mut settings = session.show.outputs().clone();
        settings.routes.extend(without.iter().filter_map(|u| art_net_port(*u).map(|port| Route { universe: *u, target: Target::ArtNet { node: Ipv4Addr::BROADCAST, port } })));
        super::apply(&mut session.show, Command::SetOutputs(settings), &mut state.message);
    }
    super::section(ui, "Nodes Art-Net trouvés");
    if let Some(error) = discovery_error {
        ui.label(RichText::new(error).color(theme::WARN));
    } else if nodes.is_empty() {
        ui.label(RichText::new("Recherche en cours… Vérifie le câble et que l'ordinateur est sur le même réseau que le node (souvent 2.x.x.x ou 10.x.x.x).").color(theme::TEXT_FAINT));
    }
    for node in nodes {
        let ports: Vec<String> = node.info.outputs.iter().map(|p| p.value().to_string()).collect();
        let ports = if ports.is_empty() { "aucune sortie annoncée".to_owned() } else { format!("univers {}", ports.join(", ")) };
        ui.label(format!("{} {} — {}", icon::BROADCAST, node.info.short_name, node.info.ip)).on_hover_text(format!("{}\n{}", node.info.long_name, node.info.report));
        ui.label(RichText::new(ports).small().color(theme::TEXT_MUTED));
    }
}

fn card_choice(ui: &mut Ui, session: &mut Session, state: &mut UiState, cards: &[Card]) {
    super::section(ui, "Carte réseau");
    let current = session.show.outputs().interface;
    let label = |ip: Option<Ipv4Addr>| ip.map_or_else(|| "Choisie par le système".to_owned(), |ip| cards.iter().find(|c| c.ip == ip).map_or_else(|| format!("{ip} (absente)"), |c| format!("{} — {}", c.name, c.ip)));
    let mut chosen = current;
    egui::ComboBox::from_id_salt("carte").selected_text(label(current)).width(ui.available_width()).show_ui(ui, |ui| {
        ui.selectable_value(&mut chosen, None, label(None));
        for card in cards {
            ui.selectable_value(&mut chosen, Some(card.ip), label(Some(card.ip)));
        }
    });
    if chosen != current {
        let settings = OutputSettings { interface: chosen, ..session.show.outputs().clone() };
        super::apply(&mut session.show, Command::SetOutputs(settings), &mut state.message);
    }
}

/// The inspector for the chosen universe: its destinations, and ways to
/// add one.
pub fn universe_inspector(ui: &mut Ui, session: &mut Session, state: &mut UiState, nodes: &[Node]) {
    let Some(universe) = state.universe else {
        ui.label(RichText::new("Choisis un univers dans la liste pour dire où l'envoyer.").color(theme::TEXT_FAINT));
        return;
    };
    ui.heading(format!("Univers {universe}"));
    super::section(ui, "Destinations");
    let routes: Vec<(usize, Route)> = session.show.outputs().routes.iter().copied().enumerate().filter(|(_, r)| r.universe == universe).collect();
    if routes.is_empty() {
        ui.label(RichText::new("Rien n'est envoyé pour cet univers.").color(theme::WARN));
    }
    for (index, route) in routes {
        destination_row(ui, session, state, index, route);
    }
    super::section(ui, "Ajouter une destination");
    for node in nodes {
        let ports = if node.info.outputs.is_empty() { art_net_port(universe).into_iter().collect() } else { node.info.outputs.clone() };
        for port in ports {
            if ui.button(format!("{} {} ({}), univers {}", icon::BROADCAST, node.info.short_name, node.info.ip, port.value())).clicked() {
                add_route(session, state, Route { universe, target: Target::ArtNet { node: node.info.ip, port } });
            }
        }
    }
    if let Some(port) = art_net_port(universe)
        && ui.button(format!("Art-Net en diffusion, univers {}", port.value())).on_hover_text("Vers tout le réseau : marche avec tous les nodes, charge un peu plus le réseau").clicked()
    {
        add_route(session, state, Route { universe, target: Target::ArtNet { node: Ipv4Addr::BROADCAST, port } });
    }
    by_hand(ui, session, state, universe);
    if let Ok(sacn) = SacnUniverse::new(universe)
        && ui.button(format!("sACN {universe} (multicast)")).clicked()
    {
        add_route(session, state, Route { universe, target: Target::Sacn { universe: sacn, unicast: None } });
    }
}

fn destination_row(ui: &mut Ui, session: &mut Session, state: &mut UiState, index: usize, route: Route) {
    ui.horizontal(|ui| {
        ui.label(describe(&route.target));
        let current = match route.target {
            Target::ArtNet { port, .. } => port.value(),
            Target::Sacn { universe, .. } => universe.value(),
        };
        let settled = super::settled_number(ui, ui.id().with(("numéro", index)), current, 0..=u16::MAX);
        let edited = settled.and_then(|number| match route.target {
            Target::ArtNet { node, .. } => PortAddress::new(number).ok().map(|port| Target::ArtNet { node, port }),
            Target::Sacn { unicast, .. } => SacnUniverse::new(number).ok().map(|universe| Target::Sacn { universe, unicast }),
        });
        if let Some(target) = edited {
            edit_routes(session, state, |routes| {
                if let Some(slot) = routes.get_mut(index) {
                    slot.target = target;
                }
            });
        }
        if ui.small_button(icon::X).on_hover_text("Retirer cette destination").clicked() {
            edit_routes(session, state, |routes| {
                if index < routes.len() {
                    routes.remove(index);
                }
            });
        }
    });
}

/// Art-Net to an address typed by hand.
fn by_hand(ui: &mut Ui, session: &mut Session, state: &mut UiState, universe: u16) {
    let id = ui.id().with(("ip à la main", universe));
    let mut typed: String = ui.data_mut(|d| d.get_temp_mut_or_default::<String>(id).clone());
    ui.horizontal(|ui| {
        ui.label("Art-Net vers");
        ui.add(egui::TextEdit::singleline(&mut typed).hint_text("2.0.0.10").desired_width(120.0));
        if ui.button("Ajouter").clicked() {
            match (typed.trim().parse::<Ipv4Addr>(), art_net_port(universe)) {
                (Ok(node), Some(port)) => add_route(session, state, Route { universe, target: Target::ArtNet { node, port } }),
                _ => state.message = Some(Message::error(format!("« {typed} » n'est pas une adresse IP (exemple : 2.0.0.10)"))),
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, typed));
}

fn add_route(session: &mut Session, state: &mut UiState, route: Route) {
    edit_routes(session, state, |routes| {
        if !routes.contains(&route) {
            routes.push(route);
        }
    });
}

fn edit_routes(session: &mut Session, state: &mut UiState, edit: impl FnOnce(&mut Vec<Route>)) {
    let mut settings = session.show.outputs().clone();
    edit(&mut settings.routes);
    if settings != *session.show.outputs() {
        super::apply(&mut session.show, Command::SetOutputs(settings), &mut state.message);
    }
}
