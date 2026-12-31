//! Top bar (file menu, mode, views, search, tempo with its source and the
//! « Auto » rotation (`tempo_menu.rs`), the Vidéo and DMX
//! switches, the « Laser » one when the show has a laser (`laser_ui.rs`),
//! master, blackout), with short labels when the window is too narrow for
//! the full ones and on two rows when even those do not fit (`bar_fit.rs`),
//! and status bar (the graphics card's warning
//! when the processor draws alone, DMX output, Art-Net nodes, USB boxes,
//! MIDI learning, frame rate and its cap, save state, selection).
//! Live-critical controls are large and always visible; status is passive
//! and quiet unless something is wrong: the frame rate turns orange while
//! softlight is held back behind another program.
//!
//! Both are drawn every frame of the main window, on its thread: `top_bar`
//! by `DesignApp::top_panel`, `status_bar` by `DesignApp::side_panels`
//! (`main.rs`). They read only what the window gathered for them
//! (`DmxState`, `Links`), so they are cheap. What needs the application
//! (file menu, DMX switch) comes back as a `BarAction`, carried out by
//! `DesignApp::draw_panels` once every panel is drawn.

use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::midi_list::assign_menu;
use crate::model::{BPM_RANGE, MidiTarget, Mode, Show, View};
use crate::theme;
use crate::widgets::icon_button;

/// Width of the master fader in the top bar.
const MASTER_WIDTH: f32 = 120.0;
/// Size of the blackout button: big, it is a safety control.
const BLACKOUT_SIZE: Vec2 = Vec2::new(96.0, 30.0);
/// Least room between the views' tabs and the controls on the right.
const MIDDLE_GAP: f32 = theme::UNIT * 2.0;

/// What the file menu (or its keys, `files.rs`) asks the application to
/// do. Carried out by `DesignApp::file_action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    /// An empty show (Ctrl+N); unsaved changes are asked about first.
    New,
    /// A show file picked in a dialog (Ctrl+O); then, if needed, the
    /// unsaved-changes question.
    Open,
    /// To the show's own file (Ctrl+S); a show never saved asks where.
    Save,
    /// To a file picked in a dialog (Ctrl+Shift+S).
    SaveAs,
    /// The demonstration show; unsaved changes are asked about first.
    OpenDemo,
}

/// What the top bar asks the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
    /// An entry of the file menu (☰).
    File(FileAction),
    /// The DMX switch was clicked: `DesignApp::toggle_dmx` switches the
    /// output off if it is on, on if it is off, whatever its health.
    ToggleDmx,
    /// « Annuler … » in the ☰ menu (`DesignApp::undo_or_redo`).
    Undo,
    /// « Refaire … » in the ☰ menu.
    Redo,
    /// « Demander avant de supprimer des projecteurs » ticked (`true`) or
    /// not in the ☰ menu (`Files::ask_before_deleting`).
    AskBeforeDeleting(bool),
    /// « Autoriser l'IA » ticked (`true`) or not in the ☰ menu
    /// (`ai_bridge::Bridge::allow`).
    AllowAi(bool),
    /// « Télécommande sur téléphone… » in the ☰ menu.
    Remote,
    /// « Lien OSC… » in the ☰ menu.
    Osc,
    /// « Donner mon avis… » in the ☰ menu.
    Feedback,
}

/// What the ☰ menu's « Annuler » and « Refaire » would undo and redo: the
/// steps' names (`History::next_undo`), `None` when there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Steps<'a> {
    /// The step Ctrl+Z undoes.
    pub undo: Option<&'a str>,
    /// The step Ctrl+Y redoes.
    pub redo: Option<&'a str>,
    /// Whether fixtures are deleted only after a question: the ☰ menu's
    /// tick, the way back from « Ne plus demander ».
    pub ask_before_deleting: bool,
    /// Whether an AI may drive the show: the ☰ menu's « Autoriser l'IA ».
    pub ai_allowed: bool,
    /// Whether the phone remote is on.
    pub remote_on: bool,
    /// The OSC link is on: its entry says so.
    pub osc_on: bool,
}

