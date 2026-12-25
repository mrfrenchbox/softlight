//! Adding fixtures: a type (built in, or read from the manufacturer's GDTF
//! file), a mode, how many, their numbers, where they start in DMX, the
//! canvas tab they go to (Lyres or Fixes: it follows the type, pan or tilt
//! giving Lyres, until the user picks one) and the group they join (a new
//! one named like them, one of the tab's groups, or none).
//! They are addressed one after the other, moving to the next universe
//! when one is full, and placed in a row on the canvas. One undo step in
//! the patch. « C'est un laser » is ticked for a type named so or whose
//! GDTF file describes a laser; ticked, the dialog lists the mode's
//! channels in order, to compare with the laser's manual
//! (`laser_ui::channel_table`), and the fixtures are added as lasers,
//! marked only when the type's name does not say so (`laser.rs`). Opened from a fixture tab or the Patch view; drawn by the
//! window every frame while open.
//!
//! A fixture tab asks with `request`, which `DesignApp::draw_panels`
//! (`main.rs`) takes once the panels are drawn; the Patch view opens the
//! dialog itself. It lives in `PatchViewState::add`, and `draw_panels`
//! calls `add_dialog` every frame, on the window's thread, whatever the
//! view. Cheap: each frame only their numbers and first and last
//! addresses are worked out (`AddDialog::summary`); the fixtures (at most
//! `MAX_COUNT`) are built when added. Live locks the patch: the dialog is
//! greyed, with a hint, and cannot add.

use std::path::Path;

use egui::{Context, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Command, Fixture, FixtureId, FixtureType, Position};

use crate::model::{Kind, Show};
use crate::patch_bridge::{GroupChoice, default_group, groups_in_tab, new_group_name, unique_group_name};
use crate::theme;

/// Most fixtures added at once.
const MAX_COUNT: u32 = 512;

/// How a laser added to Fixes lies on the plan: a box of 40 by 30 cm.
const LASER_BOX: crate::model::Bar = crate::model::Bar { length: 0.4, width: 0.3, ..crate::model::Bar::DEFAULT };

/// The choices of an open add dialog, kept between frames.
#[derive(Debug, Clone)]
pub struct AddDialog {
    /// The fixture type: index in the patch's types (`patch().types`).
    fixture_type: usize,
    /// Its mode: index in that type's modes.
    mode: usize,
    /// How many fixtures (1 to `MAX_COUNT`).
    count: u32,
    /// Number of the first fixture; the others follow it.
    first_id: u32,
    /// Their name, numbered 1, 2… when there are several. Starts as the
    /// type's name.
    name: String,
    /// Whether they get DMX addresses; off, they are added unpatched.
    patched: bool,
    /// Address of the first fixture; the others follow it.
    start: Address,
    /// The canvas tab they go to.
    kind: Kind,
    /// The tab was clicked by hand: it no longer follows the type.
    tab_chosen: bool,
    /// The group picked by hand; `None` follows `default_group` (the
    /// tab's group named like the fixtures, or a new one), so renaming
    /// the fixtures renames the new group too.
    group: Option<GroupChoice>,
    /// What the last GDTF import had to say.
    warnings: Vec<String>,
    /// « C'est un laser »: follows the type chosen (its name, its GDTF
    /// file), and can be changed by hand.
    laser: bool,
}

impl AddDialog {
    /// A dialog pre-filled for a quick add: `count` fixtures of `kind`,
    /// ready to be added with one click. The user can still change
    /// anything before confirming.
    #[must_use]
    pub fn quick(patch: &sl_show::Show, kind: Kind, count: u32) -> Self {
        let mut dialog = Self::new(patch, kind);
        dialog.count = count.clamp(1, MAX_COUNT);
        dialog
    }

    /// A dialog opened from the `kind` tab: one built-in « Lyre basique »
    /// for Lyres, one « LED RGB » for Fixes, numbered after the highest
    /// number in use (101 in an empty patch), at the first free address of
    /// universe 1. Its tab then follows the type chosen.
    #[must_use]
    pub fn new(patch: &sl_show::Show, kind: Kind) -> Self {
        let next_id = patch.patch().fixtures.iter().map(|f| f.id.0).max().map_or(101, |m| m.saturating_add(1));
        let fixture_type = match kind {
            Kind::MovingHead => sl_show::builtin::MOVING_HEAD,
            Kind::LedBar => sl_show::builtin::RGB,
        };
        let start = Address { universe: 1, channel: 1 };
        let mut dialog = Self { fixture_type: 0, mode: 0, count: 1, first_id: next_id, name: String::new(), patched: true, start, kind, tab_chosen: false, group: None, warnings: Vec::new(), laser: false };
        dialog.choose_type(patch, fixture_type);
        dialog
    }

