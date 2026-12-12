//! The DMX output section of the "Interfaces" view: its state, the network
//! card it goes through, and for every universe of the patch where it is
//! sent (a node found, Art-Net broadcast, an IP typed by hand, sACN, an
//! output of a USB box). Destinations are part of the show and undoable
//! with the patch. Drawn every frame while the view is open.
//!
//! Called by the Interfaces view (`interfaces_view.rs`), on the window's
//! thread. A destination chosen here changes the patch at once
//! (`Command::SetOutputs`, one undo step); the DMX output follows at the
//! next `DesignApp::send_dmx`. The on/off switch and "Relancer le réseau"
//! are only asked for (`DmxAction`): `DesignApp::draw_panels` acts on them.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;

use egui::{Color32, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_dmx::artnet::PortAddress;
use sl_dmx::sacn::SacnUniverse;
use sl_engine::{Family, Route, Target, UsbRoute, UsbState};
use sl_show::{Command, OutputSettings};
use sl_usbdmx::FoundBox;

use crate::discovery::{Card, Node};
use crate::dmx_output::{Status, UsbLine};
use crate::theme;

/// What the section asks of the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmxAction {
    /// The on/off switch.
    Toggle,
    /// Open the network part again; the USB boxes carry on.
    RestartNetwork,
}

/// What the section shows besides the patch: the output and what was
/// found around.
#[derive(Debug, Clone, Copy)]
pub struct Around<'a> {
    /// The network part's state.
    pub status: &'a Status,
    /// Switched on by the user (the switch's label follows this alone).
    pub on: bool,
    /// On, with network destinations, but the network part is down.
    pub network_down: bool,
    /// Why a box's thread could not start, if one could not.
    pub usb_error: Option<&'a str>,
    /// Art-Net nodes found on the network, offered as destinations.
    pub nodes: &'a [Node],
    /// This computer's network cards, for the card choice.
    pub cards: &'a [Card],
    /// USB DMX boxes plugged in.
    pub boxes: &'a [FoundBox],
    /// The USB boxes the output is sending to, and how they are doing.
    pub usb_lines: &'a [UsbLine],
}

/// Universes the patch uses, and those that already have a destination.
#[must_use]
pub fn universes(patch: &sl_show::Show) -> BTreeSet<u16> {
    let patched = patch.patch().fixtures.iter().filter_map(|f| f.address.map(|a| a.universe));
    let outputs = patch.outputs();
    patched.chain(outputs.routes.iter().map(|r| r.universe)).chain(outputs.usb.iter().map(|r| r.universe)).collect()
}

/// "Boîtier USB ENTTEC DMX USB Pro n° EN123456" (the model when the box is
/// plugged in, its protocol otherwise), with the output when it has several.
#[must_use]
pub fn describe_usb(route: &UsbRoute, boxes: &[FoundBox]) -> String {
    let found = boxes.iter().find(|b| b.id == route.device);
    let model = found.map_or_else(|| route.family.label().to_owned(), |b| b.recognised.model.to_owned());
    let serial = if route.device.serial.is_empty() { String::new() } else { format!(" n° {}", route.device.serial) };
    let output = if found.is_some_and(|b| b.recognised.ports > 1) || route.port > 0 { format!(", sortie {}", route.port + 1) } else { String::new() };
    let protocol = if found.is_some_and(|b| !b.recognised.alternatives.is_empty()) { format!(" ({})", as_protocol(route.family)) } else { String::new() };
    format!("Boîtier USB {model}{serial}{output}{protocol}")
}

/// How a box that does not say what it is will be spoken to: the words of
/// the destination menu, which the Interfaces view's hint repeats.
pub const fn as_protocol(family: Family) -> &'static str {
    match family {
        Family::OpenDmx => "comme câble Open DMX",
        Family::Pro => "comme Eurolite USB-DMX512 PRO MK2",
        _ => family.label(),
    }
}

/// The state of a USB destination while the output runs, and its colour.
fn usb_state(route: &UsbRoute, lines: &[UsbLine]) -> Option<(String, Color32)> {
    let line = lines.iter().find(|l| l.id == route.device)?;
    Some(match &line.state {
        UsbState::Sending => (format!("envoi {} img/s", line.frames_per_second), theme::OK),
        UsbState::Opening => ("ouverture…".to_owned(), theme::TEXT_MUTED),
        UsbState::Waiting(why) => (why.to_string(), theme::WARN),
        UsbState::Stopped => (STOPPED.to_owned(), theme::DANGER),
    })
}

/// A box whose sending thread ended by itself (should never happen).
pub const STOPPED: &str = "envoi arrêté tout seul : arrête puis relance la sortie DMX";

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

