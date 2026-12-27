//! The « Performances » window: which graphics card draws and how, the
//! window's size, the frame cap, the time each part of a frame took over
//! the last second, how steadily the show is played and its DMX computed
//! (by the window's frames or by the playback thread, and the longest time
//! between two), whether softlight is the program in front (behind, a
//! driver may hold its frames back: `BEHIND_ADVICE`), and what the show
//! holds; « Copier le rapport » puts all
//! of it, as plain text, in the clipboard, to be pasted in a message.
//! Opened by a click on the « N img/s » counter of the status bar, or
//! « Performances » in the palette (Ctrl+K).
//!
//! The timing log: `SOFTLIGHT_PERF_LOG=<file>` runs softlight as a review
//! (the demonstration show, or an empty one with `SOFTLIGHT_APERCU_VUE=vide`,
//! see `capture.rs`), writes the same report to the file after a few
//! seconds and closes.
//!
//! `DesignApp::frame` (main.rs) calls `performances` and `write_perf_log`
//! once per frame, on the window's thread; both return at once when
//! nothing is asked. The card's description is read once, the first time
//! it is needed; the frames and ticks of the last second are summed up
//! once per frame shown (`facts`).

use std::fmt::Write as _;

use eframe::wgpu;
use egui::{Color32, RichText};

use crate::frame_pace::Standing;
use crate::gpu_choice;
use crate::layers::Work;
use crate::perf::{Part, Summaries, TickSummary};
use crate::theme;

/// How long « Copié » stays after the button, in seconds.
const COPIED_FOR: f64 = 2.0;
/// A time between two computations of the light, in milliseconds, from
/// which the window shows it in orange: three steps of the playback thread
/// missed, a fade starts to look stepped.
const GAP_WARN_MS: f32 = 60.0;

/// What softlight says once its frames were held back while it was behind
/// another program (`frame_pace::Standing`): the status bar's frame rate
/// says it on hover, this window and the report keep it. Measured with an
/// NVIDIA driver set to 60 frames per second for background programs:
/// 30, 20 and 15 frames per second with 1, 2 and 3 output windows, with
/// every way of showing frames; 60 again as soon as softlight is in front.
pub const BEHIND_ADVICE: &str = "softlight n'est pas au premier plan et affiche moins d'images que prévu. Certains pilotes graphiques limitent les programmes en arrière-plan, toutes leurs fenêtres ensemble : avec 3 sorties, chacune tombe à 15 images/s. \
     Pendant un spectacle, garde softlight au premier plan (un clic dans sa fenêtre), ou coupe cette limite : panneau de configuration NVIDIA, « Gérer les paramètres 3D », « Fréquence d'images max. en arrière-plan » (Background Application Max Frame Rate) sur Désactivé.";

/// One graphics card, as the report shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub kind: wgpu::DeviceType,
    pub backend: wgpu::Backend,
    /// Driver name and details, when the system gives them.
    pub driver: String,
}

impl Card {
    fn of(info: &wgpu::AdapterInfo) -> Self {
        let driver = [info.driver.trim(), info.driver_info.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" — ");
        Self { name: info.name.clone(), kind: info.device_type, backend: info.backend, driver }
    }

    /// "Name (intégrée, DirectX 12)".
    fn line(&self) -> String {
        format!("{} ({}, {})", self.name, gpu_choice::kind_label(self.kind), gpu_choice::backend_label(self.backend))
    }
}

/// How softlight draws: read once from eframe's graphics state.
#[derive(Debug, Clone)]
pub struct Graphics {
    /// The card drawing.
    pub used: Card,
    /// Every card wgpu found.
    pub available: Vec<Card>,
    pub present: wgpu::PresentMode,
    /// Frames the card may hold before showing them.
    pub latency: Option<u32>,
    /// What `SOFTLIGHT_GPU` asked for, when set.
    pub forced: Option<Forced>,
}

/// `SOFTLIGHT_GPU` as softlight found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forced {
    /// The variable's text.
    pub text: String,
    /// Whether the card drawing answers it. It does not when no card
    /// matched: the normal choice was kept.
    pub answered: bool,
}