    /// The tab follows the chosen type and mode (pan or tilt: Lyres;
    /// otherwise Fixes), unless the user picked one by hand.
    fn follow_type(&mut self, patch: &sl_show::Show) {
        if self.tab_chosen {
            return;
        }
        let mode = patch.patch().types.get(self.fixture_type).and_then(|t| t.modes.get(self.mode));
        if let Some(kind) = mode.map(crate::real_types::tab_kind)
            && kind != self.kind
        {
            self.kind = kind;
            // Another tab lists other groups: back to the automatic choice.
            self.group = None;
        }
    }

    /// The tab clicked by hand: kept whatever type is chosen next.
    fn choose_tab(&mut self, kind: Kind) {
        self.tab_chosen = true;
        if kind != self.kind {
            self.kind = kind;
            self.group = None;
        }
    }

    /// The group the fixtures will join if added now.
    fn group_choice(&self, show: &Show) -> GroupChoice {
        self.group.clone().unwrap_or_else(|| default_group(show, self.kind, &self.name))
    }

    /// Takes another type: its first mode, its name, whether its name says
    /// it is a laser, and room for it.
    fn choose_type(&mut self, patch: &sl_show::Show, index: usize) {
        self.fixture_type = index;
        self.mode = 0;
        self.name = patch.patch().types.get(index).map(|t| t.name.clone()).unwrap_or_default();
        self.laser = self.named_laser(patch);
        self.find_room(patch);
        self.follow_type(patch);
    }

    /// Whether the chosen type's name says it is a laser.
    fn named_laser(&self, patch: &sl_show::Show) -> bool {
        patch.patch().types.get(self.fixture_type).is_some_and(|t| crate::laser::named(&t.manufacturer, &t.name))
    }

    /// The fixtures just added (`made`), lasers or not as ticked: marked
    /// only against what the type's name says, so a show stays as it was
    /// for a type named « laser ». A laser in Fixes is drawn as a box, not
    /// as a bar.
    fn mark(&self, show: &mut Show, patch: &sl_show::Show, made: &[usize]) {
        if self.laser != self.named_laser(patch) {
            show.set_laser(made, self.laser);
        }
        if self.laser {
            for element in show.elements.iter_mut().enumerate().filter(|(i, e)| made.contains(i) && e.kind == Kind::LedBar).map(|(_, e)| e) {
                element.bar = LASER_BOX;
            }
        }
    }

    /// DMX channels one fixture takes in the chosen mode (1 if unknown).
    fn footprint(&self, patch: &sl_show::Show) -> u16 {
        patch.patch().types.get(self.fixture_type).and_then(|t| t.modes.get(self.mode)).map_or(1, sl_show::Mode::footprint)
    }

    /// The first free start in its universe for all the fixtures, or for
    /// one if they do not all fit.
    fn find_room(&mut self, patch: &sl_show::Show) {
        let footprint = self.footprint(patch);
        let all = u16::try_from(u32::from(footprint) * self.count).unwrap_or(u16::MAX);
        if let Some(found) = patch.patch().first_free(self.start.universe, all).or_else(|| patch.patch().first_free(self.start.universe, footprint)) {
            self.start = found;
        }
    }

    /// Each fixture's start address, one after the other, moving to the
    /// next universe when one is full. Computed as it goes, nothing kept.
    fn addresses(&self, footprint: u16) -> impl Iterator<Item = Address> {
        let mut address = self.start;
        (0..self.count).map(move |_| {
            if u32::from(address.channel) + u32::from(footprint) - 1 > u32::from(sl_dmx::DMX_SLOT_COUNT) {
                address = Address { universe: address.universe.saturating_add(1), channel: 1 };
            }
            let here = address;
            address.channel = address.channel.saturating_add(footprint);
            here
        })
    }

