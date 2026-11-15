//! Top bar (mode, views, tempo, master, blackout) and status bar (outputs,
//! inputs, performance, save state). Live-critical controls are large and
//! always visible; status is passive and quiet unless something is wrong.

use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::model::{Mode, Show, View};
use crate::theme;
use crate::widgets::icon_button;

/// Width of the master fader in the top bar.
const MASTER_WIDTH: f32 = 120.0;
/// Size of the blackout button: big, it is a safety control.
const BLACKOUT_SIZE: Vec2 = Vec2::new(96.0, 30.0);

/// What the file menu asks the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    New,
    Open,
    Save,
    SaveAs,
    OpenDemo,
}

/// What the top bar asks the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
    File(FileAction),
    /// The DMX output button.
    ToggleDmx,
}

/// The DMX output as the top bar shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmxState {
    Off,
    Sending,
    /// Switched on, but the sending stopped by itself.
    Failed,
}

pub fn top_bar(ui: &mut Ui, show: &mut Show, palette_open: &mut bool, dmx: DmxState) -> Option<BarAction> {
    let mut file = None;
    let mut toggle = false;
    ui.horizontal_centered(|ui| {
        ui.menu_button(icon::LIST, |ui| {
            for (label, shortcut, chosen) in [
                ("Nouveau show", "Ctrl+N", FileAction::New),
                ("Ouvrir…", "Ctrl+O", FileAction::Open),
                ("Enregistrer", "Ctrl+S", FileAction::Save),
                ("Enregistrer sous…", "Ctrl+Maj+S", FileAction::SaveAs),
            ] {
                if ui.add(egui::Button::new(label).shortcut_text(shortcut)).clicked() {
                    file = Some(chosen);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Ouvrir le show de démo").on_hover_text("Un kit, des surfaces, des sorties, des médias, des scènes et des cues pour tout essayer").clicked() {
                file = Some(FileAction::OpenDemo);
                ui.close();
            }
        });
        ui.label(
            RichText::new("softlight")
                .strong()
                .size(15.0)
                .color(theme::TEXT),
        );
        ui.add_space(theme::UNIT * 2.0);
        mode_switch(ui, show);
        ui.add_space(theme::UNIT * 2.0);
        view_tabs(ui, show);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            blackout_button(ui, show);
            ui.add_space(theme::UNIT);
            master_fader(ui, show);
            ui.add_space(theme::UNIT);
            toggle = dmx_button(ui, dmx);
            ui.add_space(theme::UNIT * 2.0);
            tempo(ui, show);
            ui.add_space(theme::UNIT * 2.0);
            if icon_button(
                ui,
                icon::MAGNIFYING_GLASS,
                "Rechercher une action (Ctrl+K)",
                *palette_open,
            )
            .clicked()
            {
                *palette_open = true;
            }
        });
    });
    if toggle { Some(BarAction::ToggleDmx) } else { file.map(BarAction::File) }
}

/// The DMX output's switch: off at launch, green while sending, red if
/// the sending stopped by itself.
fn dmx_button(ui: &mut Ui, state: DmxState) -> bool {
    let (text, fill, color, hint) = match state {
        DmxState::Off => (format!("{} DMX arrêté", icon::PAUSE), theme::BG_CARD, theme::TEXT, "Rien n'est envoyé aux projecteurs. Cliquer pour démarrer la sortie DMX (destinations : vue Interfaces)."),
        DmxState::Sending => (format!("{} DMX envoyé", icon::BROADCAST), theme::OK, theme::BG_CANVAS, "La sortie DMX est active. Cliquer pour l'arrêter : la lumière est coupée, les lyres restent en place."),
        DmxState::Failed => (format!("{} DMX EN PANNE", icon::WARNING), theme::DANGER, theme::BG_CANVAS, "La sortie s'est arrêtée toute seule : la lumière ne suit plus. Cliquer pour la redémarrer."),
    };
    ui.add(egui::Button::new(RichText::new(text).color(color)).fill(fill)).on_hover_text(hint).clicked()
}

