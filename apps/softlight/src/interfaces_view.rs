//! The "Interfaces" view: everything plugged in or reachable, each with
//! its state: the DMX output and where each universe goes, screens (and
//! the outputs on them), network cards, Art-Net nodes found, USB DMX
//! boxes, MIDI controllers (`interfaces_midi.rs`), gamepads
//! (`interfaces_pads.rs`). It answers "does
//! softlight see my equipment?" before anything is sent. Drawn every
//! frame while open; the lists come from background threads
//! (`interfaces.rs`, `sl_midi::hub`), so drawing never waits.
//!
//! `interfaces` is called by `DesignApp::central_view` (`main.rs`) while
//! the Interfaces view is shown, on the window's thread. Its DMX section
//! (`dmx_routes`) edits the patch's destinations in place, and its
//! buttons come back as a `DmxAction` that `DesignApp::draw_panels` runs:
//! `Toggle` switches the output on or off, `RestartNetwork` opens its
//! network part again while the USB boxes carry on.

use std::time::Instant;

use egui::{Color32, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_engine::{UsbRoute, UsbState};
use sl_usbdmx::{Access, Listing};

use crate::discovery::Node;
use crate::dmx_output::UsbLine;
use crate::dmx_routes::{DmxAction, as_protocol};
use sl_engine::Family;
use crate::interfaces::{STALE_AFTER, Watched};
use crate::model::Show;
use crate::output_window::Monitor;
use crate::outputs::Destination;
use crate::theme;

/// What the view shows, gathered by the window.
#[derive(Debug)]
pub struct Seen<'a> {
    /// The displays, as last listed (every 3 seconds).
    pub monitors: &'a [Monitor],
    /// Network cards and USB devices, as the watcher thread last found
    /// them (every 3 seconds).
    pub watched: &'a Watched,
    /// The Art-Net nodes heard from recently.
    pub nodes: &'a [Node],
    /// Why nodes cannot be searched for, if they cannot.
    pub discovery_error: Option<&'a str>,
    /// The USB boxes the DMX output is sending to, and how they are doing.
    pub usb_lines: &'a [UsbLine],
    /// The MIDI controllers.
    pub midi: &'a crate::midi::Midi,
    /// The gamepads.
    pub pads: &'a crate::pads::Pads,
}

/// The DMX output as the view shows it.
#[derive(Debug, Clone, Copy)]
pub struct DmxSeen<'a> {
    /// The network part's state.
    pub status: &'a crate::dmx_output::Status,
    /// Switched on by the user; the on/off button follows this alone.
    pub on: bool,
    /// On, with network destinations, but the network part could not
    /// open or stopped by itself: « Relancer le réseau » is offered.
    pub network_down: bool,
    /// Why a box's thread could not start, if one could not.
    pub usb_error: Option<&'a str>,
}

/// The view. Returns what the DMX output's buttons asked, if anything.
pub fn interfaces(ui: &mut Ui, show: &mut Show, seen: &Seen<'_>, patch: &mut sl_show::Show, dmx: DmxSeen<'_>) -> Option<DmxAction> {
    let mut action = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(theme::UNIT * 2.0);
        ui.horizontal(|ui| {
            ui.add_space(theme::UNIT * 3.0);
            ui.vertical(|ui| {
                ui.set_max_width(900.0);
                match seen.watched.at {
                    None => hint(ui, "Première recherche en cours…"),
                    Some(at) if at.elapsed() > STALE_AFTER => {
                        ui.label(RichText::new(format!("Liste des cartes et de l'USB datant de {} s : le système tarde à répondre.", at.elapsed().as_secs())).color(theme::WARN));
                    }
                    Some(_) => {}
                }
                heading(ui, icon::LIGHTBULB, "Sortie DMX", crate::dmx_routes::universes(patch).len());
                let cards = seen.watched.cards.as_deref().unwrap_or_default();
                let boxes = seen.watched.usb.as_ref().map(|l| l.boxes.as_slice()).unwrap_or_default();
                let around = crate::dmx_routes::Around { status: dmx.status, on: dmx.on, network_down: dmx.network_down, usb_error: dmx.usb_error, nodes: seen.nodes, cards, boxes, usb_lines: seen.usb_lines };
                action = crate::dmx_routes::dmx_section(ui, patch, &around);
                screens(ui, show, seen.monitors);
                network(ui, &seen.watched.cards);
                nodes(ui, seen.nodes, seen.discovery_error);
                usb_boxes(ui, &seen.watched.usb, &patch.outputs().usb, seen.usb_lines);
                crate::interfaces_midi::midi_section(ui, show, seen.midi);
                crate::interfaces_pads::pads_section(ui, show, seen.pads);
            });
        });
    });
    action
}

