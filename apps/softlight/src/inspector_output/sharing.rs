//! « Envoyer aussi à d'autres logiciels »: the output as a source other
//! programs read, over the network (NDI) or on this computer (Spout or
//! Syphon), and how each source is doing. Drawn under the output's screen,
//! every frame, on the window's thread; the sending is in `shared_output`.

use egui::{Color32, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_share::{BroadcastState, Way};

use crate::outputs::Output;
use crate::shared_output::{SharedStates, ways};
use crate::theme;

/// The switches of output `o`; `states`: how the sources are doing, once
/// there are some.
pub(super) fn sharing(ui: &mut Ui, o: &mut Output, video_on: bool, states: &SharedStates) {
    ui.label(RichText::new("Envoyer aussi à d'autres logiciels").color(theme::TEXT_MUTED));
    for way in Way::ALL {
        let on = match way {
            Way::Ndi => &mut o.ndi,
            Way::Local => &mut o.local,
        };
        ui.add_enabled(way.exists_here(), egui::Checkbox::new(on, title(way))).on_hover_text(help(way)).on_disabled_hover_text("Spout est fait pour Windows et Syphon pour Mac. Ici, utilise NDI : il marche aussi sur le même ordinateur.");
        if ways(o).any(|sent| sent == way) {
            let (text, color) = said(way, video_on, states.get(&(o.id, way)));
            ui.label(RichText::new(text).small().color(color));
        }
    }
}

fn title(way: Way) -> String {
    match way {
        Way::Ndi => "NDI (réseau)".to_owned(),
        Way::Local => format!("{} (cet ordinateur)", way.name()),
    }
}

const fn help(way: Way) -> &'static str {
    match way {
        Way::Ndi => "La même image que sur l'écran, avec son calage, pour MadMapper, Resolume ou OBS sur un autre ordinateur du réseau, ou sur celui-ci. Il faut NDI sur les deux (ndi.video). Tout le réseau la voit.",
        Way::Local => "La même image que sur l'écran, avec son calage, pour MadMapper, Resolume ou OBS ouverts sur cet ordinateur. Rien à installer.",
    }
}

/// What there is to say of a source, and its colour.
fn said(way: Way, video_on: bool, state: Option<&BroadcastState>) -> (String, Color32) {
    const STAY: &str = "Garde une fenêtre de softlight visible, sinon l'image se fige.";
    match state {
        _ if !video_on => (format!("{}  Prêt : part avec le bouton « Vidéo » en haut", icon::PAUSE), theme::WARN),
        None | Some(BroadcastState::Starting) => (format!("{} démarre…", way.name()), theme::TEXT_MUTED),
        Some(BroadcastState::Ready { name, watchers: Some(0) }) => (format!("{}  Visible sous le nom « {name} ». Aucun logiciel ne la lit.", icon::BROADCAST), theme::TEXT_MUTED),
        // Syphon only tells whether some program reads it.
        Some(BroadcastState::Ready { name, watchers: Some(_) }) if way == Way::Local => (format!("{}  « {name} » : lue par un autre logiciel. {STAY}", icon::BROADCAST), crate::outputs::FRAME),
        Some(BroadcastState::Ready { name, watchers: Some(count) }) => (format!("{}  « {name} » : lue par {count} logiciel{}. {STAY}", icon::BROADCAST, if *count > 1 { "s" } else { "" }), crate::outputs::FRAME),
        Some(BroadcastState::Ready { name, watchers: None }) => (format!("{}  Envoyée sous le nom « {name} ». {STAY}", icon::BROADCAST), crate::outputs::FRAME),
        Some(BroadcastState::Failed(why)) => (format!("{}  Pas d'envoi : {why}. softlight réessaie tout seul.", icon::WARNING), theme::DANGER),
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, Vec2};

    use super::*;
    use crate::outputs::OutputKind;

    fn ready(name: &str, watchers: Option<usize>) -> BroadcastState {
        BroadcastState::Ready { name: name.into(), watchers }
    }

    #[test]
    fn a_source_says_what_is_missing() {
        let text = |way, video_on, state: Option<BroadcastState>| said(way, video_on, state.as_ref()).0;
        assert!(text(Way::Ndi, false, None).contains("bouton « Vidéo »"));
        assert!(text(Way::Ndi, true, Some(BroadcastState::Failed("NDI n'est pas installé".into()))).contains("Pas d'envoi : NDI n'est pas installé."));
        assert!(text(Way::Ndi, true, Some(ready("PC (VP)", Some(0)))).contains("Aucun logiciel"));
        assert!(text(Way::Ndi, true, Some(ready("PC (VP)", Some(2)))).contains("2 logiciels."));
        assert!(text(Way::Local, true, Some(ready("VP", Some(1)))).contains("lue par un autre logiciel"));
        assert!(text(Way::Local, true, Some(ready("VP", None))).contains("Envoyée sous le nom « VP »"), "Spout does not say who reads");
    }

    #[test]
    fn images_of_the_switches() {
        let mut o = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1920, 1080));
        (o.ndi, o.local) = (true, true);
        for (name, ndi) in [("sortie-ndi-lue", ready("PC-REGIE (softlight - VP)", Some(1))), ("sortie-ndi-absent", BroadcastState::Failed("NDI n'est pas installé sur cet ordinateur (ndi.video)".into()))] {
            let states = SharedStates::from([((o.id, Way::Ndi), ndi), ((o.id, Way::Local), ready("softlight - VP", None))]);
            crate::off_screen::picture(name, Vec2::new(320.0, 170.0), &[], |ui| sharing(ui, &mut o, true, &states));
        }
    }
}
