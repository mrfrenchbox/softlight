//! The "Interfaces" view: everything plugged in or reachable, each with
//! its state: screens (and the outputs on them), network cards, Art-Net
//! nodes found, USB DMX boxes. Read-only: it answers "does softlight see
//! my equipment?" before anything is sent.

use std::time::Instant;

use egui::{Color32, RichText, Ui};
use egui_phosphor::regular as icon;

use crate::discovery::Node;
use crate::interfaces::{STALE_AFTER, Watched};
use crate::model::Show;
use crate::output_window::Monitor;
use crate::outputs::Destination;
use crate::theme;
use crate::usb::{Kind, UsbDevice};

/// What the view shows, gathered by the window.
#[derive(Debug)]
pub struct Seen<'a> {
    pub monitors: &'a [Monitor],
    pub watched: &'a Watched,
    pub nodes: &'a [Node],
    pub discovery_error: Option<&'a str>,
}

/// The view. Returns whether the DMX output's button was clicked.
pub fn interfaces(ui: &mut Ui, show: &Show, seen: &Seen<'_>, patch: &mut sl_show::Show, dmx: &crate::dmx_output::Status) -> bool {
    let mut toggled = false;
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
                toggled = crate::dmx_routes::dmx_section(ui, patch, dmx, seen.nodes, cards);
                screens(ui, show, seen.monitors);
                network(ui, &seen.watched.cards);
                nodes(ui, seen.nodes, seen.discovery_error);
                usb_boxes(ui, &seen.watched.usb);
            });
        });
    });
    toggled
}

fn heading(ui: &mut Ui, glyph: &str, title: &str, count: usize) {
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

/// A network made by a VPN program: never the way to a DMX node.
fn is_virtual(card: &crate::discovery::Card) -> bool {
    let name = card.name.to_lowercase();
    ["tailscale", "zerotier", "vpn", "wireguard", "hamachi", "vethernet", "virtualbox", "vmware"].iter().any(|v| name.contains(v))
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

fn screens(ui: &mut Ui, show: &Show, monitors: &[Monitor]) {
    heading(ui, icon::MONITOR, "Écrans et vidéoprojecteurs", monitors.len());
    for (index, monitor) in monitors.iter().enumerate() {
        let users: Vec<&str> = show.outputs.iter().filter(|o| o.destination == Destination::Monitor(index)).map(|o| o.name.as_str()).collect();
        let (state, use_text) = if users.is_empty() { (theme::TEXT_FAINT, "libre".to_owned()) } else { (theme::OK, format!("diffuse : {}", users.join(", "))) };
        item(ui, state, &monitor.label(index), &use_text);
    }
    let waiting: Vec<String> = show.outputs.iter().filter_map(|o| o.awaited_screen.as_ref().map(|s| format!("« {} » attend l'écran « {} »", o.name, s.name))).collect();
    for line in waiting {
        item(ui, theme::WARN, &line, "elle y retourne dès qu'il est branché");
    }
    hint(ui, "Choisis l'écran d'une sortie dans son inspecteur (onglet Sorties du canevas). Liste relue toutes les 3 secondes.");
}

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
        hint(ui, "Recherche toutes les 3 secondes. Rien ? Vérifie le câble, que l'ordinateur est dans le même réseau que le node (souvent 2.x.x.x ou 10.x.x.x), et le pare-feu (autoriser softlight sur le réseau privé).");
    }
    hint(ui, "Les récepteurs sACN ne s'annoncent pas sur le réseau : ils n'apparaissent pas ici mais reçoivent quand même.");
}

fn usb_boxes(ui: &mut Ui, found: &Result<Vec<UsbDevice>, String>) {
    let devices = match found {
        Ok(devices) => devices.as_slice(),
        Err(e) => {
            heading(ui, icon::USB, "Boîtiers DMX USB", 0);
            ui.label(RichText::new(e).color(theme::DANGER));
            return;
        }
    };
    let dmx: Vec<&UsbDevice> = devices.iter().filter(|d| d.kind != Kind::Other).collect();
    heading(ui, icon::USB, "Boîtiers DMX USB", dmx.len());
    for device in &dmx {
        let ids = format!("USB {:04X}:{:04X}{}", device.vendor, device.product, if device.serial.is_empty() { String::new() } else { format!(" · n° {}", device.serial) });
        match device.kind {
            Kind::Dmx { model, family } => item(ui, theme::OK, model, &format!("{} · {ids} · reconnu, envoi DMX à venir", family.label())),
            Kind::MaybeDmx | Kind::Other => item(ui, theme::WARN, &format!("{} {}", device.maker, device.name), &format!("{ids} · adaptateur FTDI : peut-être un Open DMX ou un boîtier compatible, à confirmer")),
        }
    }
    if dmx.is_empty() {
        hint(ui, "Aucun boîtier DMX USB reconnu. Branche-le : il apparaît ici en quelques secondes.");
    }
    let others = devices.len() - dmx.len();
    hint(ui, &format!("{others} autre(s) appareil(s) USB branché(s) (clavier, souris…), non listés."));
}