/// The section. Returns what the output's buttons asked, if anything.
pub fn dmx_section(ui: &mut Ui, patch: &mut sl_show::Show, around: &Around<'_>) -> Option<DmxAction> {
    let action = state_line(ui, around);
    if let Some(e) = around.usb_error {
        ui.label(RichText::new(e).small().color(theme::DANGER));
    }
    card_choice(ui, patch, around.cards);
    let used = universes(patch);
    if used.is_empty() {
        ui.label(RichText::new("Aucun univers : ajoute des projecteurs dans la vue Patch.").small().color(theme::TEXT_FAINT));
    }
    for universe in used {
        universe_block(ui, patch, universe, around);
    }
    action
}

/// The network part's state, the on/off switch, and "Relancer le réseau"
/// while the network part is down.
fn state_line(ui: &mut Ui, around: &Around<'_>) -> Option<DmxAction> {
    let (text, color) = match around.status {
        Status::Off => ("Arrêtée : rien n'est envoyé".to_owned(), theme::TEXT_MUTED),
        Status::Running { frames_per_second, errors, late, failing } => (format!("Réseau : {frames_per_second} images/s · {errors} erreur(s) d'envoi · {late} en retard"), if *failing { theme::WARN } else { theme::OK }),
        Status::Stopped => ("Réseau arrêté tout seul : les destinations réseau ne suivent plus".to_owned(), theme::DANGER),
        Status::Failed(e) => (e.clone(), theme::DANGER),
        Status::Unused => ("Réseau : aucune destination réseau, rien n'y est ouvert".to_owned(), theme::TEXT_MUTED),
    };
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).color(color));
        let (label, hint) = if around.on { ("Arrêter", "Coupe la lumière (les lyres restent en place), puis arrête d'envoyer") } else { ("Démarrer", "Envoie le DMX vers les destinations ci-dessous") };
        if ui.button(label).on_hover_text(hint).clicked() {
            action = Some(DmxAction::Toggle);
        }
        if around.network_down && ui.button("Relancer le réseau").on_hover_text("Rouvre la sortie réseau ; les boîtiers USB continuent d'envoyer").clicked() {
            action = Some(DmxAction::RestartNetwork);
        }
    });
    action
}

/// "Par": the network card the network part goes through, saved in the
/// show (`OutputSettings::interface`).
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
    // macOS sends 255.255.255.255 and sACN multicast through its main card
    // (often the Wi-Fi) unless a card is chosen: they reach the nodes only
    // through the chosen card.
    let card_dependent = patch.outputs().routes.iter().any(|r| match r.target {
        Target::ArtNet { node, .. } => node == Ipv4Addr::BROADCAST,
        Target::Sacn { unicast, .. } => unicast.is_none(),
    });
    if cfg!(target_os = "macos") && chosen.is_none() && card_dependent {
        ui.label(RichText::new("Sur Mac, choisis ici la carte reliée aux nodes : sinon la diffusion Art-Net et le sACN multicast peuvent partir par le Wi-Fi.").small().color(theme::WARN));
    }
}

/// One universe: its destinations, each removable, and the menu to add one.
fn universe_block(ui: &mut Ui, patch: &mut sl_show::Show, universe: u16, around: &Around<'_>) {
    ui.add_space(theme::UNIT * 0.5);
    let routes: Vec<(usize, Route)> = patch.outputs().routes.iter().copied().enumerate().filter(|(_, r)| r.universe == universe).collect();
    let usb: Vec<(usize, UsbRoute)> = patch.outputs().usb.iter().cloned().enumerate().filter(|(_, r)| r.universe == universe).collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("Univers {universe}")).strong());
        if routes.is_empty() && usb.is_empty() {
            ui.label(RichText::new("rien n'est envoyé").color(theme::WARN));
        }
        add_menu(ui, patch, universe, around);
    });
    for (index, route) in routes {
        destination_row(ui, patch, index, route);
    }
    for (index, route) in usb {
        usb_row(ui, patch, index, &route, around);
    }
}

/// A USB destination: the box, its state while the output runs, remove.
fn usb_row(ui: &mut Ui, patch: &mut sl_show::Show, index: usize, route: &UsbRoute, around: &Around<'_>) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(theme::UNIT * 2.0);
        ui.label(RichText::new(format!("{}  {}", icon::USB, describe_usb(route, around.boxes))).color(theme::TEXT_MUTED));
        let found = around.boxes.iter().find(|b| b.id == route.device);
        if let Some(found) = found.filter(|b| route.port >= b.recognised.ports) {
            // The box drives fewer outputs than the route asks (a DMXking
            // that said so when opened): nothing is sent to this one.
            let text = format!("sortie {} absente : ce boîtier en pilote {}", route.port + 1, found.recognised.ports);
            ui.label(RichText::new(text).small().color(theme::WARN));
        } else if let Some((state, color)) = usb_state(route, around.usb_lines) {
            ui.label(RichText::new(state).small().color(color));
        } else if found.is_none() {
            ui.label(RichText::new("pas branché").small().color(theme::WARN));
        }
        if ui.small_button(icon::X).on_hover_text("Retirer cette destination (le boîtier reçoit d'abord la lumière coupée)").clicked() {
            edit_usb(patch, |usb| {
                if index < usb.len() {
                    usb.remove(index);
                }
            });
        }
    });
}