impl Forced {
    /// What the window and the report say about the variable.
    fn line(&self) -> String {
        if self.answered {
            format!("Choix forcé par {} = {}", gpu_choice::FORCE_VAR, self.text)
        } else {
            format!("{} = {} : sans effet, aucune carte ne correspond", gpu_choice::FORCE_VAR, self.text)
        }
    }
}

impl Graphics {
    fn of(rs: &eframe::egui_wgpu::RenderState) -> Self {
        let used = Card::of(&rs.adapter.get_info());
        let forced = std::env::var(gpu_choice::FORCE_VAR).ok().and_then(|text| forced(&text, &used));
        Self {
            used,
            available: rs.available_adapters.iter().map(|a| Card::of(&a.get_info())).collect(),
            present: rs.surface_config.present_mode,
            latency: rs.surface_config.desired_maximum_frame_latency,
            forced,
        }
    }
}

/// What `SOFTLIGHT_GPU`'s text asked for and whether the card drawing
/// (`used`) answers it; `None` for an empty text, which asks nothing.
fn forced(text: &str, used: &Card) -> Option<Forced> {
    let wish = gpu_choice::parse_wish(text)?;
    Some(Forced { text: text.trim().to_owned(), answered: gpu_choice::wish_answered(&wish, used.kind, used.backend, &used.name) })
}

/// What the show holds that costs time each frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub surfaces: usize,
    pub fixtures: usize,
    /// Output windows on screen.
    pub outputs: usize,
    /// Video players decoding.
    pub players: usize,
}

/// Everything the window and the report show, gathered for one frame.
#[derive(Debug)]
pub struct Facts<'a> {
    pub graphics: Option<&'a Graphics>,
    /// The main window's inside, in physical pixels.
    pub window_px: (u32, u32),
    pub pixels_per_point: f32,
    pub fps_limit: Option<u32>,
    pub counts: Counts,
    /// Each part of a frame over the last second.
    pub timings: Summaries,
    /// Who played the show and computed its DMX over the last second.
    pub ticks: TickSummary,
    /// Whether the playback thread runs (it does, unless the system
    /// refused it at launch: the window then plays alone).
    pub thread_playing: bool,
    /// Whether the DMX output is switched on.
    pub dmx_on: bool,
    /// Frames per second its network part sends, while it runs.
    pub dmx_network_rate: Option<u64>,
    /// Whether softlight is the program in front, and whether it was held
    /// back while it was not.
    pub standing: Standing,
    /// What the last frame did with the surfaces' pictures: computed, or
    /// kept as they were.
    pub pictures: Work,
}

/// The window's state, kept by `DesignApp`.
#[derive(Debug, Default)]
pub struct PerfView {
    /// The window is shown.
    pub open: bool,
    /// The card's description, read the first time it is needed.
    graphics: Option<Graphics>,
    /// When « Copier le rapport » was last pressed.
    copied_at: Option<f64>,
}

/// The advice shown (and written in the report) for a card that will be
/// slow, if any, with its colour.
#[must_use]
pub fn advice(card: &Card) -> Option<(Color32, &'static str)> {
    match (card.kind, card.backend) {
        (wgpu::DeviceType::Cpu, _) => Some((
            theme::DANGER,
            "Aucune carte graphique n'est utilisée : le processeur dessine tout, softlight sera très lent. \
             Installez le pilote graphique du fabricant (Intel, AMD ou NVIDIA, depuis son site), redémarrez, puis relancez softlight.",
        )),
        (_, wgpu::Backend::Gl) => Some((
            theme::WARN,
            "La carte dessine en OpenGL : son pilote DirectX 12 ou Vulkan manque ou est trop ancien. \
             Mettre à jour le pilote graphique depuis le site du fabricant peut rendre softlight plus fluide.",
        )),
        _ => None,
    }
}

/// The frame cap, in words.
fn cap_text(limit: Option<u32>) -> String {
    limit.map_or_else(|| "aucun (suit l'écran)".to_owned(), |n| format!("{n} img/s"))
}