    /// The fixtures to add: numbers, names, consecutive addresses. Built
    /// only when they are added (names are written out here).
    fn fixtures(&self, patch: &sl_show::Show) -> Vec<Fixture> {
        let footprint = self.footprint(patch);
        (0..self.count)
            .zip(self.addresses(footprint))
            .map(|(i, here)| {
                let name = if self.count > 1 { format!("{} {}", self.name, i + 1) } else { self.name.clone() };
                Fixture { id: FixtureId(self.first_id.saturating_add(i)), name, fixture_type: self.fixture_type, mode: self.mode, address: self.patched.then_some(here), position: Position::default() }
            })
            .collect()
    }

    /// Numbers and addresses of the fixtures about to be added, worked out
    /// without building them (the dialog says it every frame).
    fn summary(&self, patch: &sl_show::Show) -> String {
        let last_id = self.first_id.saturating_add(self.count.saturating_sub(1));
        let numbers = if last_id == self.first_id { format!("Numéro {}", self.first_id) } else { format!("Numéros {} à {last_id}", self.first_id) };
        let mut addresses = self.addresses(self.footprint(patch));
        let first = addresses.next();
        match (self.patched, first, addresses.last().or(first)) {
            (true, Some(a), Some(b)) => format!("{numbers}, adresses {} à {}", crate::patch_bridge::address_text(Some(a)), crate::patch_bridge::address_text(Some(b))),
            _ => format!("{numbers}, sans adresse (à patcher plus tard)"),
        }
    }
}

/// Where `request` leaves the kind asked for, in egui's temporary data.
fn request_id() -> egui::Id {
    egui::Id::new("softlight: ajouter des projecteurs")
}

/// Asks for the dialog from anywhere (a tab of the canvas), for `kind`.
pub fn request(ctx: &Context, kind: Kind) {
    ctx.data_mut(|d| d.insert_temp(request_id(), kind));
}

/// The kind asked for since the last frame, if any.
#[must_use]
pub fn take_request(ctx: &Context) -> Option<Kind> {
    ctx.data_mut(|d| {
        let kind = d.get_temp::<Kind>(request_id());
        d.remove::<Kind>(request_id());
        kind
    })
}

/// Shows the dialog while one is open, and closes it once fixtures are
/// added or its window is closed. Greyed while Live locks the patch
/// (`Show::patch_editable`), with a hint. Returns a message for the user:
/// text, and whether it is an error.
pub fn add_dialog(ctx: &Context, dialog: &mut Option<AddDialog>, show: &mut Show, patch: &mut sl_show::Show) -> Option<(String, bool)> {
    let mut current = dialog.take()?;
    let mut open = true;
    let (mut message, mut added) = (None, false);
    let editable = show.patch_editable();
    egui::Window::new("Ajouter des projecteurs").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        if !editable {
            ui.label(RichText::new(crate::edit_rules::PATCH_LOCKED).small().color(theme::TEXT_FAINT));
        }
        ui.add_enabled_ui(editable, |ui| {
            (message, added) = contents(ui, &mut current, show, patch);
        });
    });
    if open && !added {
        *dialog = Some(current);
    }
    message
}

/// The dialog's contents. Returns a message, and whether fixtures were
/// added (the dialog then closes).
fn contents(ui: &mut Ui, dialog: &mut AddDialog, show: &mut Show, patch: &mut sl_show::Show) -> (Option<(String, bool)>, bool) {
    let (mut message, mut added) = (choose_type(ui, dialog, patch), false);
    settings(ui, dialog, show, patch);
    if dialog.laser
        && let Some(mode) = patch.patch().types.get(dialog.fixture_type).and_then(|t| t.modes.get(dialog.mode))
    {
        crate::laser_ui::channel_table(ui, mode);
    }
    let group = dialog.group_choice(show);
    let joined = group_text(show, dialog.kind, &group);
    ui.label(RichText::new(format!("{} · {joined}", dialog.summary(patch))).color(theme::TEXT_MUTED));
    for warning in &dialog.warnings {
        ui.label(RichText::new(format!("{} {warning}", icon::WARNING)).small().color(theme::WARN));
    }
    ui.separator();
    // Checked again here: a click cannot get through a greyed dialog, but
    // the patch must never change in Live.
    if ui.button(format!("{} Ajouter au patch et au canevas", icon::PLUS)).clicked() && show.patch_editable() {
        let fixtures = dialog.fixtures(patch);
        let count = fixtures.len();
        message = Some(match crate::patch_bridge::add(show, patch, fixtures, dialog.kind, &group) {
            Ok(made) => {
                added = true;
                dialog.mark(show, patch, &made);
                let laser = if dialog.laser { " ; laser coupé tant que « Laser » n'est pas allumé en haut" } else { "" };
                (format!("{count} projecteur(s) ajouté(s) à l'onglet {}, {joined}{laser}", crate::patch_bridge::kind_label(dialog.kind)), false)
            }
            Err(e) => (e, true),
        });
    }
    (message, added)
}

