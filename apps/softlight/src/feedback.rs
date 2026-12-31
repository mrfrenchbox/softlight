//! The « Donner mon avis » window, opened from the ☰ menu or the palette
//! (Ctrl+K): a tester writes an idea, a problem or a trial of their gear,
//! then copies it as plain text (to paste in a message: no account needed)
//! or opens the matching GitHub form, already filled in.
//!
//! softlight sends nothing by itself, and shows everything that is joined
//! before it goes: the version and the system, and for a problem the
//! graphics card and the last lines of the errors file (`error_report`),
//! with the user's own folder written « ~ ». Never the show.
//!
//! `DesignApp::frame` calls `feedback_window` every frame on the window's
//! thread; it returns at once while closed. The errors file (256 KB at
//! most) is read once, when « Un problème » is shown. In Live, the browser
//! is not opened: it would come over the show.
//!
//! The fields' names in the address are those of the forms in
//! `.github/ISSUE_TEMPLATE/`: changing one means changing the other (a
//! test checks it).

use egui::{RichText, Ui};

use crate::theme;

/// Where the forms are.
const NEW_ISSUE: &str = "https://github.com/mrfrenchbox/softlight/issues/new";
/// Longest address given to the browser: Windows cuts the longer ones.
/// Past it the form opens empty, and the text waits in the clipboard.
const MAX_ADDRESS: usize = 2000;
/// Lines of the errors file joined, the last ones.
const ERROR_LINES: usize = 12;
/// Longest title of a ticket, in characters.
const TITLE_CHARS: usize = 60;
/// Longest text taken, in characters.
const MAX_TEXT: usize = 4000;

/// What the tester has to say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Idea,
    Problem,
    Gear,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Idea, Self::Problem, Self::Gear];

    const fn label(self) -> &'static str {
        match self {
            Self::Idea => "Une idée",
            Self::Problem => "Un problème",
            Self::Gear => "Un essai de matériel",
        }
    }

    /// Start of the ticket's title.
    const fn title(self) -> &'static str {
        match self {
            Self::Idea => "Idée",
            Self::Problem => "Problème",
            Self::Gear => "Essai",
        }
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::Idea => "J'aimerais pouvoir…",
            Self::Problem => "Ce qui s'est passé, et ce que tu faisais juste avant",
            Self::Gear => "Ce qui marche, ce qui ne marche pas",
        }
    }

    /// The form's file, and the field the text goes to.
    const fn form(self) -> (&'static str, &'static str) {
        match self {
            Self::Idea => ("1-idee.yml", "idee"),
            Self::Problem => ("2-probleme.yml", "probleme"),
            Self::Gear => ("3-essai.yml", "details"),
        }
    }
}

/// The window's state. What is written stays when the window is closed.
#[derive(Debug, Default)]
pub struct FeedbackView {
    pub open: bool,
    kind: Kind,
    text: String,
    /// The gear tried (`Kind::Gear`).
    gear: String,
    /// « Joindre » unticked: the card and the errors stay here.
    leave_out: bool,
    /// The card and the last errors, read when a problem is first shown;
    /// forgotten when the window closes.
    details: Option<String>,
    /// What the last button pressed did.
    done: Option<&'static str>,
}

/// Which button was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Copy,
    GitHub,
}

impl FeedbackView {
    /// Something to send: an empty message says nothing.
    fn ready(&self) -> bool {
        !self.text.trim().is_empty() || (self.kind == Kind::Gear && !self.gear.trim().is_empty())
    }

    /// The details that go with the message, if any.
    fn joined(&self) -> Option<&str> {
        if self.kind != Kind::Problem || self.leave_out {
            return None;
        }
        self.details.as_deref().filter(|d| !d.is_empty())
    }