/// Whether softlight is the program in front, in words: a report measured
/// behind another program may show the driver's limit, not softlight's
/// pace.
fn standing_line(standing: Standing) -> &'static str {
    match (standing.in_front, standing.slowed) {
        (true, _) => "Premier plan : oui",
        (false, false) => "Premier plan : non (une autre application a le clavier)",
        (false, true) => "Premier plan : non (une autre application a le clavier) ; images ralenties",
    }
}

/// How steadily the show is played: ticks by the window and by the
/// playback thread over the last second, and the longest time between two.
fn playback_line(facts: &Facts<'_>) -> String {
    let ticks = facts.ticks;
    if facts.thread_playing {
        format!("Lecture : {} calcul(s)/s par la fenêtre, {} par le fil de lecture ; plus long écart : {:.0} ms", ticks.by_window, ticks.by_thread, ticks.longest_gap_ms)
    } else {
        format!("Lecture : {} calcul(s)/s par la fenêtre seule (fil de lecture indisponible) ; plus long écart : {:.0} ms", ticks.by_window, ticks.longest_gap_ms)
    }
}

/// The rate the DMX is really computed at (window and thread together),
/// and whether it is sent.
fn dmx_line(facts: &Facts<'_>) -> String {
    let sent = match (facts.dmx_on, facts.dmx_network_rate) {
        (false, _) => "sortie arrêtée".to_owned(),
        (true, Some(rate)) => format!("sortie active, réseau {rate} img/s"),
        (true, None) => "sortie active".to_owned(),
    };
    format!("DMX : calculé {} fois/s ; {sent}", facts.ticks.total())
}

/// How many surfaces had their picture computed in the last frame, and how
/// many kept the one they had (a still picture is computed once, `layers`).
fn surfaces_line(work: Work) -> String {
    format!("Surfaces : {} dessinée(s), {} gardée(s)", work.drawn, work.kept)
}

/// The plain-text report « Copier le rapport » puts in the clipboard (and
/// the timing log writes).
#[must_use]
pub fn report(facts: &Facts<'_>) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "softlight {} — rapport de performances ({} {})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    let _ = writeln!(text, "Images par seconde (dernière seconde) : {}", facts.timings.frames);
    write_graphics(&mut text, facts.graphics);
    let (w, h) = facts.window_px;
    let _ = writeln!(text, "Fenêtre : {w} × {h} pixels, {:.2} pixel(s) par point", facts.pixels_per_point);
    let _ = writeln!(text, "Plafond : {}", cap_text(facts.fps_limit));
    let _ = writeln!(text, "{}", standing_line(facts.standing));
    if facts.standing.was_slowed {
        let _ = writeln!(text, "  ATTENTION : {BEHIND_ADVICE}");
    }
    let _ = writeln!(text, "Temps par image, dernière seconde (moyenne / maximum, ms) :");
    for part in Part::ALL {
        let summary = facts.timings.of(part);
        let _ = writeln!(text, "  {} : {:.1} / {:.1}", part.label(), summary.average, summary.max);
    }
    let _ = writeln!(text, "{}", playback_line(facts));
    let _ = writeln!(text, "{}", dmx_line(facts));
    let _ = writeln!(text, "{}", surfaces_line(facts.pictures));
    let c = facts.counts;
    let _ = writeln!(text, "Contenu : {} surface(s), {} projecteur(s), {} sortie(s) affichée(s), {} lecteur(s) vidéo", c.surfaces, c.fixtures, c.outputs, c.players);
    text
}

/// The graphics part of the report.
fn write_graphics(text: &mut String, graphics: Option<&Graphics>) {
    let Some(g) = graphics else {
        let _ = writeln!(text, "Carte graphique : inconnue (pas encore lue)");
        return;
    };
    let _ = writeln!(text, "Carte graphique : {}", g.used.line());
    if !g.used.driver.is_empty() {
        let _ = writeln!(text, "  pilote : {}", g.used.driver);
    }
    if let Some((_, words)) = advice(&g.used) {
        let _ = writeln!(text, "  ATTENTION : {words}");
    }
    match &g.forced {
        Some(forced) => {
            let _ = writeln!(text, "  {}", forced.line());
        }
        None => {
            let _ = writeln!(text, "  choix forcé ({}) : non", gpu_choice::FORCE_VAR);
        }
    }
    let latency = g.latency.map_or_else(|| "par défaut".to_owned(), |n| n.to_string());
    let _ = writeln!(text, "  présentation : {} ; images en attente : {latency}", gpu_choice::present_label(g.present));
    let _ = writeln!(text, "Cartes trouvées :");
    for card in &g.available {
        let _ = writeln!(text, "  - {}", card.line());
    }
}