/// "nouveau groupe « Lyre basique »", "groupe « Lyres face »", "sans groupe".
fn group_text(show: &Show, kind: Kind, group: &GroupChoice) -> String {
    match group {
        GroupChoice::New(typed) => format!("nouveau groupe « {} »", new_group_name(show, kind, typed)),
        GroupChoice::Existing(g) => show.groups.get(*g).map_or_else(|| "groupe introuvable".to_owned(), |g| format!("groupe « {} »", g.name)),
        GroupChoice::Without => "sans groupe".to_owned(),
    }
}

/// The choices under the type: mode, canvas tab, group, how many, first
/// number, name, start address.
fn settings(ui: &mut Ui, dialog: &mut AddDialog, show: &Show, patch: &sl_show::Show) {
    egui::Grid::new("ajout").num_columns(2).spacing([theme::UNIT * 2.0, theme::UNIT]).show(ui, |ui| {
        ui.label("Mode");
        let modes: &[sl_show::Mode] = patch.patch().types.get(dialog.fixture_type).map_or(&[], |t| t.modes.as_slice());
        let current = modes.get(dialog.mode).map_or_else(String::new, |m| format!("{} ({} canaux)", m.name, m.footprint()));
        let mode_before = dialog.mode;
        egui::ComboBox::from_id_salt("mode").selected_text(current).width(280.0).show_ui(ui, |ui| {
            for (index, mode) in modes.iter().enumerate() {
                ui.selectable_value(&mut dialog.mode, index, format!("{} ({} canaux)", mode.name, mode.footprint()));
            }
        });
        if dialog.mode != mode_before {
            dialog.follow_type(patch);
        }
        ui.end_row();
        ui.label("Onglet du canevas").on_hover_text("Suit le type choisi : avec pan ou tilt, Lyres ; sans, Fixes (PAR LED, gradateur, blinder, strobe). Un clic le fixe.");
        ui.horizontal(|ui| {
            for kind in [Kind::MovingHead, Kind::LedBar] {
                if ui.selectable_label(dialog.kind == kind, crate::patch_bridge::kind_label(kind)).clicked() {
                    dialog.choose_tab(kind);
                }
            }
        });
        ui.end_row();
        ui.label("Groupe");
        group_row(ui, dialog, show);
        ui.end_row();
        ui.label("Nombre");
        ui.add(egui::DragValue::new(&mut dialog.count).range(1..=MAX_COUNT));
        ui.end_row();
        ui.label("Premier numéro");
        ui.add(egui::DragValue::new(&mut dialog.first_id).range(1..=u32::MAX - MAX_COUNT));
        ui.end_row();
        ui.label("Nom");
        ui.text_edit_singleline(&mut dialog.name);
        ui.end_row();
        ui.label("Laser");
        ui.checkbox(&mut dialog.laser, "C'est un laser").on_hover_text("Un laser reste coupé tant que le bouton « Laser » de la barre du haut n'est pas allumé. Coché tout seul pour un type nommé « laser » ou un fichier GDTF de laser.");
        ui.end_row();
        address_rows(ui, dialog, patch);
    });
}

