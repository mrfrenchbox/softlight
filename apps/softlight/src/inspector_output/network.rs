//! « Envoyer aussi en NDI »: the output as a source of the network, and how
//! it is doing. Drawn under the output's screen, every frame, on the
//! window's thread; the sending is in `ndi_output`.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_ndi::BroadcastState;

use crate::outputs::Output;
use crate::theme;

/// The switch of output `o`; `state`: how its source is doing, once there
/// is one.
pub(super) fn network(ui: &mut Ui, o: &mut Output, video_on: bool, state: Option<&BroadcastState>) {
    ui.checkbox(&mut o.ndi, "Envoyer aussi en NDI").on_hover_text(
        "La même image que sur l'écran, avec son calage, pour MadMapper, Resolume ou OBS sur un autre ordinateur du réseau, ou sur celui-ci. Il faut NDI sur les deux (ndi.video). Tout le réseau la voit.",
    );
    if let Some((text, color)) = said(o, video_on, state) {
        ui.label(RichText::new(text).small().color(color));
    }
}

/// What there is to say of the source, and its colour.
fn said(o: &Output, video_on: bool, state: Option<&BroadcastState>) -> Option<(String, egui::Color32)> {
    if !crate::ndi_output::is_sent(o) {
        return None;
    }
    Some(match state {
        _ if !video_on => (format!("{}  NDI prêt : part avec le bouton « Vidéo » en haut", icon::PAUSE), theme::WARN),
        None | Some(BroadcastState::Starting) => ("NDI démarre…".to_owned(), theme::TEXT_MUTED),
        Some(BroadcastState::Ready { name, watchers: 0 }) => (format!("{}  Visible sous le nom « {name} ». Aucun logiciel ne la lit.", icon::BROADCAST), theme::TEXT_MUTED),
        Some(BroadcastState::Ready { name, watchers }) => (format!("{}  « {name} » : lue par {watchers} logiciel{}. Garde une fenêtre de softlight visible, sinon l'image se fige.", icon::BROADCAST, if *watchers > 1 { "s" } else { "" }), crate::outputs::FRAME),
        Some(BroadcastState::Failed(why)) => (format!("{}  Pas d'envoi : {why}. softlight réessaie tout seul.", icon::WARNING), theme::DANGER),
    })
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, Vec2};

    use super::*;
    use crate::outputs::OutputKind;

    #[test]
    fn the_source_says_what_is_missing() {
        let mut o = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1920, 1080));
        assert_eq!(said(&o, true, None), None);
        o.ndi = true;
        let text = |video_on, state: Option<BroadcastState>| said(&o, video_on, state.as_ref()).unwrap().0;
        assert!(text(false, None).contains("bouton « Vidéo »"));
        assert!(text(true, Some(BroadcastState::Failed("NDI n'est pas installé".into()))).contains("Pas d'envoi : NDI n'est pas installé."));
        assert!(text(true, Some(BroadcastState::Ready { name: "PC (VP)".into(), watchers: 0 })).contains("Aucun logiciel"));
        assert!(text(true, Some(BroadcastState::Ready { name: "PC (VP)".into(), watchers: 2 })).contains("2 logiciels."));
        o.enabled = false;
        assert_eq!(said(&o, true, None), None);
    }

    #[test]
    fn images_of_the_network_switch() {
        let mut o = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1920, 1080));
        o.ndi = true;
        for (name, state) in [
            ("sortie-ndi-lue", BroadcastState::Ready { name: "PC-REGIE (softlight - VP)".into(), watchers: 1 }),
            ("sortie-ndi-absent", BroadcastState::Failed("NDI n'est pas installé sur cet ordinateur (ndi.video)".into())),
        ] {
            crate::off_screen::picture(name, Vec2::new(320.0, 90.0), &[], |ui| network(ui, &mut o, true, Some(&state)));
        }
    }
}