impl crate::DesignApp {
    /// The Performances window, when open.
    pub(crate) fn performances(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if !self.perf_view.open {
            return;
        }
        self.read_graphics(frame);
        let mut open = true;
        let mut asked = Asked { copy: false, card_videos: self.files.card_videos() };
        let now = self.show.now;
        let facts = self.facts(ctx);
        let copied = self.perf_view.copied_at.is_some_and(|t| now - t < COPIED_FOR);
        egui::Window::new("Performances").open(&mut open).collapsible(false).resizable(false).default_width(480.0).show(ctx, |ui| {
            window_body(ui, &facts, copied, &mut asked);
        });
        if asked.copy {
            ctx.copy_text(report(&facts));
            self.perf_view.copied_at = Some(now);
        }
        self.files.set_card_videos(asked.card_videos);
        self.perf_view.open = open;
    }

    /// `SOFTLIGHT_PERF_LOG`: once due, writes the report to its file. A
    /// write that fails is not taken for a written report: it is noted
    /// (`error_report`) and tried again a little later, a few times.
    pub(crate) fn write_perf_log(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let now = self.show.now;
        let Some(path) = self.capture.perf_log_due(now).map(std::path::Path::to_path_buf) else { return };
        self.read_graphics(frame);
        let text = report(&self.facts(ctx));
        match std::fs::write(&path, text) {
            Ok(()) => self.capture.perf_log_written(),
            Err(e) => {
                let last_try = self.capture.perf_log_failed(now);
                let then = if last_try { "abandon" } else { "nouvel essai dans un instant" };
                crate::error_report::note(format!("rapport de performances non écrit dans {} : {e} ({then})", path.display()));
            }
        }
    }

    /// The card drawing, on one line, for a problem reported
    /// (`feedback.rs`).
    pub(crate) fn card_line(&mut self, frame: &eframe::Frame) -> Option<String> {
        self.read_graphics(frame);
        self.perf_view.graphics.as_ref().map(|g| format!("{} {}", g.used.line(), g.used.driver).trim_end().to_owned())
    }

    fn read_graphics(&mut self, frame: &eframe::Frame) {
        if self.perf_view.graphics.is_none() {
            self.perf_view.graphics = frame.wgpu_render_state().map(Graphics::of);
        }
    }

    /// Everything shown, gathered once: the frames and the ticks of the
    /// last second are each summed up in one pass.
    fn facts(&self, ctx: &egui::Context) -> Facts<'_> {
        let pixels_per_point = ctx.pixels_per_point();
        let size = ctx.input(|i| i.viewport().inner_rect).map_or(egui::Vec2::ZERO, |r| r.size()) * pixels_per_point;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a window size in pixels
        let window_px = (size.x.round().max(0.0) as u32, size.y.round().max(0.0) as u32);
        let counts = Counts {
            surfaces: self.show.surfaces.len(),
            fixtures: self.show.elements.len(),
            outputs: crate::output_window::windows_shown(&self.show, &self.monitors),
            players: self.assets.players(),
        };
        Facts {
            graphics: self.perf_view.graphics.as_ref(),
            window_px,
            pixels_per_point,
            fps_limit: self.fps_limit,
            counts,
            timings: self.timings.summaries(self.show.now),
            ticks: self.ticks.summary(std::time::Instant::now()),
            thread_playing: self.thread_playing,
            dmx_on: self.dmx.is_on(),
            dmx_network_rate: self.dmx.network_rate(),
            standing: self.standing,
            pictures: self.layers.work(),
        }
    }
}