/// The ☰ menu's text for undoing or redoing a step named `label`: the
/// generic one when it has none.
#[must_use]
pub fn step_entry(verb: &str, label: Option<&str>) -> String {
    label.map_or_else(|| verb.to_owned(), |label| format!("{verb} : {label}"))
}

/// « Annuler … » and « Refaire … », greyed when there is nothing to undo
/// or redo; returns the one clicked.
fn history_entries(ui: &mut Ui, steps: Steps<'_>) -> Option<BarAction> {
    let mut asked = None;
    for (verb, label, keys, action) in [("Annuler", steps.undo, "Ctrl+Z", BarAction::Undo), ("Refaire", steps.redo, "Ctrl+Y", BarAction::Redo)] {
        let entry = egui::Button::new(step_entry(verb, label)).shortcut_text(keys);
        if ui.add_enabled(label.is_some(), entry).clicked() {
            asked = Some(action);
            ui.close();
        }
    }
    ui.separator();
    asked
}

/// The DMX output as the top bar shows it. Its button is an on/off switch
/// in every state, so the output can always be switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmxState {
    /// Switched off: nothing is sent. The state at launch.
    Off,
    /// Switched on, no part down (a USB box waiting for its plug is not a
    /// failure: the status bar counts it).
    Sending,
    /// Switched on, but a part is down: the network could not open or
    /// stopped by itself, or a box's thread ended. The rest still sends.
    Failed,
}

/// Height of the top bar's panel on one row, in points.
pub const ONE_ROW: f32 = 48.0;
/// Height of the top bar's panel on two rows (`bar_fit.rs`), in points.
pub const TWO_ROWS: f32 = 88.0;

/// Where the top bar keeps its fit (`bar_fit.rs`): one place for the
/// window, so that its panel knows its height before the bar is drawn.
fn fit_id() -> egui::Id {
    egui::Id::new("softlight-barre-du-haut")
}

/// The height of the top bar's panel this frame: two rows when even the
/// short labels did not fit on one (`DesignApp::top_panel`).
#[must_use]
pub fn top_bar_height(ctx: &egui::Context) -> f32 {
    if crate::bar_fit::read(ctx, fit_id()).two_rows { TWO_ROWS } else { ONE_ROW }
}

/// The top bar of the main window. Returns what the ☰ menu or the DMX
/// switch asked; the other controls change `show` directly, and the search
/// button opens the command palette (`palette_open`). `steps`: what the
/// menu's « Annuler » and « Refaire » would do. Its width is measured at
/// each frame: too narrow, the next frame takes the short labels, then two
/// rows (`bar_fit.rs`). On two rows, the first keeps the menu, the views
/// and what goes out (Vidéo to Noir: the blackout stays in the top right
/// corner); the second, the tempo, the guest mode and the search.
pub fn top_bar(ui: &mut Ui, show: &mut Show, (listen, sound): (&mut crate::listen::Listen, &mut crate::sound::Sound), palette_open: &mut bool, dmx: DmxState, steps: Steps<'_>) -> Option<BarAction> {
    let fit = crate::bar_fit::read(ui.ctx(), fit_id());
    let labels = Labels { short: fit.short, gap: if fit.short { theme::UNIT } else { theme::UNIT * 2.0 } };
    let (left, right, room) = (ui.max_rect().left(), ui.max_rect().right(), ui.max_rect().width());
    let (file, toggle, needed) = if fit.two_rows {
        let row = Vec2::new(room, (ui.available_height() - ui.spacing().item_spacing.y) / 2.0);
        let (tabs, file, toggle, outputs) = ui
            .allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_height(row.y);
                let (tabs, file) = left_side(ui, show, steps, labels, left);
                let out = ui.with_layout(Layout::right_to_left(Align::Center), |ui| outputs(ui, show, sound, dmx, labels));
                (tabs, file, out.inner, right - out.response.rect.left())
            })
            .inner;
        let rest = ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_height(row.y);
            tempo_side(ui, show, listen, palette_open, labels);
        });
        // What one row of short labels would take: the way back to it.
        (file, toggle, tabs + MIDDLE_GAP + outputs + labels.gap + (right - rest.response.rect.left()))
    } else {
        ui.horizontal_centered(|ui| {
            let (tabs, file) = left_side(ui, show, steps, labels, left);
            let controls = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let toggle = outputs(ui, show, sound, dmx, labels);
                ui.add_space(labels.gap);
                tempo_side(ui, show, listen, palette_open, labels);
                toggle
            });
            // Past the room, the controls on the right run over the tabs.
            (file, controls.inner, tabs + MIDDLE_GAP + right - controls.response.rect.left())
        })
        .inner
    };
    crate::bar_fit::keep(ui.ctx(), fit_id(), fit, needed, room);
    crate::laser_ui::serve(ui.ctx(), show);
    if toggle { Some(BarAction::ToggleDmx) } else { file }
}