    /// The whole message as plain text, for the clipboard.
    fn message(&self) -> String {
        let mut text = format!("softlight, {}\n\n", self.kind.label().to_lowercase());
        if self.kind == Kind::Gear && !self.gear.trim().is_empty() {
            text.push_str(&format!("Matériel : {}\n", self.gear.trim()));
        }
        text.push_str(self.text.trim());
        text.push_str(&format!("\n\n{}, {}", version(), system()));
        if let Some(details) = self.joined() {
            text.push_str(&format!("\n{details}"));
        }
        text
    }

    /// The form's address, filled in; and whether it holds everything.
    fn address(&self) -> (String, bool) {
        let (form, field) = self.kind.form();
        let empty = format!("{NEW_ISSUE}?template={form}");
        let mut full = empty.clone();
        let mut add = |name: &str, value: &str| full.push_str(&format!("&{name}={}", encoded(value)));
        let subject = if self.kind == Kind::Gear { self.gear.trim() } else { self.text.trim() };
        let first: String = subject.lines().next().unwrap_or_default().chars().take(TITLE_CHARS).collect();
        add("title", &format!("{} : {first}", self.kind.title()));
        add(field, self.text.trim());
        match self.kind {
            Kind::Idea => {}
            Kind::Gear => add("materiel", self.gear.trim()),
            Kind::Problem => {
                add("systeme", system());
                add("version", &version());
                if let Some(details) = self.joined() {
                    add("erreurs", details);
                }
            }
        }
        if full.len() > MAX_ADDRESS { (empty, false) } else { (full, true) }
    }
}

/// « softlight 0.1.0 (ec12cb5) »: the betas share one number, so GitHub's
/// builds also say which code they were made from.
fn version() -> String {
    let number = env!("CARGO_PKG_VERSION");
    match option_env!("GITHUB_SHA").and_then(|commit| commit.get(..7)) {
        Some(commit) => format!("softlight {number} ({commit})"),
        None => format!("softlight {number}"),
    }
}

/// The system, as the form's list names it.
const fn system() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "Mac"
    } else {
        "Linux"
    }
}

/// `text` for a web address: all but plain letters, digits and `-_.~`
/// written as `%XX`.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The card and the end of the errors file, with the user's own folder
/// (`home`), which often holds their name, written « ~ ».
fn details(card: Option<&str>, errors: &str, home: Option<&str>) -> String {
    let lines: Vec<&str> = errors.lines().filter(|l| !l.trim().is_empty()).collect();
    let last = &lines[lines.len().saturating_sub(ERROR_LINES)..];
    let mut text = card.map(|card| format!("Carte graphique : {card}")).unwrap_or_default();
    if !last.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("Dernières erreurs notées :\n");
        text.push_str(&last.join("\n"));
    }
    match home.filter(|home| home.len() > 1) {
        // An error printed with its quotes doubles Windows' separators.
        Some(home) => text.replace(&home.replace('\\', "\\\\"), "~").replace(home, "~"),
        None => text,
    }
}

/// The user's own folder, as the system names it.
fn home() -> Option<String> {
    std::env::var(if cfg!(target_os = "windows") { "USERPROFILE" } else { "HOME" }).ok()
}

impl crate::DesignApp {
    /// Draws the window when it is open, and does what its buttons ask.
    pub(crate) fn feedback_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if !self.feedback.open {
            return;
        }
        if self.feedback.kind == Kind::Problem && self.feedback.details.is_none() {
            let card = self.card_line(frame);
            // No file: nothing went wrong yet.
            let errors = std::fs::read(crate::error_report::file()).unwrap_or_default();
            self.feedback.details = Some(details(card.as_deref(), &String::from_utf8_lossy(&errors), home().as_deref()));
        }
        let browser = self.show.file_actions_allowed();
        let mut open = true;
        let mut asked = None;
        let view = &mut self.feedback;
        egui::Window::new("Donner mon avis").open(&mut open).collapsible(false).resizable(false).default_width(460.0).show(ctx, |ui| {
            asked = window_body(ui, view, browser);
        });
        view.open = open;
        if !open {
            view.details = None;
            view.done = None;
        }
        if let Some(asked) = asked {
            serve(ctx, view, asked);
        }
    }
}