/// What the surfaces line means, for whoever hovers it.
const SURFACES_HINT: &str = "Une surface dont l'image ne bouge pas (image fixe, matériau ou effet sans mouvement) n'est calculée qu'une fois : son image est gardée tant que rien ne change. Une vidéo ou un matériau qui bouge est dessiné à chaque image.";

/// What the playback line means, for whoever hovers it.
const PLAYBACK_HINT: &str = "La lumière est calculée (lecture du show, puis DMX) à chaque image de la fenêtre. Quand la fenêtre est lente, cachée, retenue par un dialogue de fichier ou par l'affichage d'une sortie, le fil de lecture prend le relais toutes les 20 ms. Un écart proche de 20 ms : les fondus restent fluides, quelle que soit la vitesse de l'écran.";

/// What the « graphics card decodes » box does, for whoever hovers it.
const CARD_VIDEOS_HINT: &str = "Les vidéos plus grandes que le Full HD (4K par exemple) sont lues par la carte graphique, ce qui soulage beaucoup le processeur. Si la carte ne sait pas lire un fichier, softlight repasse tout seul par le processeur. À décocher si une vidéo 4K s'affiche mal ou reste figée. Les vidéos HAP ne sont pas concernées.";

/// What the window's buttons and boxes say after a frame.
#[derive(Debug)]
struct Asked {
    /// « Copier le rapport » was pressed.
    copy: bool,
    /// The graphics card may decode heavy videos.
    card_videos: bool,
}

/// The window's inside; what is pressed goes to `asked`.
fn window_body(ui: &mut egui::Ui, facts: &Facts<'_>, copied: bool, asked: &mut Asked) {
    graphics_section(ui, facts.graphics);
    ui.separator();
    let (w, h) = facts.window_px;
    ui.label(format!("Fenêtre : {w} × {h} pixels ({:.2} pixel(s) par point)", facts.pixels_per_point));
    ui.label(format!("Plafond : {} — mesuré : {} img/s", cap_text(facts.fps_limit), facts.timings.frames));
    if !facts.standing.in_front {
        ui.label(RichText::new(standing_line(facts.standing)).small().color(theme::TEXT_MUTED));
    }
    if facts.standing.was_slowed {
        ui.label(RichText::new(BEHIND_ADVICE).color(theme::WARN));
    }
    ui.separator();
    timings_grid(ui, facts);
    ui.separator();
    let steady = if facts.ticks.longest_gap_ms >= GAP_WARN_MS { theme::WARN } else { theme::TEXT };
    ui.label(RichText::new(playback_line(facts)).color(steady)).on_hover_text(PLAYBACK_HINT);
    ui.label(dmx_line(facts));
    ui.label(surfaces_line(facts.pictures)).on_hover_text(SURFACES_HINT);
    ui.separator();
    let c = facts.counts;
    ui.label(format!("{} surface(s), {} projecteur(s), {} sortie(s) affichée(s), {} lecteur(s) vidéo", c.surfaces, c.fixtures, c.outputs, c.players));
    ui.checkbox(&mut asked.card_videos, "La carte graphique décode les vidéos 4K").on_hover_text(CARD_VIDEOS_HINT);
    ui.add_space(theme::UNIT);
    ui.horizontal(|ui| {
        asked.copy = ui.button("Copier le rapport").on_hover_text("Met tout ce qui est affiché ici dans le presse-papiers, en texte, à coller dans un message.").clicked();
        if copied {
            ui.label(RichText::new("Copié dans le presse-papiers").color(theme::OK));
        }
    });
}

