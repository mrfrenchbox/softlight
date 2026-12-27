//! « Fiche », the first section of the fixtures' inspector (sketch chosen
//! by the user on 26 December 2026): what the selected fixtures are and
//! where they are in DMX, changed in place. One fixture: its name (on the
//! plan and in the lists at each letter), its type, its mode, its address,
//! the channels it takes and the switches to push up on it. Several: each
//! type with its mode, given to all those of that type, and « Adresser à
//! la suite » from a start. « Localiser » makes them flash on the plan, in
//! Live too; the rest waits for Édition (`Show::patch_editable`).
//!
//! A mode or an address that does not fit changes nothing: the card says
//! what is in the way and offers the first free place, « Le mettre en
//! 1.052 » or « Ne rien changer » (`question.rs`). The changes themselves,
//! the plan and the patch together: `fixture_change.rs`.
//!
//! `card` is drawn by `inspector_fixtures::section_body` every frame the
//! section is open, on the window's thread. What is typed or waits for an
//! answer is kept in egui's memory (UI state only).

use egui::{Id, RichText, Ui};
use egui_phosphor::regular as icon;
use sl_show::{Address, Fixture, FixtureId, FixtureType, Mode, Patch};

use crate::fixture_change::{self, MAX_NAME, Wanted, mode_text, place_text};
use crate::model::Show;
use crate::patch_view::{address, dip};
use crate::theme;
use crate::widgets::LABEL_WIDTH;
use question::Question;

mod question;

/// What a change of mode keeps, said by its menu.
const MODE_TIP: &str = "Changer de mode garde le projecteur à sa place sur le plan, dans ses groupes, ses scènes et ses cues ; les réglages que le nouveau mode n'a pas sont oubliés, et Ctrl+Z les rend.";

/// The card of the `selected` fixtures.
pub fn card(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, selected: &[usize]) {
    let editable = show.patch_editable();
    if !editable {
        ui.label(RichText::new(crate::edit_rules::PATCH_LOCKED).small().color(theme::TEXT_FAINT));
    }
    if let [index] = *selected {
        name_row(ui, show, patch, index, editable);
    }
    let ids = in_patch(show, patch.patch(), selected);
    let question = Question::waiting(ui, patch, &ids).filter(|_| editable);
    let mut asked = None;
    for batch in by_type(patch.patch(), &ids) {
        asked = type_rows(ui, &batch, selected.len(), question.as_ref(), editable).or(asked);
    }
    let place = match ids[..] {
        [] => None,
        [id] => patch.patch().fixture(id).and_then(|fixture| place_of_one(ui, patch.patch(), fixture, question.is_none(), editable)),
        _ => place_of_several(ui, patch.patch(), &ids, editable),
    };
    asked = place.or(asked);
    if let Some(question) = &question {
        match question.ask(ui) {
            Some(true) => asked = question.instead(),
            Some(false) => Question::forget(ui),
            None => {}
        }
    }
    off_patch_line(ui, show, patch.patch(), selected);
    if ui.button(format!("{}  Localiser", icon::CROSSHAIR)).on_hover_text("Faire clignoter sur le plan").clicked() {
        crate::fixture_menu::locate(ui.ctx(), show, selected.iter().copied());
    }
    if let Some(wanted) = asked {
        match fixture_change::change(show, patch, &wanted) {
            Ok(()) => Question::forget(ui),
            Err(refusal) => Question::keep(ui, patch, ids, wanted, refusal),
        }
    }
}

/// A row of the card: its name in the label column, then what `add` draws.
fn row<T>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> T) -> T {
    ui.horizontal(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)));
        add(ui)
    })
    .inner
}

/// The numbers the `selected` fixtures have in the patch, in order, each
/// once.
fn in_patch(show: &Show, patch: &Patch, selected: &[usize]) -> Vec<FixtureId> {
    let mut ids: Vec<FixtureId> = selected.iter().filter_map(|i| show.elements.get(*i)?.fixture).map(FixtureId).filter(|id| patch.fixture(*id).is_some()).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// What is typed in the name's field, as it is typed (« Cour  » with its
/// space), and the name an emptied field goes back to.
#[derive(Debug, Clone)]
struct Typed {
    before: String,
    text: String,
}

/// « Nom »: canvas fixture `index`'s, changed at each letter.
fn name_row(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, index: usize, editable: bool) {
    let Some(name) = show.elements.get(index).map(|e| e.name.clone()) else { return };
    let id = Id::new(("fiche-nom", index));
    let mut typed = ui.data(|d| d.get_temp::<Typed>(id)).unwrap_or_else(|| Typed { before: name.clone(), text: name });
    let field = egui::TextEdit::singleline(&mut typed.text).id(id).char_limit(MAX_NAME).desired_width(f32::INFINITY);
    let changed = row(ui, "Nom", |ui| ui.add_enabled(editable, field).changed());
    if changed {
        let name = if typed.text.trim().is_empty() { &typed.before } else { &typed.text };
        fixture_change::rename(show, patch, index, name);
    }
    if ui.memory(|m| m.has_focus(id)) {
        ui.data_mut(|d| d.insert_temp(id, typed));
    } else {
        ui.data_mut(|d| d.remove::<Typed>(id));
    }
}

/// The selected fixtures of one type, in number order.
struct Batch<'a> {
    /// The type, `None` when the patch has none for them.
    kind: Option<&'a FixtureType>,
    fixtures: Vec<&'a Fixture>,
}