fn mode_switch(ui: &mut Ui, show: &mut Show) {
    segmented(
        ui,
        &mut show.mode,
        &[
            (
                Mode::Edit,
                "Édition",
                "Modifier le plan, le patch et les looks (E)",
            ),
            (
                Mode::Live,
                "Live",
                "Plan verrouillé : seuls les contrôles de jeu réagissent (L)",
            ),
        ],
    );
}

fn view_tabs(ui: &mut Ui, show: &mut Show) {
    segmented(
        ui,
        &mut show.view,
        &[
            (
                View::Canvas,
                "Canevas",
                "Plan, sélection et jeu (F1 pour l'aide)",
            ),
            (
                View::Patch,
                "Patch",
                "Projecteurs, adresses et bibliothèque",
            ),
            (
                View::Outputs,
                "Interfaces",
                "Écrans, cartes réseau, nodes Art-Net et boîtiers DMX USB branchés",
            ),
        ],
    );
}

/// A row of mutually exclusive options drawn as one control.
fn segmented<T: Copy + PartialEq>(ui: &mut Ui, current: &mut T, options: &[(T, &str, &str)]) {
    egui::Frame::new()
        .fill(theme::BG_CANVAS)
        .corner_radius(CornerRadius::same(theme::RADIUS + 2))
        .inner_margin(2.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (value, label, tooltip) in options {
                    let selected = *current == *value;
                    let text = RichText::new(*label).color(if selected {
                        theme::TEXT
                    } else {
                        theme::TEXT_MUTED
                    });
                    let button = egui::Button::new(text)
                        .fill(if selected {
                            theme::BG_HOVER
                        } else {
                            Color32::TRANSPARENT
                        })
                        .min_size(Vec2::new(0.0, 24.0));
                    if ui.add(button).on_hover_text(*tooltip).clicked() {
                        *current = *value;
                    }
                }
            });
        });
}