/// « Patcher », « Univers » and « Adresse de départ » (1 to 512), with the
/// channels each fixture takes from there (« 17 → 27, 11 canaux »).
fn address_rows(ui: &mut Ui, dialog: &mut AddDialog, patch: &sl_show::Show) {
    ui.label("Patcher");
    ui.checkbox(&mut dialog.patched, "Avec une adresse DMX").on_hover_text("Décoché : ajoutés sans adresse, à patcher plus tard dans la vue Patch");
    ui.end_row();
    ui.label("Univers");
    ui.add_enabled(dialog.patched, egui::DragValue::new(&mut dialog.start.universe).range(1..=u16::MAX)).on_hover_text("Univers DMX du premier projecteur : 1, 2, 3…");
    ui.end_row();
    ui.label("Adresse de départ");
    ui.horizontal(|ui| {
        ui.add_enabled(dialog.patched, egui::DragValue::new(&mut dialog.start.channel).range(1..=sl_dmx::DMX_SLOT_COUNT))
            .on_hover_text("Adresse du premier projecteur dans l'univers, de 1 à 512 ; les suivants viennent juste après");
        let footprint = dialog.footprint(patch);
        let span = crate::patch_view::span_text(dialog.patched.then_some(dialog.start), footprint);
        ui.label(RichText::new(if dialog.count > 1 { format!("{span} chacun") } else { span }).color(theme::TEXT_MUTED));
        if ui.add_enabled(dialog.patched, egui::Button::new("Première libre")).clicked() {
            dialog.find_room(patch);
        }
    });
    ui.end_row();
}

/// The group the fixtures join: a new one (its name can be typed), one of
/// the tab's groups, or none. Shown before adding, so nothing lands in a
/// group the user did not see.
fn group_row(ui: &mut Ui, dialog: &mut AddDialog, show: &Show) {
    let current = dialog.group_choice(show);
    let shown = match &current {
        GroupChoice::New(_) => "Nouveau groupe".to_owned(),
        GroupChoice::Existing(g) => show.groups.get(*g).map_or_else(|| "?".to_owned(), |g| g.name.clone()),
        GroupChoice::Without => "Aucun groupe".to_owned(),
    };
    let mut picked = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("groupe").selected_text(shown).width(170.0).show_ui(ui, |ui| {
            let new = matches!(current, GroupChoice::New(_));
            if ui.selectable_label(new, "Nouveau groupe").clicked() && !new {
                picked = Some(GroupChoice::New(unique_group_name(show, dialog.name.trim())));
            }
            for g in groups_in_tab(show, dialog.kind) {
                let Some(group) = show.groups.get(g) else { continue };
                if ui.selectable_label(current == GroupChoice::Existing(g), &group.name).clicked() {
                    picked = Some(GroupChoice::Existing(g));
                }
            }
            if ui.selectable_label(current == GroupChoice::Without, "Aucun groupe").clicked() {
                picked = Some(GroupChoice::Without);
            }
        });
        if let GroupChoice::New(name) = &current {
            let mut typed = name.clone();
            if ui.add(egui::TextEdit::singleline(&mut typed).desired_width(160.0).hint_text("nom du groupe")).changed() {
                picked = Some(GroupChoice::New(typed));
            }
        }
    });
    if picked.is_some() {
        dialog.group = picked;
    }
}

/// The type menu and the GDTF button. The button only asks: the file
/// dialog opens once the frame is drawn, and the file is read, without
/// the application's lock (`deferred.rs`); `gdtf_read` then adds the type.
///
/// The menu lists the patch's types, then the built-in ones it lacks (a
/// show saved before they existed), which join it when picked. Returns why
/// one could not, for the user.
fn choose_type(ui: &mut Ui, dialog: &mut AddDialog, patch: &mut sl_show::Show) -> Option<(String, bool)> {
    let mut refused = None;
    ui.horizontal(|ui| {
        let label = |t: &FixtureType| format!("{} — {}", t.manufacturer, t.name);
        let types = &patch.patch().types;
        let mut chosen = dialog.fixture_type;
        let mut joining = None;
        egui::ComboBox::from_id_salt("type").selected_text(types.get(chosen).map(label).unwrap_or_default()).width(320.0).show_ui(ui, |ui| {
            for (index, fixture_type) in types.iter().enumerate() {
                ui.selectable_value(&mut chosen, index, label(fixture_type));
            }
            for fixture_type in missing_built_ins(patch) {
                if ui.selectable_label(false, label(&fixture_type)).clicked() {
                    joining = Some(fixture_type);
                }
            }
        });
        if let Some(fixture_type) = joining {
            refused = take_type(dialog, patch, fixture_type).err().map(|why| (why, true));
        } else if chosen != dialog.fixture_type {
            dialog.choose_type(patch, chosen);
        }
        if ui.button(format!("{} Fichier GDTF…", icon::FILE_ARROW_DOWN)).on_hover_text("Lire le fichier .gdtf du fabricant (gdtf-share.com)").clicked() {
            crate::deferred::ask(ui.ctx(), crate::deferred::Ask::Gdtf);
        }
    });
    refused
}