/// The card used, its warning if it will be slow, and the cards found.
fn graphics_section(ui: &mut egui::Ui, graphics: Option<&Graphics>) {
    let Some(g) = graphics else {
        ui.label("Carte graphique : pas encore lue.");
        return;
    };
    ui.label(RichText::new(&g.used.name).strong());
    ui.label(format!("Carte {} — {}", gpu_choice::kind_label(g.used.kind), gpu_choice::backend_label(g.used.backend)));
    if !g.used.driver.is_empty() {
        ui.label(RichText::new(format!("Pilote : {}", g.used.driver)).small().color(theme::TEXT_MUTED));
    }
    if let Some((color, words)) = advice(&g.used) {
        ui.label(RichText::new(words).color(color));
    }
    if let Some(forced) = &g.forced {
        ui.label(RichText::new(forced.line()).color(theme::WARN));
    }
    let latency = g.latency.map_or_else(|| "par défaut".to_owned(), |n| n.to_string());
    ui.label(RichText::new(format!("Présentation : {} ; images en attente : {latency}", gpu_choice::present_label(g.present))).small().color(theme::TEXT_MUTED));
    ui.collapsing(format!("Cartes trouvées ({})", g.available.len()), |ui| {
        for card in &g.available {
            ui.label(RichText::new(card.line()).small());
        }
    });
}