/// A section title with its count, and a line under it.
pub(crate) fn heading(ui: &mut Ui, glyph: &str, title: &str, count: usize) {
    ui.add_space(theme::UNIT * 2.0);
    ui.label(RichText::new(format!("{glyph}  {title} · {count}")).heading());
    ui.separator();
}

/// One entry: a coloured state dot, a title, details just below.
fn item(ui: &mut Ui, state: Color32, title: &str, details: &str) {
    ui.add_space(theme::UNIT * 0.5);
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, state);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).strong());
            if !details.is_empty() {
                ui.label(RichText::new(details).small().color(theme::TEXT_MUTED));
            }
        });
    });
}

/// A network made by a VPN program or the system itself: never the way to
/// a DMX node. macOS names cards like en0 or en5; its own virtual ones are
/// utun, ipsec, ppp, bridge (Internet sharing), awdl, llw and anpi.
fn is_virtual(card: &crate::discovery::Card) -> bool {
    let name = card.name.to_lowercase();
    let by_name = ["tailscale", "zerotier", "vpn", "wireguard", "hamachi", "vethernet", "virtualbox", "vmware"].iter().any(|v| name.contains(v));
    let macos = cfg!(target_os = "macos") && ["utun", "ipsec", "ppp", "bridge", "awdl", "llw", "anpi"].iter().any(|v| name.starts_with(v));
    by_name || macos
}

pub(crate) fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

/// Each display and the outputs sent to it, then the outputs waiting for
/// a display that was unplugged.
fn screens(ui: &mut Ui, show: &Show, monitors: &[Monitor]) {
    heading(ui, icon::MONITOR, "Écrans et vidéoprojecteurs", monitors.len());
    for (index, monitor) in monitors.iter().enumerate() {
        let users: Vec<&str> = show.outputs.iter().filter(|o| o.destination == Destination::Monitor(index)).map(|o| o.name.as_str()).collect();
        let (state, use_text) = match (users.is_empty(), show.video_on) {
            (true, _) => (theme::TEXT_FAINT, "libre".to_owned()),
            (false, true) => (theme::OK, format!("diffuse : {}", users.join(", "))),
            (false, false) => (theme::WARN, format!("attribué à : {} · vidéo arrêtée (bouton « Vidéo » en haut)", users.join(", "))),
        };
        item(ui, state, &monitor.label(index), &use_text);
    }
    let waiting: Vec<String> = show.outputs.iter().filter_map(|o| o.awaited_screen.as_ref().map(|s| format!("« {} » attend l'écran « {} »", o.name, s.name))).collect();
    for line in waiting {
        item(ui, theme::WARN, &line, "elle y retourne dès qu'il est branché");
    }
    hint(ui, "Choisis l'écran d'une sortie dans son inspecteur (onglet Sorties du canevas). Liste relue toutes les 3 secondes.");
}

/// The network cards and their addresses: a VPN's is marked as not for
/// DMX, one without an address (169.254…) is warned about.
fn network(ui: &mut Ui, found: &Result<Vec<crate::discovery::Card>, String>) {
    let cards = match found {
        Ok(cards) => cards.as_slice(),
        Err(e) => {
            heading(ui, icon::NETWORK, "Cartes réseau", 0);
            ui.label(RichText::new(e).color(theme::DANGER));
            return;
        }
    };
    heading(ui, icon::NETWORK, "Cartes réseau", cards.len());
    for card in cards {
        let virtual_network = is_virtual(card);
        let note = if virtual_network {
            " · réseau virtuel (VPN) : pas pour le DMX"
        } else if matches!(card.ip.octets()[0], 2 | 10) {
            " · plage Art-Net habituelle"
        } else {
            ""
        };
        let details = format!("adresse {}{}{note}", card.ip, card.broadcast.map_or_else(String::new, |b| format!(" · diffusion {b}")));
        let state = if card.ip.is_link_local() {
            theme::WARN
        } else if virtual_network {
            theme::TEXT_FAINT
        } else {
            theme::OK
        };
        item(ui, state, &card.name, &details);
        if card.ip.is_link_local() {
            hint(ui, "Adresse automatique (169.254…) : cette carte n'a pas reçu d'adresse. Donne-lui une adresse fixe dans le réseau du node.");
        }
    }
    if cards.is_empty() {
        hint(ui, "Aucune carte réseau active.");
    }
}