/// The top bar's labels this frame: short or full, and the room between
/// its groups.
#[derive(Debug, Clone, Copy)]
struct Labels {
    short: bool,
    gap: f32,
}

/// The left of the top bar: the ☰ menu, the program's name (full labels
/// only), Édition / Live and the views' tabs. Returns how far it reaches
/// from the bar's left edge (`left`), and what the menu asked.
fn left_side(ui: &mut Ui, show: &mut Show, steps: Steps<'_>, labels: Labels, left: f32) -> (f32, Option<BarAction>) {
    let allowed = show.file_actions_allowed();
    let mut file = None;
    ui.menu_button(icon::LIST, |ui| {
        let step = history_entries(ui, steps);
        file = step.or(file_menu(ui, allowed).map(BarAction::File)).or(ask_entry(ui, steps.ask_before_deleting)).or(ai_entry(ui, steps.ai_allowed)).or(view_3d_entry(ui)).or(remote_entry(ui, steps.remote_on)).or(osc_entry(ui, steps.osc_on)).or(feedback_entry(ui));
    });
    if !labels.short {
        ui.label(RichText::new("softlight").strong().size(15.0).color(theme::TEXT));
    }
    ui.add_space(labels.gap);
    mode_switch(ui, show);
    ui.add_space(labels.gap);
    view_tabs(ui, show);
    (ui.min_rect().right() - left, file)
}

/// What goes out, from the right: Noir, Master, DMX, Laser, the sound's
/// menu, Vidéo. Returns whether the DMX switch was clicked.
fn outputs(ui: &mut Ui, show: &mut Show, sound: &mut crate::sound::Sound, dmx: DmxState, labels: Labels) -> bool {
    blackout_button(ui, show);
    ui.add_space(theme::UNIT);
    master_fader(ui, show, labels.short);
    ui.add_space(theme::UNIT);
    let toggle = dmx_button(ui, dmx, labels.short);
    ui.add_space(theme::UNIT * 0.5);
    crate::laser_ui::top_button(ui, show, labels.short);
    crate::sound_menu::menu_button(ui, sound, show.video_on);
    video_button(ui, show, labels.short);
    toggle
}

/// From the right: the tempo with its source and « Auto », the guest
/// mode's menu while it is on, the search (Ctrl+K).
fn tempo_side(ui: &mut Ui, show: &mut Show, listen: &mut crate::listen::Listen, palette_open: &mut bool, labels: Labels) {
    tempo(ui, show, listen, labels.short);
    ui.add_space(labels.gap);
    if show.guest_mode {
        ui.menu_button(RichText::new("Mode invité").color(theme::WARN).strong(), |ui| {
            crate::tempo_menu::preferences_section(ui, show);
        })
        .response
        .on_hover_text("Mode invité actif : la manette est restreinte. Cliquer pour régler ou désactiver.");
    }
    ui.add_space(labels.gap);
    if icon_button(ui, icon::MAGNIFYING_GLASS, "Rechercher une action (Ctrl+K)", *palette_open).clicked() {
        *palette_open = true;
    }
}

