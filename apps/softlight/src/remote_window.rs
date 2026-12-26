//! The « Télécommande » window, opened from the ☰ menu: the switch of the
//! phone remote (`remote.rs`), its port, the address phones open (in
//! large, and as a QR code), the code a new phone types, and the phones
//! already paired, each lent to a guest or removed.
//!
//! `DesignApp::frame` calls `remote_window` every frame on the window's
//! thread; it also keeps the paired phones on disk when they change, the
//! window open or not.

use std::net::Ipv4Addr;

use egui::{Color32, Rect, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;
use qrcodegen::{QrCode, QrCodeEcc};

use crate::discovery::Card;
use crate::preferences::LOWEST_PORT;
use crate::remote::Choice;
use crate::theme;

/// Side of the QR code's square, in points.
const QR_SIDE: f32 = 190.0;
/// White modules around a QR code, asked by its standard.
const QR_MARGIN: i32 = 4;
/// Starts of the names systems give cards that lead to no phone.
const VIRTUAL: [&str; 7] = ["docker", "br-", "veth", "virbr", "vboxnet", "vmnet", "vethernet"];

/// The window's state.
#[derive(Debug, Default)]
pub struct RemoteView {
    pub open: bool,
    /// The card whose address is shown, when the user chose one.
    card: Option<Ipv4Addr>,
}

/// What the window shows of the remote.
struct Seen<'a> {
    choice: Choice,
    /// The port phones come to, once open.
    port: Option<u16>,
    error: Option<String>,
    code: Option<String>,
    phones: Vec<sl_remote::PhoneRow>,
    cards: &'a [Card],
}

/// What was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Set(Choice),
    Guest(sl_remote::PhoneId, bool),
    Remove(sl_remote::PhoneId),
}

impl crate::DesignApp {
    /// Draws the window when it is open, does what it asks, and keeps the
    /// paired phones when they changed.
    pub(crate) fn remote_window(&mut self, ctx: &egui::Context) {
        if let Some(phones) = self.remote.take_changed() {
            self.files.keep_phones(&phones);
        }
        if !self.remote_view.open {
            return;
        }
        let watched = self.interfaces.watched();
        let cards = likely_first(watched.cards.as_deref().unwrap_or_default());
        let seen = Seen { choice: self.files.remote(), port: self.remote.port(), error: self.remote.error(), code: self.remote.code(), phones: self.remote.phones(), cards: &cards };
        let mut open = true;
        let mut asked = None;
        let card = &mut self.remote_view.card;
        egui::Window::new("Télécommande").open(&mut open).collapsible(false).resizable(false).default_width(440.0).show(ctx, |ui| {
            asked = window_body(ui, &seen, card);
        });
        self.remote_view.open = open;
        match asked {
            Some(Asked::Set(choice)) => self.set_remote(choice),
            Some(Asked::Guest(phone, guest)) => self.remote.set_guest(phone, guest),
            Some(Asked::Remove(phone)) => self.remote.remove(phone),
            None => {}
        }
    }

    /// Switches the remote on or off (or to another port) and remembers it.
    fn set_remote(&mut self, choice: Choice) {
        self.files.set_remote(choice);
        if choice.on {
            let phones = self.files.phones();
            self.remote.open(choice.port, phones);
        } else {
            self.remote.close(&mut self.show);
        }
    }
}

/// The cards phones most likely share first: a home or hall network, then
/// the other cards, those of virtual machines last.
fn likely_first(cards: &[Card]) -> Vec<Card> {
    let mut cards = cards.to_vec();
    cards.sort_by_key(|card| {
        let name = card.name.to_lowercase();
        let made_up = VIRTUAL.iter().any(|start| name.starts_with(start));
        (made_up, !card.ip.is_private(), card.ip.octets()[0] != 192)
    });
    cards
}

fn window_body(ui: &mut Ui, seen: &Seen<'_>, card: &mut Option<Ipv4Addr>) -> Option<Asked> {
    let mut asked = switch(ui, seen);
    if let Some(error) = &seen.error {
        ui.colored_label(theme::DANGER, error);
    }
    if !seen.choice.on {
        ui.label(RichText::new("Un téléphone ou une tablette du même Wi-Fi joue le show depuis son navigateur : scènes, cues, tempo, couleurs, lyres et noir d'urgence. Rien à installer, pas besoin d'Internet.").color(theme::TEXT_MUTED));
        return asked;
    }
    let Some(port) = seen.port else { return asked };
    ui.separator();
    address(ui, seen.cards, port, card);
    if let Some(code) = &seen.code {
        ui.add_space(theme::UNIT);
        ui.horizontal(|ui| {
            ui.label("Code à taper sur un nouveau téléphone :");
            ui.label(RichText::new(spaced(code)).size(24.0).strong().color(theme::ACCENT));
        });
    }
    ui.separator();
    asked = asked.or(phones(ui, &seen.phones));
    ui.label(RichText::new("La liaison n'est pas chiffrée : éteins la télécommande sur un Wi-Fi ouvert au public.").small().color(theme::TEXT_FAINT));
    asked
}

/// The switch, and the port while it is off.
fn switch(ui: &mut Ui, seen: &Seen<'_>) -> Option<Asked> {
    let mut choice = seen.choice;
    let changed = ui
        .horizontal(|ui| {
            let switched = ui.checkbox(&mut choice.on, RichText::new("Télécommande allumée").strong()).changed();
            ui.label(RichText::new("Port").color(theme::TEXT_MUTED));
            let port = ui.add_enabled(!seen.choice.on, egui::DragValue::new(&mut choice.port).range(LOWEST_PORT..=u16::MAX).clamp_existing_to_range(false));
            let port = port.on_hover_text("8765 convient, sauf si un autre programme s'en sert").on_disabled_hover_text("Éteins la télécommande pour changer de port");
            switched || port.changed()
        })
        .inner;
    changed.then_some(Asked::Set(choice))
}