/// The Art-Net nodes that answered, or what to check when none did.
fn nodes(ui: &mut Ui, nodes: &[Node], error: Option<&str>) {
    heading(ui, icon::BROADCAST, "Nodes Art-Net trouvés", nodes.len());
    if let Some(error) = error {
        ui.label(RichText::new(error).color(theme::DANGER));
    }
    for node in nodes {
        let universes: Vec<String> = node.info.outputs.iter().map(|p| p.value().to_string()).collect();
        let universes = if universes.is_empty() { "aucune sortie annoncée".to_owned() } else { format!("univers Art-Net {}", universes.join(", ")) };
        let seen = Instant::now().saturating_duration_since(node.last_seen).as_secs();
        let mut details = format!("{} · {universes} · vu il y a {seen} s", node.info.long_name);
        if !node.info.report.is_empty() {
            details.push_str(&format!("\nétat : {}", node.info.report));
        }
        item(ui, theme::OK, &format!("{} — {}", node.info.short_name, node.info.ip), &details);
    }
    if nodes.is_empty() && error.is_none() {
        let firewall = if cfg!(target_os = "macos") {
            "Réglages Système > Confidentialité et sécurité > Réseau local (autoriser l'app qui a lancé softlight) et Réseau > Coupe-feu"
        } else {
            "le pare-feu (autoriser softlight sur le réseau privé)"
        };
        hint(ui, &format!("Recherche toutes les 3 secondes. Rien ? Vérifie le câble, que l'ordinateur est dans le même réseau que le node (souvent 2.x.x.x ou 10.x.x.x), et {firewall}."));
    }
    hint(ui, "Les récepteurs sACN ne s'annoncent pas sur le réseau : ils n'apparaissent pas ici mais reçoivent quand même.");
}

/// The USB DMX boxes plugged in, each with what it can do now (ready, a
/// driver to install, never driven) and what it sends; then the boxes the
/// show sends to that are not plugged in.
fn usb_boxes(ui: &mut Ui, found: &Result<Listing, String>, routes: &[UsbRoute], lines: &[UsbLine]) {
    let listing = match found {
        Ok(listing) => listing,
        Err(e) => {
            heading(ui, icon::USB, "Boîtiers DMX USB", 0);
            ui.label(RichText::new(e).color(theme::DANGER));
            return;
        }
    };
    heading(ui, icon::USB, "Boîtiers DMX USB", listing.boxes.len());
    for found in &listing.boxes {
        let sent: Vec<String> = routes.iter().filter(|r| r.device == found.id).map(|r| format!("univers {} → sortie {}", r.universe, r.port + 1)).collect();
        let sends = if sent.is_empty() { String::new() } else { format!(" · {}", sent.join(", ")) };
        let line = lines.iter().find(|l| l.id == found.id);
        let (state, now) = box_state(&found.access, line, !sent.is_empty());
        let alternatives = if found.recognised.alternatives.is_empty() {
            String::new()
        } else {
            format!(" · ne dit pas ce qu'il est : choisis « {} » ou « {} » en lui donnant un univers", as_protocol(Family::OpenDmx), as_protocol(Family::Pro))
        };
        item(ui, state, found.recognised.model, &format!("{} · {}{sends}{alternatives}\n{now}", found.recognised.family.label(), found.id.label()));
    }
    for route in routes.iter().filter(|r| !listing.boxes.iter().any(|b| b.id == r.device)) {
        item(ui, theme::WARN, &format!("{} attendu", route.device.label()), &format!("{} · univers {} : branche-le, softlight le retrouve tout seul", route.family.label(), route.universe));
    }
    if listing.boxes.is_empty() {
        hint(ui, "Aucun boîtier DMX USB reconnu. Branche-le : il apparaît ici en quelques secondes.");
    } else {
        hint(ui, "Pour envoyer un univers à un boîtier : « + Destination » sur l'univers, dans Sortie DMX ci-dessus, puis le bouton DMX. Pilotes écrits d'après le code d'OLA et QLC+ et les documents des fabricants, pas encore essayés sur un vrai boîtier : note ce que fait le tien.");
    }
    hint(ui, &format!("{} autre(s) appareil(s) USB branché(s) (clavier, souris…), non listés.", listing.others));
}

/// A box's colour and what it is doing, from what the listing found and,
/// while the output runs, from its thread.
fn box_state(access: &Access, line: Option<&UsbLine>, routed: bool) -> (Color32, String) {
    match (access, line.map(|l| (&l.state, l.frames_per_second))) {
        (Access::Unsupported(why), _) => (theme::TEXT_FAINT, why.clone()),
        (_, Some((UsbState::Sending, fps))) => (theme::OK, format!("envoi en cours · {fps} img/s")),
        (_, Some((UsbState::Waiting(why), _))) => (theme::WARN, why.to_string()),
        (_, Some((UsbState::Opening, _))) => (theme::TEXT_MUTED, "ouverture…".to_owned()),
        (_, Some((UsbState::Stopped, _))) => (theme::DANGER, crate::dmx_routes::STOPPED.to_owned()),
        (Access::Blocked(why), None) => (theme::WARN, format!("à faire : {why}")),
        (Access::Ready, None) if routed => (theme::OK, "prêt : il reçoit dès que le DMX est lancé".to_owned()),
        (Access::Ready, None) => (theme::TEXT_MUTED, "prêt : donne-lui un univers".to_owned()),
    }
}