/// Carries out the button pressed. The text is copied both times: a form
/// too long to be filled in is then one paste away.
fn serve(ctx: &egui::Context, view: &mut FeedbackView, asked: Asked) {
    ctx.copy_text(view.message());
    view.done = Some(match asked {
        Asked::Copy => "Copié : colle-le dans un message.",
        Asked::GitHub => {
            let (address, whole) = view.address();
            ctx.open_url(egui::OpenUrl::new_tab(address));
            if whole { "Formulaire ouvert dans le navigateur, déjà rempli : GitHub reçoit ce texte. Rien n'est publié avant ton clic là-bas." } else { "Texte trop long pour remplir le formulaire : il est copié, colle-le dedans." }
        }
    });
}

/// The window's inside. `browser`: the browser may open (not in Live).
fn window_body(ui: &mut Ui, view: &mut FeedbackView, browser: bool) -> Option<Asked> {
    let mut changed = false;
    ui.horizontal(|ui| {
        for kind in Kind::ALL {
            changed |= ui.radio_value(&mut view.kind, kind, kind.label()).changed();
        }
    });
    ui.add_space(theme::UNIT * 0.5);
    if view.kind == Kind::Gear {
        let field = egui::TextEdit::singleline(&mut view.gear).hint_text("Marque et modèle : projecteur, boîtier DMX, contrôleur…").char_limit(MAX_TEXT).desired_width(f32::INFINITY);
        changed |= ui.add(field).changed();
    }
    let field = egui::TextEdit::multiline(&mut view.text).hint_text(view.kind.hint()).char_limit(MAX_TEXT).desired_rows(5).desired_width(f32::INFINITY);
    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| changed |= ui.add(field).changed());
    if changed {
        view.done = None;
    }
    joined_section(ui, view);
    ui.add_space(theme::UNIT);
    let asked = buttons(ui, view.ready(), browser);
    ui.label(RichText::new(view.done.unwrap_or("softlight n'envoie rien tout seul. Un ticket GitHub est public et demande un compte.")).small().color(if view.done.is_some() { theme::OK } else { theme::TEXT_MUTED }));
    asked
}

/// What goes with the message, all of it in sight.
fn joined_section(ui: &mut Ui, view: &mut FeedbackView) {
    ui.label(RichText::new(format!("Joint : {}, {}", version(), system())).small().color(theme::TEXT_MUTED));
    if view.kind != Kind::Problem {
        return;
    }
    let Some(details) = view.details.as_deref().filter(|d| !d.is_empty()) else { return };
    let mut join = !view.leave_out;
    ui.checkbox(&mut join, "Joindre aussi ceci, qui aide à trouver la cause :");
    if join {
        egui::ScrollArea::vertical().id_salt("feedback-details").max_height(120.0).show(ui, |ui| {
            ui.label(RichText::new(details).small().monospace().color(theme::TEXT_MUTED));
        });
    }
    view.leave_out = !join;
}

/// « Copier le texte » and « Ouvrir sur GitHub ».
fn buttons(ui: &mut Ui, ready: bool, browser: bool) -> Option<Asked> {
    let mut asked = None;
    ui.horizontal(|ui| {
        let copy = ui.add_enabled(ready, egui::Button::new("Copier le texte"));
        if copy.on_hover_text("À coller dans un message : pas besoin de compte").on_disabled_hover_text("Écris d'abord quelques mots").clicked() {
            asked = Some(Asked::Copy);
        }
        let why = if browser { "Écris d'abord quelques mots" } else { "Pas en Live : le navigateur s'ouvrirait par-dessus le show" };
        let github = ui.add_enabled(ready && browser, egui::Button::new("Ouvrir sur GitHub"));
        if github.on_hover_text("Ouvre le formulaire déjà rempli dans le navigateur (compte GitHub nécessaire)").on_disabled_hover_text(why).clicked() {
            asked = Some(Asked::GitHub);
        }
    });
    asked
}

#[cfg(test)]
mod tests;