/// The entries of the ☰ menu; returns the one clicked. Live opens no file
/// dialog and changes no show (`allowed` is then off,
/// `Show::file_actions_allowed`): all but « Enregistrer » are greyed, with
/// the way out as a hint.
/// « Enregistrer » stays: a show that has its file is saved without a
/// dialog.
fn file_menu(ui: &mut Ui, allowed: bool) -> Option<FileAction> {
    let mut file = None;
    for (label, shortcut, chosen, always) in [
        ("Nouveau show", "Ctrl+N", FileAction::New, false),
        ("Ouvrir…", "Ctrl+O", FileAction::Open, false),
        ("Enregistrer", "Ctrl+S", FileAction::Save, true),
        ("Enregistrer sous…", "Ctrl+Maj+S", FileAction::SaveAs, false),
    ] {
        let entry = egui::Button::new(label).shortcut_text(shortcut);
        if ui.add_enabled(always || allowed, entry).on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED).clicked() {
            file = Some(chosen);
            ui.close();
        }
    }
    ui.separator();
    let demo = ui
        .add_enabled(allowed, egui::Button::new("Ouvrir le show de démo"))
        .on_hover_text("Un kit, des surfaces, des sorties, des médias, des scènes et des cues pour tout essayer")
        .on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED);
    if demo.clicked() {
        file = Some(FileAction::OpenDemo);
        ui.close();
    }
    file
}

/// The ☰ menu's « Demander avant de supprimer des projecteurs »: ticked
/// while the question is on; returns the new choice when clicked.
fn ask_entry(ui: &mut Ui, ask: bool) -> Option<BarAction> {
    ui.separator();
    let mut ticked = ask;
    let entry = ui.checkbox(&mut ticked, "Demander avant de supprimer des projecteurs").on_hover_text("Décoché (« Ne plus demander »), Supprimer agit aussitôt ; Ctrl+Z remet toujours les projecteurs");
    entry.changed().then_some(BarAction::AskBeforeDeleting(ticked))
}

/// The ☰ menu's « Autoriser l'IA »: unticked at every launch; returns the
/// new choice when clicked.
fn ai_entry(ui: &mut Ui, allowed: bool) -> Option<BarAction> {
    let mut ticked = allowed;
    let entry = ui.checkbox(&mut ticked, "Autoriser l'IA (Claude)").on_hover_text(AI_HINT);
    entry.changed().then_some(BarAction::AllowAi(ticked))
}

/// The ☰ menu's « Vue 3D… »: opens its window (`view_3d.rs`), no order for
/// the application.
fn view_3d_entry(ui: &mut Ui) -> Option<BarAction> {
    if ui.button("Vue 3D…").on_hover_text(crate::view_3d::TIP).clicked() {
        crate::view_3d::ask(ui.ctx());
        ui.close();
    }
    None
}

/// The ☰ menu's « Télécommande sur téléphone… »: opens its window
/// (`remote_window.rs`), ticked while phones may come.
fn remote_entry(ui: &mut Ui, on: bool) -> Option<BarAction> {
    let text = if on { "Télécommande sur téléphone (allumée)…" } else { "Télécommande sur téléphone…" };
    let clicked = ui.button(text).on_hover_text("Jouer le show depuis un téléphone ou une tablette du même Wi-Fi, sans rien installer").clicked();
    if clicked {
        ui.close();
    }
    clicked.then_some(BarAction::Remote)
}

/// The ☰ menu's « Lien OSC… »: opens its window (`osc_window.rs`), saying
/// so while the link is on.
fn osc_entry(ui: &mut Ui, on: bool) -> Option<BarAction> {
    let text = if on { "Lien OSC : MadMapper, autres PC (allumé)…" } else { "Lien OSC : MadMapper, autres PC…" };
    let clicked = ui.button(text).on_hover_text("Partager le tempo, le premier temps, les scènes et la couleur avec MadMapper ou un autre ordinateur, par le réseau").clicked();
    if clicked {
        ui.close();
    }
    clicked.then_some(BarAction::Osc)
}

/// The ☰ menu's « Donner mon avis… »: opens its window (`feedback.rs`).
fn feedback_entry(ui: &mut Ui) -> Option<BarAction> {
    ui.separator();
    let clicked = ui.button("Donner mon avis…").on_hover_text("Une idée, un problème, un essai de matériel : une phrase suffit").clicked();
    if clicked {
        ui.close();
    }
    clicked.then_some(BarAction::Feedback)
}

/// What « Autoriser l'IA » allows, on hover.
const AI_HINT: &str = "Laisse une IA (Claude Code ou Claude Desktop, branchée par sl-mcp) jouer le show : couleurs, positions, effets, palettes, médias, scènes et cues. Jamais le patch ni le plan. Elle peut déclencher le noir d'urgence, jamais le lever. Chaque réglage s'annule par Ctrl+Z. Décoché à chaque lancement.";

