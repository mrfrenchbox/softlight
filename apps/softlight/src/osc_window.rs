//! The « Lien OSC » window, opened from the ☰ menu: the switch of the OSC
//! link (`osc.rs`), the port it listens on, where it sends, who leads,
//! what is shared, and what came and went.
//!
//! `DesignApp::frame` calls `osc_window` every frame on the window's
//! thread; a choice changed is followed at once (`Osc::set`) and kept in
//! this computer's preferences (`Files::set_osc`).

use std::net::Ipv4Addr;

use egui::{RichText, Ui};

use crate::osc::{Choice, Lead, Status};
use crate::preferences::LOWEST_PORT;
use crate::theme;

/// The window's state.
#[derive(Debug, Default)]
pub struct OscView {
    pub open: bool,
    /// The address being typed: kept while the field is typed in, or while
    /// it is not an address yet; otherwise the field shows the link's.
    typed: Option<String>,
}

impl crate::DesignApp {
    /// Draws the window when it is open, and follows what it changes.
    pub(crate) fn osc_window(&mut self, ctx: &egui::Context) {
        if !self.osc_view.open {
            return;
        }
        let choice = self.files.osc();
        let mut open = true;
        let mut asked = None;
        let typed = &mut self.osc_view.typed;
        let status = self.osc.status();
        egui::Window::new("Lien OSC").open(&mut open).collapsible(false).resizable(false).default_width(470.0).show(ctx, |ui| {
            asked = window_body(ui, choice, &status, typed);
        });
        self.osc_view.open = open;
        if let Some(choice) = asked {
            self.files.set_osc(choice);
            self.osc.set(choice, &self.show);
        }
    }
}

fn window_body(ui: &mut Ui, choice: Choice, status: &Status<'_>, typed: &mut Option<String>) -> Option<Choice> {
    let mut next = choice;
    switch(ui, choice, &mut next);
    if let Some(error) = status.error {
        ui.colored_label(theme::DANGER, error);
    }
    if !choice.on {
        ui.label(RichText::new("Partage le tempo, le premier temps de la mesure, les scènes lancées et la couleur donnée à la main avec MadMapper ou un autre ordinateur qui a softlight, par le réseau (OSC).").color(theme::TEXT_MUTED));
    }
    ui.separator();
    destination(ui, choice, &mut next, typed);
    ui.separator();
    lead(ui, &mut next);
    ui.add_space(theme::UNIT);
    share(ui, &mut next);
    if choice.on {
        ui.separator();
        seen(ui, status);
    }
    (next != choice).then_some(next)
}

/// The switch, and the port listened on while it is off.
fn switch(ui: &mut Ui, choice: Choice, next: &mut Choice) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut next.on, RichText::new("Lien OSC allumé").strong());
        ui.label(RichText::new("Écoute sur le port").color(theme::TEXT_MUTED));
        let port = ui.add_enabled(!choice.on, egui::DragValue::new(&mut next.listen).range(LOWEST_PORT..=u16::MAX).clamp_existing_to_range(false));
        port.on_hover_text("8011 : là où MadMapper renvoie ce qui change, s'il n'est pas réglé autrement").on_disabled_hover_text("Éteins le lien pour changer de port");
    });
}

/// Where it sends: an address typed (taken once it reads as one) and a
/// port.
fn destination(ui: &mut Ui, choice: Choice, next: &mut Choice, typed: &mut Option<String>) {
    let mut wrong = false;
    ui.horizontal(|ui| {
        ui.label("Envoie à");
        let text = typed.get_or_insert_with(|| choice.to.ip().to_string());
        let edit = ui.add(egui::TextEdit::singleline(text).desired_width(140.0).hint_text("127.0.0.1"));
        let address = text.trim().parse::<Ipv4Addr>();
        wrong = address.is_err();
        if let (true, Ok(ip)) = (edit.lost_focus(), address) {
            next.to.set_ip(ip);
        }
        // Not being typed, the field shows the link's address, even one the
        // AI has just chosen; a text that is not an address yet stays, with
        // its warning.
        if !edit.has_focus() && !wrong {
            *typed = None;
        }
        ui.label("port");
        let mut port = choice.to.port();
        if ui.add(egui::DragValue::new(&mut port).range(1..=u16::MAX)).changed() {
            next.to.set_port(port);
        }
    });
    if wrong {
        ui.colored_label(theme::WARN, "Une adresse comme 192.168.1.20 (127.0.0.1 : cet ordinateur).");
    }
    let hint = "MadMapper écoute sur le port 8010 ou 8000 (dans ses préférences, OSC / MIDI), un autre softlight sur le port qu'il écoute (8011). Une adresse qui finit par .255 envoie à tous les ordinateurs du réseau.";
    ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT));
}