/// Average and maximum of each part of a frame over the last second.
fn timings_grid(ui: &mut egui::Ui, facts: &Facts<'_>) {
    ui.label(RichText::new("Temps par image, dernière seconde (ms)").color(theme::TEXT_MUTED));
    egui::Grid::new("perf-timings").num_columns(3).striped(true).show(ui, |ui| {
        ui.label("");
        ui.label(RichText::new("moyenne").small());
        ui.label(RichText::new("max").small());
        ui.end_row();
        for part in Part::ALL {
            let summary = facts.timings.of(part);
            ui.label(part.label());
            ui.label(format!("{:.1}", summary.average));
            ui.label(format!("{:.1}", summary.max));
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(kind: wgpu::DeviceType, backend: wgpu::Backend) -> Card {
        Card { name: "Carte".into(), kind, backend, driver: String::new() }
    }

    #[test]
    fn a_software_card_is_flagged_in_red_and_opengl_in_orange() {
        assert_eq!(advice(&card(wgpu::DeviceType::Cpu, wgpu::Backend::Dx12)).map(|(c, _)| c), Some(theme::DANGER));
        assert_eq!(advice(&card(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Gl)).map(|(c, _)| c), Some(theme::WARN));
        assert_eq!(advice(&card(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Dx12)), None);
    }

    /// Facts with nothing measured, around `graphics`.
    fn facts(graphics: &Graphics) -> Facts<'_> {
        Facts {
            graphics: Some(graphics),
            window_px: (1920, 1080),
            pixels_per_point: 1.25,
            fps_limit: Some(60),
            counts: Counts { surfaces: 3, ..Counts::default() },
            timings: Summaries::default(),
            ticks: TickSummary::default(),
            thread_playing: true,
            dmx_on: false,
            dmx_network_rate: None,
            standing: Standing::default(),
            pictures: Work::default(),
        }
    }

    #[test]
    fn the_report_says_how_many_surfaces_were_drawn_and_how_many_kept() {
        let graphics = Graphics { used: card(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Dx12), available: Vec::new(), present: wgpu::PresentMode::Fifo, latency: None, forced: None };
        let text = report(&Facts { pictures: Work { drawn: 2, kept: 5 },..facts(&graphics) });
        assert!(text.lines().any(|line| line == "Surfaces : 2 dessinée(s), 5 gardée(s)"), "{text}");
        assert_eq!(surfaces_line(Work::default()), "Surfaces : 0 dessinée(s), 0 gardée(s)");
    }

    #[test]
    fn the_report_says_when_softlight_was_held_back_behind_another_program() {
        let graphics = Graphics { used: card(wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Dx12), available: Vec::new(), present: wgpu::PresentMode::Fifo, latency: Some(2), forced: None };
        let in_front = report(&facts(&graphics));
        assert!(in_front.contains("Premier plan : oui"), "{in_front}");
        assert!(!in_front.contains("arrière-plan"), "{in_front}");
        // Behind another program, three output windows: 15 frames per second.
        let mut standing = Standing::default();
        let mut now = 0.0;
        // Three seconds of frames at each pace.
        for (in_front, fps, frames) in [(true, 60.0, 180), (false, 15.0, 45)] {
            for _ in 0..frames {
                now += 1.0 / fps;
                standing.note(in_front, Some(60), now);
            }
        }
        let behind = report(&Facts { standing, ..facts(&graphics) });
        assert!(behind.contains("Premier plan : non"), "{behind}");
        assert!(behind.contains("images ralenties"), "{behind}");
        assert!(behind.contains("Fréquence d'images max. en arrière-plan"), "{behind}");
        // Back in front, the report still says what happened.
        standing.note(true, Some(60), now + 0.02);
        let back = report(&Facts { standing, ..facts(&graphics) });
        assert!(back.contains("Premier plan : oui") && back.contains("ATTENTION : softlight n'est pas au premier plan"), "{back}");
    }

    #[test]
    fn the_report_names_the_card_the_window_and_every_part() {
        let graphics = Graphics {
            used: card(wgpu::DeviceType::Cpu, wgpu::Backend::Dx12),
            available: vec![card(wgpu::DeviceType::Cpu, wgpu::Backend::Dx12)],
            present: wgpu::PresentMode::Fifo,
            latency: Some(2),
            forced: None,
        };
        let text = report(&facts(&graphics));
        assert!(text.contains("logicielle"), "{text}");
        assert!(text.contains("ATTENTION"), "{text}");
        assert!(text.contains("DirectX 12"), "{text}");
        assert!(text.contains("1920 × 1080"), "{text}");
        assert!(text.contains("60 img/s"), "{text}");
        assert!(text.contains("3 surface(s)"), "{text}");
        for part in Part::ALL {
            assert!(text.contains(part.label()), "{}", part.label());
        }
    }

    #[test]
    fn the_report_says_who_computes_the_light_and_how_steadily() {
        let graphics = Graphics { used: card(wgpu::DeviceType::Cpu, wgpu::Backend::Dx12), available: Vec::new(), present: wgpu::PresentMode::Fifo, latency: None, forced: None };
        // A window at 2 frames per second: the thread does the rest.
        let slow = Facts { ticks: TickSummary { by_window: 2, by_thread: 47, longest_gap_ms: 22.4 }, dmx_on: true, dmx_network_rate: Some(44), ..facts(&graphics) };
        let text = report(&slow);
        assert!(text.contains("Lecture : 2 calcul(s)/s par la fenêtre, 47 par le fil de lecture ; plus long écart : 22 ms"), "{text}");
        assert!(text.contains("DMX : calculé 49 fois/s ; sortie active, réseau 44 img/s"), "{text}");
        // No thread (the system refused it), the output off.
        let alone = Facts { ticks: TickSummary { by_window: 60, by_thread: 0, longest_gap_ms: 17.0 }, thread_playing: false, ..facts(&graphics) };
        let text = report(&alone);
        assert!(text.contains("60 calcul(s)/s par la fenêtre seule (fil de lecture indisponible)"), "{text}");
        assert!(text.contains("DMX : calculé 60 fois/s ; sortie arrêtée"), "{text}");
    }

    #[test]
    fn a_forced_choice_no_card_matched_is_said_to_have_no_effect() {
        let used = Card { name: "NVIDIA GeForce RTX 3070".into(), ..card(wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Dx12) };
        let answered = forced(" DX12 ", &used).unwrap();
        assert_eq!(answered, Forced { text: "DX12".into(), answered: true });
        assert_eq!(answered.line(), "Choix forcé par SOFTLIGHT_GPU = DX12");
        let ignored = forced("radeon", &used).unwrap();
        assert!(!ignored.answered);
        assert_eq!(ignored.line(), "SOFTLIGHT_GPU = radeon : sans effet, aucune carte ne correspond");
        assert_eq!(forced("  ", &used), None, "empty: nothing asked");
        let graphics = Graphics { used, available: Vec::new(), present: wgpu::PresentMode::Fifo, latency: None, forced: Some(ignored) };
        let text = report(&facts(&graphics));
        assert!(text.contains("SOFTLIGHT_GPU = radeon : sans effet"), "{text}");
        assert!(!text.contains("choix forcé"), "{text}");
        let free = Graphics { forced: None, ..graphics };
        assert!(report(&facts(&free)).contains("choix forcé (SOFTLIGHT_GPU) : non"));
    }
}