impl Batch<'_> {
    /// Their numbers.
    fn ids(&self) -> Vec<FixtureId> {
        self.fixtures.iter().map(|f| f.id).collect()
    }

    /// The mode they are all in, if it is one.
    fn mode(&self) -> Option<usize> {
        let first = self.fixtures.first()?.mode;
        self.fixtures.iter().all(|f| f.mode == first).then_some(first)
    }
}

/// These fixtures type by type, in the order of each type's first one.
fn by_type<'a>(patch: &'a Patch, ids: &[FixtureId]) -> Vec<Batch<'a>> {
    let mut batches: Vec<(usize, Batch<'a>)> = Vec::new();
    for fixture in ids.iter().filter_map(|id| patch.fixture(*id)) {
        match batches.iter_mut().find(|(ty, _)| *ty == fixture.fixture_type) {
            Some((_, batch)) => batch.fixtures.push(fixture),
            None => batches.push((fixture.fixture_type, Batch { kind: patch.types.get(fixture.fixture_type), fixtures: vec![fixture] })),
        }
    }
    batches.into_iter().map(|(_, batch)| batch).collect()
}

/// « Type » and « Mode » of one type among the `selected` fixtures; the
/// mode shown is the one asked while its question waits. Returns the mode
/// picked, for all of them.
fn type_rows(ui: &mut Ui, batch: &Batch<'_>, selected: usize, question: Option<&Question>, editable: bool) -> Option<Wanted> {
    let name = batch.kind.map_or_else(|| "type inconnu".to_owned(), |t| format!("{} · {}", t.manufacturer, t.name));
    // The count first: a long name is cut at its end.
    let count = if selected > 1 { format!("{} × ", batch.fixtures.len()) } else { String::new() };
    row(ui, "Type", |ui| ui.add(egui::Label::new(format!("{count}{name}")).truncate()));
    let modes: &[Mode] = batch.kind.map_or(&[], |t| &t.modes);
    let ids = batch.ids();
    let shown = question.and_then(|q| q.mode_of(&ids)).or_else(|| batch.mode());
    let text = match shown {
        Some(mode) => modes.get(mode).map_or_else(|| "mode inconnu".to_owned(), mode_text),
        None => "Plusieurs modes".to_owned(),
    };
    let mut picked = None;
    row(ui, "Mode", |ui| {
        if modes.len() < 2 {
            ui.add(egui::Label::new(text).truncate());
            return;
        }
        let salt = ("fiche-mode", batch.fixtures.first().map(|f| f.fixture_type));
        ui.add_enabled_ui(editable, |ui| {
            let tip = format!("{text}\n{MODE_TIP}");
            let menu = egui::ComboBox::from_id_salt(salt).selected_text(text).width(ui.available_width()).truncate().show_ui(ui, |ui| {
                for (index, mode) in modes.iter().enumerate() {
                    if ui.selectable_label(shown == Some(index), mode_text(mode)).clicked() {
                        picked = Some(index);
                    }
                }
            });
            menu.response.on_hover_text(tip);
        });
    });
    picked.map(|mode| Wanted { fixtures: ids, mode: Some(mode), start: None })
}