/// « Qui mène ».
fn lead(ui: &mut Ui, next: &mut Choice) {
    ui.horizontal(|ui| {
        ui.label("Qui mène :");
        ui.radio_value(&mut next.lead, Lead::Softlight, "softlight").on_hover_text("softlight envoie ; ce qui arrive est laissé de côté");
        ui.radio_value(&mut next.lead, Lead::Other, "l'autre").on_hover_text("softlight suit ce qui arrive et n'envoie rien");
        ui.radio_value(&mut next.lead, Lead::Both, "les deux").on_hover_text("chacun envoie et suit l'autre ; rien de ce qui arrive n'est renvoyé");
    });
    let said = match next.lead {
        Lead::Softlight => "softlight envoie ce qui se passe ici ; ce qui arrive ne change rien.",
        Lead::Other => "softlight suit ce qui arrive : une scène reçue se lance, une couleur reçue va à tous les projecteurs jusqu'à la scène suivante. Il n'envoie rien.",
        Lead::Both => "Chacun envoie et suit l'autre. Ce qui revient juste après avoir été envoyé (l'écho de MadMapper) est laissé de côté.",
    };
    ui.label(RichText::new(said).color(theme::TEXT_MUTED));
}

/// What is shared.
fn share(ui: &mut Ui, next: &mut Choice) {
    ui.horizontal(|ui| {
        ui.label("Partagés :");
        ui.checkbox(&mut next.share.tempo, "Tempo").on_hover_text("Le tempo reçu est laissé de côté tant que le tempo suit le son de cet ordinateur ou une horloge MIDI");
        ui.checkbox(&mut next.share.downbeat, "Premier temps").on_hover_text("Le Tap place le premier temps de la mesure ; reçu, il est placé au moment où le message arrive");
        ui.checkbox(&mut next.share.scenes, "Scènes").on_hover_text("Par leur numéro : la scène 3 ici est la scène 3 là-bas");
        ui.checkbox(&mut next.share.color, "Couleur").on_hover_text("La couleur donnée à la main (palettes, inspecteur, téléphone, manette, MIDI)");
    });
}

/// What came and went.
fn seen(ui: &mut Ui, status: &Status<'_>) {
    let counts = status.counts;
    if let Some(port) = status.listening {
        ui.label(format!("Écoute sur le port {port} : {} message(s) reçu(s), {} suivi(s), {} laissé(s) de côté ; {} envoyé(s).", counts.received, counts.applied, counts.left, counts.sent));
    }
    if let Some(last) = status.last {
        ui.label(RichText::new(format!("Dernier suivi : {last}")).color(theme::TEXT_MUTED));
    }
    if let Some(note) = status.note {
        ui.colored_label(theme::WARN, note);
    }
    if status.garbled > 0 || status.dropped > 0 {
        let text = format!("{} paquet(s) sans rien pour softlight (abîmés, ou pour un autre programme), {} perdu(s) faute de temps.", status.garbled, status.dropped);
        ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
    }
    ui.label(RichText::new("La liaison n'est pas protégée : n'importe quel ordinateur du réseau peut envoyer. Éteins le lien sur un réseau ouvert au public.").small().color(theme::TEXT_FAINT));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc::Counts;

    #[test]
    fn the_window_draws_off_and_on_and_takes_an_address_once_typed() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let status = Status { listening: Some(8011), error: Some("Le port 8011 est déjà pris"), counts: Counts { received: 3, applied: 2, left: 1, sent: 5 }, garbled: 1, dropped: 0, last: Some("scène 2 « Rouge »"), note: Some("Scène 12 reçue : le show en a 9") };
        for on in [false, true] {
            let choice = Choice { on, ..Choice::default() };
            let mut typed = None;
            let mut asked = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| asked = window_body(ui, choice, &status, &mut typed));
            output.textures_delta.clear();
            assert_eq!(asked, None, "nothing is clicked");
            assert!(drawn(&output, "127.0.0.1"), "the address shown");
        }
        let elsewhere = Choice { to: "192.168.1.20:8010".parse().unwrap(), ..Choice::default() };
        let mut typed = Some("127.0.0.1".to_owned());
        let frame = |typed: &mut Option<String>| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = window_body(ui, elsewhere, &status, typed);
            });
            output.textures_delta.clear();
            output
        };
        let _ = frame(&mut typed);
        let output = frame(&mut typed);
        assert!(drawn(&output, "192.168.1.20") && !drawn(&output, "127.0.0.1"), "an address chosen elsewhere (the AI) is shown at the next frame");
        let mut typed = Some("192.168.1.".to_owned());
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = window_body(ui, Choice::default(), &status, &mut typed);
        });
        output.textures_delta.clear();
        assert_eq!(typed.as_deref(), Some("192.168.1."), "kept while it is typed");
    }

    /// Whether `text` is drawn in `output`.
    fn drawn(output: &egui::FullOutput, text: &str) -> bool {
        output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(text)))
    }
}