/// The DMX output's switch: off at launch, green while sending, red if a
/// part is down. A click always switches it on or off. `short`: « DMX »
/// alone, its icon and colour saying the state; a part down always says
/// « EN PANNE ».
fn dmx_button(ui: &mut Ui, state: DmxState, short: bool) -> bool {
    let (text, fill, color, hint) = match state {
        DmxState::Off => (format!("{} {}", icon::PAUSE, if short { "DMX" } else { "DMX arrêté" }), theme::BG_CARD, theme::TEXT, "Rien n'est envoyé aux projecteurs. Cliquer pour démarrer la sortie DMX (destinations : vue Interfaces)."),
        DmxState::Sending => (format!("{} {}", icon::BROADCAST, if short { "DMX" } else { "DMX envoyé" }), theme::OK, theme::BG_CANVAS, "La sortie DMX est active. Cliquer pour l'arrêter : la lumière est coupée, les lyres restent en place."),
        DmxState::Failed => (
            format!("{} DMX EN PANNE", icon::WARNING),
            theme::DANGER,
            theme::BG_CANVAS,
            "Une partie de la sortie ne suit plus (réseau ou boîtier USB) ; le reste envoie toujours. La vue Interfaces dit laquelle et permet de relancer le réseau. Cliquer pour arrêter toute la sortie : la lumière est coupée.",
        ),
    };
    ui.add(egui::Button::new(RichText::new(text).color(color)).fill(fill)).on_hover_text(hint).clicked()
}