/// « Adresse » and « Canaux » of one fixture: its universe and channel as
/// two numbers (« Patcher » when it has none), and what it takes from
/// there. `quiet` while a question waits: what is wrong where it is waits
/// too. Returns the place asked for.
fn place_of_one(ui: &mut Ui, patch: &Patch, fixture: &Fixture, quiet: bool, editable: bool) -> Option<Wanted> {
    let footprint = patch.mode_of(fixture).map_or(1, Mode::footprint);
    let wanted = |start: Address| Wanted { fixtures: vec![fixture.id], mode: None, start: Some(start) };
    let Some(address) = fixture.address else {
        return row(ui, "Adresse", |ui| {
            ui.label(RichText::new("Aucune").color(theme::TEXT_FAINT));
            let free = ui.add_enabled(editable, egui::Button::new("Patcher")).on_hover_text("Lui donner la première place libre");
            free.clicked().then(|| fixture_change::first_place(patch, &[fixture.id], 1)).flatten()
        })
        .map(wanted);
    };
    let tip = format!("Où il commence dans l'univers, de 1 à 512 : il prend ses {footprint} canaux à partir de là");
    let (shown, asked) = row(ui, "Adresse", |ui| address::address_fields(ui, Id::new(("fiche-adresse", fixture.id)), address, &tip, true, editable));
    let problem = address::problem(patch, fixture, shown);
    row(ui, "Canaux", |ui| {
        let text = RichText::new(channels_text(shown, footprint));
        ui.label(if problem.is_some() { text.color(theme::WARN) } else { text }).on_hover_text("Les leviers sont les petits interrupteurs (DIP) à lever sur l'appareil pour cette adresse");
    });
    // Where it is already: a show written elsewhere.
    if let Some(why) = problem.filter(|_| shown == address && quiet) {
        ui.label(RichText::new(format!("{} {why}", icon::WARNING)).color(theme::WARN));
    }
    asked.map(wanted)
}

/// « 52 → 99 · leviers 3, 5, 6 »: the channels a fixture takes, and the
/// switches to push up for its address.
fn channels_text(at: Address, footprint: u16) -> String {
    let last = u32::from(at.channel) + u32::from(footprint.max(1)) - 1;
    let span = if footprint <= 1 { at.channel.to_string() } else { format!("{} → {last}", at.channel) };
    dip::raised(at.channel).map_or(span.clone(), |switches| format!("{span} · {switches}"))
}

/// « Adresse » and « Canaux » of several fixtures: where the first one
/// starts, « Adresser à la suite » from there, how many channels they take.
/// Returns the change once the button is clicked.
fn place_of_several(ui: &mut Ui, patch: &Patch, ids: &[FixtureId], editable: bool) -> Option<Wanted> {
    let id = Id::new("fiche-depart");
    // The start chosen for these ones, else where the first one is.
    let chosen = ui.data(|d| d.get_temp::<(Vec<FixtureId>, Address)>(id)).filter(|(of, _)| of == ids).map(|(_, start)| start);
    let first = || ids.first().and_then(|id| patch.fixture(*id)?.address);
    let start = chosen.or_else(first).or_else(|| fixture_change::first_place(patch, ids, 1)).unwrap_or(Address { universe: 1, channel: 1 });
    let tip = "Où le premier commence dans l'univers, de 1 à 512";
    let (shown, asked) = row(ui, "Départ", |ui| address::address_fields(ui, id.with(ids), start, tip, true, editable));
    if let Some(start) = asked {
        ui.data_mut(|d| d.insert_temp(id, (ids.to_vec(), start)));
    }
    let total: u32 = ids.iter().filter_map(|id| patch.fixture(*id)).map(|f| u32::from(patch.mode_of(f).map_or(1, Mode::footprint))).sum();
    row(ui, "Canaux", |ui| ui.label(format!("{total} en tout")));
    let button = egui::Button::new(format!("Adresser à la suite à partir de {}", place_text(shown)));
    let tip = "L'un après l'autre, dans l'ordre de leurs numéros, et dans l'univers suivant quand un est plein";
    let clicked = ui.add_enabled(editable, button).on_hover_text(tip).clicked();
    clicked.then(|| Wanted { fixtures: ids.to_vec(), mode: None, start: Some(shown) })
}

/// Says that some of the selected fixtures are « hors patch ».
fn off_patch_line(ui: &mut Ui, show: &Show, patch: &Patch, selected: &[usize]) {
    let driven = |i: &&usize| show.elements.get(**i).and_then(|e| e.fixture).is_some_and(|n| patch.fixture(FixtureId(n)).is_some());
    let off = selected.len() - selected.iter().filter(driven).count();
    let text = match (off, selected.len()) {
        (0, _) => return,
        (1, 1) => "Hors patch : il est sur le plan mais ne reçoit pas de DMX. Pour le piloter, « Ajouter » le même modèle dans la vue Patch.".to_owned(),
        (off, all) if off == all => "Hors patch : ils sont sur le plan mais ne reçoivent pas de DMX.".to_owned(),
        (off, all) => format!("Hors patch, sans DMX : {off} des {all}."),
    };
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

#[cfg(test)]
mod tests;