/// The USB boxes the menu offers: each output of each box softlight
/// drives, and for a box that does not say what it is, each protocol it
/// may speak.
fn usb_choices(ui: &mut Ui, universe: u16, boxes: &[FoundBox], chosen: &mut Option<UsbRoute>) {
    let drivable: Vec<&FoundBox> = boxes.iter().filter(|b| b.recognised.family.supported()).collect();
    if drivable.is_empty() {
        return;
    }
    ui.separator();
    for found in drivable {
        let families = std::iter::once(found.recognised.family).chain(found.recognised.alternatives.iter().copied());
        for family in families {
            for port in 0..found.recognised.ports {
                let route = UsbRoute { universe, device: found.id.clone(), family, port };
                let text = describe_usb(&route, std::slice::from_ref(found)).replacen("Boîtier USB ", "", 1);
                if ui.button(format!("{}  {text}", icon::USB)).clicked() {
                    *chosen = Some(route);
                }
            }
        }
    }
}

/// "+ Destination": USB boxes, nodes found, Art-Net broadcast, sACN, or an
/// address typed by hand.
fn add_menu(ui: &mut Ui, patch: &mut sl_show::Show, universe: u16, around: &Around<'_>) {
    let mut chosen = None;
    let mut chosen_usb = None;
    let nodes = around.nodes;
    ui.menu_button(format!("{} Destination", icon::PLUS), |ui| {
        usb_choices(ui, universe, around.boxes, &mut chosen_usb);
        if !around.boxes.is_empty() {
            ui.separator();
        }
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
        if chosen.is_some() || chosen_usb.is_some() {
            ui.close();
        }
    });
    if let Some(target) = chosen {
        edit_routes(patch, |routes| send_to(routes, Route { universe, target }));
    }
    if let Some(route) = chosen_usb {
        edit_usb(patch, |usb| {
            // An output of a box carries one universe, with one protocol
            // for the whole box: the new choice replaces what clashes.
            usb.retain(|r| r.device != route.device || (r.port != route.port && r.family == route.family));
            usb.push(route);
        });
    }
}

/// Adds a network destination. An output of a node carries one universe, as
/// one of a USB box: the new choice replaces the universe sent there before.
/// With both, the node would flicker between the two looks.
fn send_to(routes: &mut Vec<Route>, route: Route) {
    if !routes.contains(&route) {
        routes.retain(|r| r.target != route.target);
        routes.push(route);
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

/// A network destination (`index` in the show's routes) and its remove
/// button.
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

/// Changes the network destinations; one undo step if anything changed.
fn edit_routes(patch: &mut sl_show::Show, edit: impl FnOnce(&mut Vec<Route>)) {
    let mut settings = patch.outputs().clone();
    edit(&mut settings.routes);
    if settings != *patch.outputs() {
        apply(patch, Command::SetOutputs(settings));
    }
}

/// Changes the USB destinations; one undo step if anything changed.
fn edit_usb(patch: &mut sl_show::Show, edit: impl FnOnce(&mut Vec<UsbRoute>)) {
    let mut settings = patch.outputs().clone();
    edit(&mut settings.usb);
    if settings != *patch.outputs() {
        apply(patch, Command::SetOutputs(settings));
    }
}

/// Applies `command` as an undo step of its own (no merging with a gesture).
fn apply(patch: &mut sl_show::Show, command: Command) {
    patch.end_gesture();
    // Destinations are built from valid parts, so the show's refusals
    // (`OutputSettings::check`) cannot be reached from these menus: more
    // routes than the engine sends would take thousands of clicks,
    // universes come from the patch (1 and up), and a box's outputs from
    // its own count (at most 2, below `MAX_PORTS`).
    let _ = patch.apply(command);
    patch.end_gesture();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_output_carries_one_universe() {
        let target = |port| Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port: PortAddress::new(port).unwrap() };
        let mut routes = vec![Route { universe: 1, target: target(0) }, Route { universe: 1, target: target(1) }];
        // Universe 2 sent where universe 1 was: it takes its place.
        send_to(&mut routes, Route { universe: 2, target: target(0) });
        assert_eq!(routes, [Route { universe: 1, target: target(1) }, Route { universe: 2, target: target(0) }]);
        // The same choice again changes nothing.
        let before = routes.clone();
        send_to(&mut routes, before[0]);
        assert_eq!(routes, before);
        // One universe still goes to several places.
        send_to(&mut routes, Route { universe: 2, target: target(2) });
        assert_eq!(routes.len(), 3);
    }
}
