//! The status bar: the state of the DMX output (frames per second, send
//! errors, late frames), the nodes found, and the last message.

use egui::{RichText, Ui};

use super::Message;
use crate::dmx_output::Status;
use crate::theme;

pub fn status_bar(ui: &mut Ui, status: &Status, nodes: usize, message: Option<&Message>) {
    ui.horizontal_centered(|ui| {
        let (text, color) = match status {
            Status::Off => ("Sortie DMX arrêtée".to_owned(), theme::TEXT_MUTED),
            Status::Running { frames_per_second, errors, late } => {
                let color = if *errors > 0 { theme::WARN } else { theme::OK };
                (format!("DMX : {frames_per_second} images/s · {errors} erreurs d'envoi · {late} en retard"), color)
            }
            Status::Stopped => ("La sortie DMX s'est arrêtée : la lumière ne suit plus. Redémarre-la.".to_owned(), theme::DANGER),
            Status::Failed(e) => (e.clone(), theme::DANGER),
        };
        ui.label(RichText::new(text).color(color));
        ui.separator();
        let nodes_text = match nodes {
            0 => "aucun node Art-Net trouvé".to_owned(),
            1 => "1 node Art-Net".to_owned(),
            n => format!("{n} nodes Art-Net"),
        };
        ui.label(RichText::new(nodes_text).color(theme::TEXT_MUTED));
        if let Some(message) = message {
            ui.separator();
            ui.label(RichText::new(&message.text).color(if message.error { theme::DANGER } else { theme::TEXT }));
        }
    });
}