fn tempo(ui: &mut Ui, show: &mut Show) {
    if ui
        .button("Tap")
        .on_hover_text("Taper le tempo en rythme (T)")
        .clicked()
    {
        show.bpm = (show.bpm + 0.5).min(200.0);
    }
    let beat = beat_index(ui.input(|i| i.time), show.bpm);
    for dot in (0..4).rev() {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
        let color = if dot == beat {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        ui.painter().circle_filled(rect.center(), 3.5, color);
    }
    ui.label(
        RichText::new(format!("{:.1} BPM", show.bpm))
            .monospace()
            .color(theme::TEXT),
    )
    .on_hover_text("Tempo de référence des effets et des lancements calés");
}

/// Which of the four beats of the bar is current.
fn beat_index(time: f64, bpm: f32) -> usize {
    let beats = time * f64::from(bpm) / 60.0;
    // A non-negative beat count modulo 4, always 0..=3.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let index = beats.max(0.0) as u64 % 4;
    usize::try_from(index).unwrap_or(0)
}

fn master_fader(ui: &mut Ui, show: &mut Show) {
    ui.label(
        RichText::new(format!("{:.0} %", show.master * 100.0))
            .monospace()
            .color(theme::TEXT),
    );
    ui.spacing_mut().slider_width = MASTER_WIDTH;
    ui.add(egui::Slider::new(&mut show.master, 0.0..=1.0).show_value(false))
        .on_hover_text("Master général (CC 7)");
    ui.label(RichText::new("Master").color(theme::TEXT_MUTED));
}

fn blackout_button(ui: &mut Ui, show: &mut Show) {
    let (fill, text) = if show.blackout {
        (
            theme::DANGER,
            RichText::new(format!("{}  NOIR", icon::POWER))
                .strong()
                .color(Color32::WHITE),
        )
    } else {
        (
            theme::BG_CARD,
            RichText::new(format!("{}  Noir", icon::POWER)).color(theme::DANGER),
        )
    };
    let button = egui::Button::new(text).fill(fill).min_size(BLACKOUT_SIZE);
    if ui
        .add(button)
        .on_hover_text("Noir général, passe avant tout (Ctrl+B)")
        .clicked()
    {
        show.blackout = !show.blackout;
    }
}

/// Frame-rate caps offered; None follows the screen.
pub const FPS_LIMITS: [Option<u32>; 5] = [Some(30), Some(50), Some(60), Some(120), None];

/// What is reachable, for the status bar.
#[derive(Debug, Clone, Copy)]
pub struct Links {
    /// Frames per second sent, while the DMX output is on.
    pub dmx_sending: Option<u64>,
    pub nodes: usize,
    /// The node search cannot run (port taken by another program).
    pub discovery_error: bool,
    pub usb_boxes: usize,
    /// FTDI adapters that may be DMX boxes.
    pub maybe_boxes: usize,
}

/// `file`: the save state or the last message, and its colour.
pub fn status_bar(ui: &mut Ui, show: &Show, fps: f32, limit: &mut Option<u32>, file: (&str, Color32), links: &Links) {
    ui.horizontal_centered(|ui| {
        // Details of all three: "Interfaces" view.
        match links.dmx_sending {
            Some(fps) => status(ui, theme::OK, &format!("DMX · {fps} img/s")),
            None => status(ui, theme::TEXT_FAINT, "DMX · arrêté"),
        }
        .on_hover_text("Sortie DMX vers les destinations de chaque univers (vue Interfaces)");
        let (color, text) = match (links.discovery_error, links.nodes) {
            (true, _) => (theme::DANGER, "Art-Net · recherche impossible".to_owned()),
            (false, 0) => (theme::TEXT_FAINT, "Art-Net · aucun node".to_owned()),
            (false, n) => (theme::OK, format!("Art-Net · {n} node(s)")),
        };
        status(ui, color, &text).on_hover_text("Nodes Art-Net trouvés sur le réseau (vue Interfaces). L'envoi DMX arrive avec le patch réel.");
        let (color, text) = match (links.usb_boxes, links.maybe_boxes) {
            (0, 0) => (theme::TEXT_FAINT, "USB · aucun boîtier".to_owned()),
            (0, maybe) => (theme::TEXT_MUTED, format!("USB · {maybe} adaptateur(s) série, peut-être DMX")),
            (n, _) => (theme::OK, format!("USB · {n} boîtier(s) DMX")),
        };
        status(ui, color, &text).on_hover_text("Boîtiers DMX USB branchés (vue Interfaces). L'envoi DMX par USB arrive avec leur pilote.");
        if show.midi_learn.is_some() {
            status(ui, theme::ACCENT, "MIDI · en apprentissage");
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = |l: Option<u32>| l.map_or_else(|| "Max : écran".to_owned(), |n| format!("Max : {n} img/s"));
            egui::ComboBox::from_id_salt("fps-limit")
                .selected_text(RichText::new(text(*limit)).small())
                .show_ui(ui, |ui| {
                    for option in FPS_LIMITS {
                        ui.selectable_value(limit, option, text(option));
                    }
                })
                .response
                .on_hover_text("Limite d'images par seconde : moins de calcul, carte graphique et processeur moins chargés. 60 suffit pour un projecteur ; « écran » suit la fréquence de l'écran.");
            ui.label(
                RichText::new(format!("{fps:.0} img/s"))
                    .small()
                    .color(theme::TEXT_FAINT),
            );
            ui.label(RichText::new(file.0).small().color(file.1));
            let selected = show.selection.len();
            if selected > 0 {
                ui.label(
                    RichText::new(format!("{selected} sélectionné(s)"))
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            }
        });
    });
}

fn status(ui: &mut Ui, color: Color32, text: &str) -> egui::Response {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.5, color);
        ui.label(RichText::new(text).small().color(theme::TEXT_MUTED));
        ui.add_space(theme::UNIT);
    })
    .response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beat_cycles_through_four_beats() {
        assert_eq!(beat_index(0.0, 120.0), 0);
        assert_eq!(beat_index(0.5, 120.0), 1);
        assert_eq!(beat_index(1.5, 120.0), 3);
        assert_eq!(beat_index(2.0, 120.0), 0);
    }
}