/// The built-in types a patch does not have, by maker and name: those that
/// came to softlight after its show was saved. Worked out only while the
/// type menu is open.
fn missing_built_ins(patch: &sl_show::Show) -> Vec<FixtureType> {
    let has = |t: &FixtureType| patch.patch().types.iter().any(|p| p.manufacturer == t.manufacturer && p.name == t.name);
    sl_show::builtin::types().into_iter().filter(|t| !has(t)).collect()
}

/// Adds a type to the patch and picks it in the dialog.
fn take_type(dialog: &mut AddDialog, patch: &mut sl_show::Show, fixture_type: FixtureType) -> Result<(), String> {
    patch.apply(Command::AddType(fixture_type)).map_err(|e| e.to_string())?;
    dialog.choose_type(patch, patch.patch().types.len().saturating_sub(1));
    Ok(())
}

/// A GDTF file picked from the dialog was read (`read`, or why it could
/// not be): its type joins the patch and is picked in the dialog; what the
/// reader warned about is kept for the dialog. Returns the message for the
/// user: text, and whether it is an error.
pub fn gdtf_read(path: &Path, read: Result<sl_gdtf::Description, String>, dialog: &mut AddDialog, patch: &mut sl_show::Show) -> (String, bool) {
    let description = match read {
        Ok(description) => description,
        Err(e) => return (format!("{} : {e}", path.display()), true),
    };
    let name = description.fixture_type.name.clone();
    let laser = description.laser;
    match patch.apply(Command::AddType(description.fixture_type)) {
        Ok(()) => {
            dialog.choose_type(patch, patch.patch().types.len().saturating_sub(1));
            dialog.laser |= laser;
            dialog.warnings = description.warnings;
            (format!("« {name} » lu depuis {}", path.display()), false)
        }
        Err(e) => (e.to_string(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_what_adding_would_make() {
        let patch = sl_show::Show::new();
        let mut dialog = AddDialog::new(&patch, Kind::MovingHead);
        dialog.count = 60;
        dialog.start = Address { universe: 1, channel: 505 };
        let made = dialog.fixtures(&patch);
        let (first, last) = (made.first().unwrap(), made.last().unwrap());
        let address = |f: &Fixture| crate::patch_bridge::address_text(f.address);
        let expected = format!("Numéros {} à {}, adresses {} à {}", first.id.0, last.id.0, address(first), address(last));
        assert_eq!(dialog.summary(&patch), expected);
        assert_eq!(first.address, Some(Address { universe: 2, channel: 1 }), "11 channels do not fit after 505");
        dialog.count = 1;
        dialog.patched = false;
        assert_eq!(dialog.summary(&patch), format!("Numéro {}, sans adresse (à patcher plus tard)", dialog.first_id));
    }

    #[test]
    fn the_new_group_announced_is_the_one_made() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        show.groups.push(crate::model::Group { name: "Lyres".to_owned(), kind: Some(Kind::MovingHead), members: Vec::new(), locked: false });
        // « Nouveau groupe » chosen, its name left empty: named after the tab.
        let choice = GroupChoice::New(String::new());
        let announced = group_text(&show, Kind::MovingHead, &choice);
        let fixtures = AddDialog::new(&patch, Kind::MovingHead).fixtures(&patch);
        crate::patch_bridge::add(&mut show, &mut patch, fixtures, Kind::MovingHead, &choice).unwrap();
        let made = show.groups.last().map(|g| g.name.clone()).unwrap_or_default();
        assert_eq!(made, "Lyres 2", "« Lyres » is taken");
        assert_eq!(announced, format!("nouveau groupe « {made} »"));
    }

    #[test]
    fn a_show_saved_before_the_led_bars_can_still_get_them() {
        use sl_show::{Patch, ShowData, builtin};
        let older: Vec<sl_show::FixtureType> = builtin::types().into_iter().take(4).collect();
        let mut patch = sl_show::Show::from_data(ShowData { patch: Patch { types: older, fixtures: Vec::new() }, master: 1.0, ..ShowData::default() });
        let missing = missing_built_ins(&patch);
        assert_eq!(missing.len(), builtin::types().len() - 4);
        assert!(missing_built_ins(&sl_show::Show::new()).is_empty(), "a new show has them all");
        // Picked: it joins the patch, after the types fixtures refer to.
        let mut dialog = AddDialog::new(&patch, Kind::LedBar);
        take_type(&mut dialog, &mut patch, builtin::types()[builtin::LED_BAR_RGB_16].clone()).unwrap();
        assert_eq!((dialog.fixture_type, dialog.mode), (4, 0));
        assert_eq!((dialog.name.as_str(), dialog.footprint(&patch)), ("Barre LED RGB 16 pixels", 48));
        assert_eq!(dialog.kind, Kind::LedBar, "Fixes");
        assert_eq!(missing_built_ins(&patch).len(), missing.len() - 1, "not offered twice");
        patch.apply(Command::RemoveLastType).unwrap();
        assert_eq!(patch.patch().types.len(), 4);
    }

    #[test]
    fn a_laser_is_ticked_by_its_name_and_marked_only_against_it() {
        use sl_show::builtin;
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let mut dialog = AddDialog::new(&patch, Kind::LedBar);
        assert!(!dialog.laser);
        dialog.choose_type(&patch, builtin::LASER);
        assert!(dialog.laser, "« Laser DMX générique »");
        dialog.choose_type(&patch, builtin::RGB);
        assert!(!dialog.laser);
        // A type whose name does not say it, ticked by hand: marked.
        dialog.laser = true;
        let fixtures = dialog.fixtures(&patch);
        let made = crate::patch_bridge::add(&mut show, &mut patch, fixtures, dialog.kind, &GroupChoice::Without).unwrap();
        dialog.mark(&mut show, &patch, &made);
        assert_eq!(show.elements[0].laser, Some(true));
        // The built-in laser, left ticked: nothing to mark.
        dialog.choose_type(&patch, builtin::LASER);
        dialog.first_id = 900;
        let fixtures = dialog.fixtures(&patch);
        let made = crate::patch_bridge::add(&mut show, &mut patch, fixtures, dialog.kind, &GroupChoice::Without).unwrap();
        dialog.mark(&mut show, &patch, &made);
        assert_eq!(show.elements[1].laser, None);
        assert_eq!(show.elements[1].bar, LASER_BOX, "a box in Fixes, not a bar");
    }

    #[test]
    fn images_of_the_add_dialog_for_a_laser() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        let mut dialog = AddDialog::new(&patch, Kind::LedBar);
        dialog.choose_type(&patch, sl_show::builtin::LASER);
        let mut open = Some(dialog);
        crate::off_screen::picture("laser-ajout", egui::Vec2::new(760.0, 820.0), &[], |ui| {
            add_dialog(ui.ctx(), &mut open, &mut show, &mut patch);
        });
    }

    #[test]
    fn the_tab_follows_the_type_until_chosen_by_hand() {
        use sl_show::builtin;
        let patch = sl_show::Show::new();
        // From the Fixes tab: an LED RGB, in Fixes.
        let mut dialog = AddDialog::new(&patch, Kind::LedBar);
        assert_eq!((dialog.fixture_type, dialog.kind), (builtin::RGB, Kind::LedBar));
        dialog.choose_type(&patch, builtin::MOVING_HEAD);
        assert_eq!(dialog.kind, Kind::MovingHead, "pan and tilt: Lyres");
        dialog.choose_type(&patch, builtin::DIMMER);
        assert_eq!(dialog.kind, Kind::LedBar, "a dimmer: Fixes");
        // Clicked by hand: it stays, whatever the type.
        dialog.choose_tab(Kind::MovingHead);
        dialog.choose_type(&patch, builtin::RGB);
        assert_eq!(dialog.kind, Kind::MovingHead);
        // From the Patch view or Lyres: a Lyre basique, in Lyres.
        assert_eq!(AddDialog::new(&patch, Kind::MovingHead).kind, Kind::MovingHead);
    }
}