/// The video outputs' switch, next to the DMX one: off at launch (no
/// output takes over a screen by surprise), green while outputs are shown
/// on their screens, orange when on but no output has a screen yet.
/// `short`: « Vidéo » alone, its icon and colour saying the state.
fn video_button(ui: &mut Ui, show: &mut Show, short: bool) {
    let shown = crate::outputs::outputs_sent(show);
    let said = |full: &str| if short { "Vidéo".to_owned() } else { full.to_owned() };
    let (text, fill, color, hint) = match (show.video_on, shown) {
        (false, _) => (format!("{} {}", icon::PAUSE, said("Vidéo arrêtée")), theme::BG_CARD, theme::TEXT, "Aucune sortie n'est affichée sur les écrans. Cliquer pour envoyer chaque sortie sur son écran (écran choisi dans l'inspecteur de la sortie, onglet Sorties)."),
        (true, 0) => (format!("{} {}", icon::WARNING, said("Vidéo : aucun écran")), theme::WARN, theme::BG_CANVAS, "La vidéo est envoyée, mais aucune sortie n'a d'écran : choisis-en un dans l'inspecteur d'une sortie (onglet Sorties), ou envoie-la à un autre logiciel. Cliquer pour arrêter."),
        (true, _) => (format!("{} {}", icon::PROJECTOR_SCREEN, said("Vidéo envoyée")), theme::OK, theme::BG_CANVAS, "Les sorties sont affichées sur leurs écrans, ou envoyées à d'autres logiciels. Cliquer pour les arrêter (Échap sur une sortie retire celle-ci seulement)."),
    };
    let hint = if show.video_on && shown > 0 { format!("{hint}\n{shown} sortie(s) affichée(s).") } else { hint.to_owned() };
    let button = ui.add(egui::Button::new(RichText::new(text).color(color)).fill(fill)).on_hover_text(hint);
    if button.clicked() {
        show.video_on = !show.video_on;
    }
    assign_menu(&button, show, MidiTarget::video);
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

/// The tempo: Tap (also the T key, or a MIDI pad), four beat dots, the
/// BPM, typed or dragged (20 to 300), read-only while a MIDI clock or the
/// sound sets it; then the source's menu and the « Auto » button.
/// `short`: the source's name alone, the rest on hover.
fn tempo(ui: &mut Ui, show: &mut Show, listen: &mut crate::listen::Listen, short: bool) {
    let tap = ui
        .button("Tap")
        .on_hover_text("Tape en rythme (touche T) : le tempo suit tes 8 derniers appuis, le dernier est le premier temps de la mesure. Clic droit : l'assigner à un pad MIDI.");
    if tap.clicked() {
        show.tap(show.now);
    }
    assign_menu(&tap, show, MidiTarget::tap);
    let beat = beat_index(show.beat_clock);
    for dot in (0..4).rev() {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
        let color = if dot == beat {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        ui.painter().circle_filled(rect.center(), 3.5, color);
    }
    if show.tempo.clock_followed {
        ui.label(RichText::new(format!("{:.1} BPM · horloge", show.bpm)).monospace().color(theme::OK))
            .on_hover_text("Le tempo suit l'horloge MIDI (vue Interfaces). Le Tap reprend la main dès qu'elle s'arrête.");
    } else if show.tempo.sound_followed {
        ui.label(RichText::new(format!("{:.1} BPM · son", show.bpm)).monospace().color(theme::OK))
            .on_hover_text("Le tempo suit le son (menu à côté). Le Tap place le premier temps de la mesure ; pour saisir le tempo, choisir « Manuel ».");
    } else {
        let mut bpm = show.bpm;
        let typed = ui
            .add(egui::DragValue::new(&mut bpm).range(BPM_RANGE).speed(0.1).fixed_decimals(1).suffix(" BPM"))
            .on_hover_text("Tempo de référence des effets et des lancements calés : clique pour le taper (20 à 300), glisse pour l'ajuster");
        if typed.changed() {
            show.set_bpm(bpm);
        }
    }
    if !show.tempo.clock_followed {
        octave_buttons(ui, show, listen);
    }
    // Indicateur de la source de tempo actuelle (visible sans ouvrir le menu)
    let source_label = match listen.choice.source {
        sl_beat::Source::Manual => "Manuel",
        sl_beat::Source::Computer => "Son du PC",
        sl_beat::Source::Input => "Entrée son",
    };
    let device_part = listen.choice.device.as_ref()
        .map_or_else(|| "".to_owned(), |d| format!(" · {}", d));
    let full = format!("Tempo : {source_label}{device_part}");
    let label = ui.label(RichText::new(if short { source_label } else { &full }).small().color(theme::TEXT_MUTED));
    if short {
        label.on_hover_text(full);
    }
    ui.separator();
    crate::tempo_menu::menu_button(ui, show, listen);
    crate::tempo_menu::auto_button(ui, show);
}

/// « ÷2 » and « ×2 »: the tempo counted twice slower or faster. Drawn in
/// the top bar's right-to-left row, so « ÷2 » shows first.
fn octave_buttons(ui: &mut Ui, show: &mut Show, listen: &mut crate::listen::Listen) {
    for (label, times, hint) in [
        ("×2", 2.0, "Deux fois plus vite. Quand le tempo suit le son, softlight garde ce choix : il ne passe jamais seul au double ni à la moitié."),
        ("÷2", 0.5, "Deux fois plus lent. Quand le tempo suit le son, softlight garde ce choix : il ne passe jamais seul au double ni à la moitié."),
    ] {
        let possible = BPM_RANGE.contains(&(show.bpm * times));
        if ui.add_enabled(possible, egui::Button::new(label).small()).on_hover_text(hint).clicked() {
            listen.scale_tempo(show, times, std::time::Instant::now());
        }
    }
}

/// Which of the four beats of the bar is current, on the show's beat clock
/// (`Show::beat_clock`), the one effects and timelines follow.
fn beat_index(beats: f64) -> usize {
    // A non-negative beat count modulo 4, always 0..=3.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let index = beats.max(0.0) as u64 % 4;
    usize::try_from(index).unwrap_or(0)
}

/// The master: its level, its fader, and « Master » unless `short`.
fn master_fader(ui: &mut Ui, show: &mut Show, short: bool) {
    ui.label(
        RichText::new(format!("{:.0} %", show.master * 100.0))
            .monospace()
            .color(theme::TEXT),
    );
    ui.spacing_mut().slider_width = MASTER_WIDTH;
    let fader = ui
        .add(egui::Slider::new(&mut show.master, 0.0..=1.0).show_value(false))
        .on_hover_text(show.midi_for("master").map_or_else(|| "Master général (clic droit : l'assigner au MIDI)".to_owned(), |c| format!("Master général · {c}")));
    assign_menu(&fader, show, MidiTarget::master);
    if !short {
        ui.label(RichText::new("Master").color(theme::TEXT_MUTED));
    }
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
    let button = ui.add(button).on_hover_text("Noir général, passe avant tout (Ctrl+B)");
    if button.clicked() {
        show.blackout = !show.blackout;
    }
    assign_menu(&button, show, MidiTarget::blackout);
}

/// Frame-rate caps offered; None follows the screen.
pub const FPS_LIMITS: [Option<u32>; 5] = [Some(30), Some(50), Some(60), Some(120), None];

/// The DMX output as the status bar shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmxLink {
    /// Switched off: at launch, or by the user.
    Off,
    /// Sending. `rate`: the network part's frames per second (none when it
    /// is not needed); `failing`: packets refused during the last second.
    Sending { rate: Option<u64>, failing: bool },
    /// Switched on, but a part is down (details in the Interfaces view).
    Down,
}

impl DmxLink {
    /// From the output's switch, its health and the network part's state.
    #[must_use]
    pub const fn of(on: bool, healthy: bool, status: &crate::dmx_output::Status) -> Self {
        match (on, healthy, status) {
            (false, ..) => Self::Off,
            (true, false, _) => Self::Down,
            (true, true, crate::dmx_output::Status::Running { frames_per_second, failing, .. }) => Self::Sending { rate: Some(*frames_per_second), failing: *failing },
            (true, true, _) => Self::Sending { rate: None, failing: false },
        }
    }

    fn text(self) -> (Color32, String) {
        match self {
            Self::Off => (theme::TEXT_FAINT, "DMX · arrêté".to_owned()),
            Self::Sending { rate: Some(rate), failing: false } => (theme::OK, format!("DMX · {rate} img/s")),
            Self::Sending { rate: Some(rate), failing: true } => (theme::WARN, format!("DMX · {rate} img/s · erreurs d'envoi")),
            Self::Sending { rate: None, .. } => (theme::OK, "DMX · envoyé".to_owned()),
            Self::Down => (theme::DANGER, "DMX · en panne".to_owned()),
        }
    }
}

/// What is reachable, and what softlight has to say of its own drawing,
/// for the status bar. Built every frame by `DesignApp::links`, from the
/// DMX output's state, what the background threads last found, the card
/// softlight draws with and its pace.
#[derive(Debug, Clone, Copy)]
pub struct Links {
    /// The DMX output: switch, health and network rate.
    pub dmx: DmxLink,
    /// Art-Net nodes heard from recently.
    pub nodes: usize,
    /// The node search cannot run (port taken by another program).
    pub discovery_error: bool,
    /// USB boxes recognised for sure as DMX boxes.
    pub usb_boxes: usize,
    /// FTDI adapters that may be DMX boxes.
    pub maybe_boxes: usize,
    /// Boxes the DMX output sends to that are not sending (unplugged, a
    /// driver missing…): details in the Interfaces view.
    pub usb_waiting: usize,
    /// What to say of the graphics card for as long as softlight runs
    /// (`gpu_choice::StartSettings::warning`: the processor draws alone).
    pub card_warning: Option<&'static str>,
    /// softlight is behind another program and shows clearly fewer frames
    /// than it should (`frame_pace::Standing::slowed`).
    pub slowed_behind: bool,
    /// The AI bridge: off, waiting, or connected (`ai_bridge::Status`).
    pub ai: crate::ai_bridge::Status,
}

/// The status bar along the bottom of the main window: the graphics
/// card's warning if there is one, the DMX output, Art-Net nodes, USB
/// boxes, MIDI learning and the AI on the left; the frame-rate cap (`limit`,
/// changed by its menu), the frame rate measured (`fps`), the file and the
/// selection count on the right.
/// `file`: the save state or the last message, and its colour. Returns
/// whether the frame rate or the card's warning was clicked (it opens the
/// Performances window).
pub fn status_bar(ui: &mut Ui, show: &Show, fps: f32, limit: &mut Option<u32>, file: (&str, Color32), links: &Links) -> bool {
    let mut performances = false;
    ui.horizontal_centered(|ui| {
        // First, so a narrow window never hides it.
        if let Some(warning) = links.card_warning {
            performances |= card_warning(ui, warning);
        }
        // Details of all three: "Interfaces" view.
        let (color, text) = links.dmx.text();
        status(ui, color, &text).on_hover_text("Sortie DMX vers les destinations de chaque univers (vue Interfaces)");
        let (color, text) = match (links.discovery_error, links.nodes) {
            (true, _) => (theme::DANGER, "Art-Net · recherche impossible".to_owned()),
            (false, 0) => (theme::TEXT_FAINT, "Art-Net · aucun node".to_owned()),
            (false, n) => (theme::OK, format!("Art-Net · {n} node(s)")),
        };
        status(ui, color, &text).on_hover_text("Nodes Art-Net trouvés sur le réseau (vue Interfaces). Un univers part vers un node par « + Destination ».");
        let (color, text) = match (links.usb_waiting, links.usb_boxes, links.maybe_boxes) {
            (waiting @ 1.., ..) => (theme::WARN, format!("USB · {waiting} boîtier(s) en attente")),
            (0, 0, 0) => (theme::TEXT_FAINT, "USB · aucun boîtier".to_owned()),
            (0, 0, maybe) => (theme::TEXT_MUTED, format!("USB · {maybe} adaptateur(s) FTDI, sans doute DMX")),
            (0, n, _) => (theme::OK, format!("USB · {n} boîtier(s) DMX")),
        };
        status(ui, color, &text).on_hover_text("Boîtiers DMX USB branchés et leur état (vue Interfaces) : un univers part vers un boîtier par « + Destination ».");
        if show.midi_learn.is_some() {
            status(ui, theme::ACCENT, "MIDI · en apprentissage");
        }
        if let Some((color, text, hint)) = ai_status(links.ai) {
            status(ui, color, text).on_hover_text(hint);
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
            let (rate, hint) = frame_rate_text(fps, links.slowed_behind);
            let rate = egui::Label::new(rate.small()).sense(Sense::click());
            performances |= ui.add(rate).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(hint).clicked();
            let selected = show.selection.len();
            if selected > 0 {
                ui.label(
                    RichText::new(format!("{selected} sélectionné(s)"))
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            }
            // Last, in the room left: a long message is cut, whole on hover,
            // instead of being written over the lights on the left.
            ui.add(egui::Label::new(RichText::new(file.0).small().color(file.1)).truncate());
        });
    });
    performances
}

/// The AI's light in the status bar: nothing while « Autoriser l'IA » is
/// unticked.
const fn ai_status(ai: crate::ai_bridge::Status) -> Option<(Color32, &'static str, &'static str)> {
    use crate::ai_bridge::Status;
    match ai {
        Status::Off => None,
        Status::Waiting => Some((theme::TEXT_FAINT, "IA · en attente", "« Autoriser l'IA » est coché (menu ☰) : aucune IA n'est branchée pour l'instant.")),
        Status::Connected(_) => Some((theme::ACCENT, "IA connectée", "Une IA peut jouer le show ; chacune de ses actions s'affiche ici. Décocher « Autoriser l'IA » (menu ☰) la coupe aussitôt.")),
    }
}

/// The frame rate as the status bar writes it, and what hovering it says.
/// Quiet as a rule; orange, with the reason, while softlight is held back
/// behind another program.
fn frame_rate_text(fps: f32, slowed_behind: bool) -> (RichText, &'static str) {
    if slowed_behind {
        (RichText::new(format!("{} {fps:.0} img/s · arrière-plan", icon::WARNING)).color(theme::WARN), crate::perf_window::BEHIND_ADVICE)
    } else {
        (RichText::new(format!("{fps:.0} img/s")).color(theme::TEXT_FAINT), "Performances : carte graphique, temps par image, rapport à copier")
    }
}

/// The warning about the graphics card (the processor draws alone), in
/// one line. Returns whether it was clicked: the Performances window says
/// more.
fn card_warning(ui: &mut Ui, warning: &str) -> bool {
    let label = egui::Label::new(RichText::new(format!("{} {warning}", icon::WARNING)).small().color(theme::WARN)).sense(Sense::click());
    let clicked = ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Cliquer pour ouvrir Performances : la carte utilisée et ce qu'il faut installer.").clicked();
    ui.add_space(theme::UNIT);
    clicked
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
mod tests;