/// The address phones open, large and as a QR code; with several network
/// cards, which one.
fn address(ui: &mut Ui, cards: &[Card], port: u16, chosen: &mut Option<Ipv4Addr>) {
    let Some(card) = cards.iter().find(|c| Some(c.ip) == *chosen).or_else(|| cards.first()) else {
        ui.colored_label(theme::WARN, "Aucun réseau : branche l'ordinateur au même Wi-Fi que le téléphone.");
        return;
    };
    let url = format!("http://{}:{port}", card.ip);
    ui.horizontal_top(|ui| {
        qr(ui, &url);
        ui.vertical(|ui| {
            ui.label("Sur le téléphone, vise ce carré avec l'appareil photo, ou tape :");
            ui.label(RichText::new(&url).size(20.0).strong().color(theme::TEXT));
            if ui.button(format!("{} Copier l'adresse", icon::COPY)).clicked() {
                ui.ctx().copy_text(url.clone());
            }
            if cards.len() > 1 {
                ui.label(RichText::new("La page ne s'ouvre pas ? Essaie un autre réseau :").color(theme::TEXT_MUTED));
                for other in cards {
                    if ui.selectable_label(other.ip == card.ip, format!("{} ({})", other.ip, other.name)).clicked() {
                        *chosen = Some(other.ip);
                    }
                }
            }
            ui.label(RichText::new(format!("Si elle ne s'ouvre toujours pas, le pare-feu de l'ordinateur bloque sans doute le port {port}.")).small().color(theme::TEXT_FAINT));
        });
    });
}

/// `text` as a QR code, black on white whatever the theme.
fn qr(ui: &mut Ui, text: &str) {
    let Ok(code) = QrCode::encode_text(text, QrCodeEcc::Medium) else { return };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(QR_SIDE), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::WHITE);
    let count = code.size() + 2 * QR_MARGIN;
    #[allow(clippy::cast_precision_loss)] // a hundred modules at most
    let step = QR_SIDE / count as f32;
    #[allow(clippy::cast_precision_loss)]
    let at = |i: i32| (i + QR_MARGIN) as f32 * step;
    for y in 0..code.size() {
        for x in (0..code.size()).filter(|x| code.get_module(*x, y)) {
            // A hair wider, so no light shows between two of them.
            painter.rect_filled(Rect::from_min_size(rect.min + Vec2::new(at(x), at(y)), Vec2::splat(step + 0.3)), 0.0, Color32::BLACK);
        }
    }
}

/// "123 456": easier to read across a dark room.
fn spaced(code: &str) -> String {
    match code.split_at_checked(3) {
        Some((first, rest)) => format!("{first} {rest}"),
        None => code.to_owned(),
    }
}

/// The paired phones.
fn phones(ui: &mut Ui, rows: &[sl_remote::PhoneRow]) -> Option<Asked> {
    if rows.is_empty() {
        ui.label(RichText::new("Aucun téléphone appairé.").color(theme::TEXT_MUTED));
        return None;
    }
    let mut asked = None;
    for row in rows {
        ui.horizontal(|ui| {
            let (color, hint) = if row.connected { (theme::OK, "Connecté") } else { (theme::TEXT_FAINT, "Pas connecté") };
            ui.colored_label(color, icon::DEVICE_MOBILE).on_hover_text(hint);
            ui.label(&row.name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Retirer").on_hover_text("Ce téléphone devra taper le code pour revenir").clicked() {
                    asked = Some(Asked::Remove(row.id));
                }
                let mut guest = row.guest;
                let lent = ui.checkbox(&mut guest, "Invité").on_hover_text("Prêté à un invité : pas de noir, pas de master, pas d'enchaînement auto. L'auto reprend seule après le délai du mode invité.");
                if lent.changed() {
                    asked = Some(Asked::Guest(row.id, guest));
                }
            });
        });
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, ip: [u8; 4]) -> Card {
        Card { name: name.to_owned(), ip: Ipv4Addr::from(ip), broadcast: None }
    }

    #[test]
    fn the_hall_s_network_comes_before_the_cards_of_virtual_machines() {
        let cards = [card("docker0", [172, 17, 0, 1]), card("tun0", [100, 64, 0, 3]), card("enp1s0", [10, 0, 0, 4]), card("wlan0", [192, 168, 1, 20])];
        let names: Vec<String> = likely_first(&cards).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["wlan0", "enp1s0", "tun0", "docker0"]);
    }

    #[test]
    fn the_code_is_read_in_two_halves() {
        assert_eq!(spaced("012345"), "012 345");
        assert_eq!(spaced(""), "");
    }

    #[test]
    fn the_window_draws_with_and_without_a_network() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let phones = vec![sl_remote::PhoneRow { id: 1, name: "Tablette".to_owned(), guest: true, connected: true }];
        for cards in [vec![], vec![card("wlan0", [192, 168, 1, 20]), card("enp1s0", [10, 0, 0, 4])]] {
            for on in [false, true] {
                let seen = Seen { choice: Choice { on, ..Choice::default() }, port: on.then_some(8765), error: None, code: Some("012345".to_owned()), phones: phones.clone(), cards: &cards };
                let mut asked = None;
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| asked = window_body(ui, &seen, &mut None));
                output.textures_delta.clear();
                assert_eq!(asked, None, "nothing is clicked");
            }
        }
    }
}
