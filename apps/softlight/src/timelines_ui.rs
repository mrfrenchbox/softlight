//! « Grandes timelines », in the bottom panel: the list of the show's big
//! timelines, one per song, the transport (start, play or pause, stop),
//! and the editor of the one chosen: ruler and markers, blocks
//! (`timelines_ui/blocks.rs`), curves (`timelines_ui/curves.rs`), the
//! playhead. What plays, and how, is in `model/timelines.rs`.
//!
//! In Live everything plays and nothing is edited (`Show::layout_editable`):
//! a hand that slips never moves a block during a show.
//!
//! `panel` is drawn by `panels::bottom_panel` every frame it is chosen, on
//! the window's thread, under the application's lock.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::curve_editor::Scale;
use crate::midi_list::assign_menu;
use crate::model::{Going, MidiTarget, Show};
use crate::show_timeline::{MAX_TRACKS, Marker, ShowTimeline, Unit};
use crate::theme;
use crate::widgets::icon_button;

mod blocks;
mod curves;
mod ground;
mod settings;
pub mod songs;
mod timecode_menu;

use blocks::{Asked, Grab};
use ground::Sight;
use songs::Songs;
use timecode_menu::TimecodeView;

/// Width of the column of names.
const NAME_WIDTH: f32 = 150.0;
const ROW_HEIGHT: f32 = 28.0;
const RULER_HEIGHT: f32 = 16.0;
const MARKERS_HEIGHT: f32 = 16.0;
/// What a turn of the wheel zooms, a click on the magnifiers too.
const ZOOM: f32 = 1.5;

/// What the panel shows (never saved).
#[derive(Debug, Default)]
pub struct TimelinesPanel {
    /// The timeline looked at, by index.
    open: usize,
    /// Where it will start, while it is not in place.
    cursor: f64,
    sight: Sight,
    /// Moves are not caught by the grid.
    free: bool,
    /// The block chosen, by its number.
    selected: Option<u64>,
    grab: Option<Grab>,
    /// Where the playhead was at the last frame.
    before: f64,
    pub songs: Songs,
    pub timecode: TimecodeView,
}

/// The timeline looked at, this frame: where things are, and the rules.
struct Frame {
    index: usize,
    unit: Unit,
    length: f64,
    scale: Scale,
    /// The left and the right of the tracks.
    sides: (f32, f32),
    editable: bool,
    free: bool,
    /// Edges, markers and the playhead, that catch what is moved, each with
    /// the block it belongs to.
    targets: Vec<(f64, Option<u64>)>,
}

impl Frame {
    fn of(timeline: &ShowTimeline, index: usize, state: &TimelinesPanel, at: f64, editable: bool, sides: (f32, f32)) -> Self {
        let edges = timeline.blocks.iter().flat_map(|b| [(b.start, Some(b.id)), (b.end(), Some(b.id))]);
        let marks = timeline.markers.iter().map(|m| (m.at, None)).chain([(at, None), (timeline.length, None)]);
        Self {
            index,
            unit: timeline.clock.unit(),
            length: timeline.length,
            scale: state.sight.scale(sides.0, sides.1 - sides.0, timeline.length),
            sides,
            editable,
            free: state.free,
            targets: edges.chain(marks).collect(),
        }
    }

    /// The instant at `x`, on the timeline and caught.
    fn caught(&self, x: f32) -> f64 {
        self.catch(self.scale.at(x), None).clamp(0.0, self.length)
    }

    /// `at` caught by anything but `block`'s own edges.
    fn caught_beside(&self, at: f64, block: &crate::show_timeline::Block) -> f64 {
        self.catch(at, Some(block.id))
    }

    fn catch(&self, at: f64, but: Option<u64>) -> f64 {
        if self.free {
            return at;
        }
        let targets: Vec<f64> = self.targets.iter().filter(|(_, owner)| owner.is_none() || *owner != but).map(|(t, _)| *t).collect();
        ground::caught(at, &targets, self.unit, self.scale.per_unit)
    }

    fn moment(&self, at: f64) -> String {
        ground::moment(self.unit, at)
    }

    /// Takes a row; its whole response, and the part where time goes.
    fn row(&self, ui: &mut Ui, height: f32, name: &str) -> (Response, Rect) {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let names = ui.painter_at(Rect::from_min_max(rect.min, Pos2::new(self.sides.0 - 4.0, rect.bottom())));
        names.text(rect.left_center(), Align2::LEFT_CENTER, name, theme::small_font(), theme::TEXT_MUTED);
        let area = Rect::from_min_max(Pos2::new(self.sides.0, rect.top()), Pos2::new(self.sides.1, rect.bottom()));
        (response, area)
    }
}

/// The whole panel.
pub fn panel(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel) {
    let (given, wrong) = state.songs.settle(show);
    state.open = given.unwrap_or(state.open);
    if let Some(why) = wrong {
        crate::files::notify(ui.ctx(), format!("Morceau : {why}"), true);
    }
    if show.timelines.is_empty() {
        first_one(ui, show, state);
        return;
    }
    state.open = state.open.min(show.timelines.len() - 1);
    let editable = show.layout_editable();
    ui.horizontal_wrapped(|ui| {
        settings::list_menu(ui, show, state, editable);
        ui.separator();
        transport(ui, show, state);
        ui.separator();
        settings::settings(ui, show, state, editable);
        ui.separator();
        view_buttons(ui, state);
    });
    let Some(timeline) = show.timelines.get(state.open) else { return };
    let at = show.running_at(state.open).map_or(state.cursor.min(timeline.length), |r| r.at);
    let whole = ui.available_rect_before_wrap();
    // Room for the scroll bar at the right.
    let sides = (whole.left() + NAME_WIDTH, (whole.right() - 14.0).max(whole.left() + NAME_WIDTH + 60.0));
    look_around(ui, state, whole, sides, timeline.length);
    if show.running_at(state.open).is_some() {
        state.sight.follow(at, state.before, sides.1 - sides.0, timeline.length);
    }
    state.before = at;
    let frame = Frame::of(timeline, state.open, state, at, editable, sides);
    let top = ui.cursor().top();
    let mut asked = ruler(ui, show, state, &frame);
    if let Some(at) = songs::row(ui, show, &mut state.songs, &frame) {
        go_to(show, state, at);
    }
    egui::ScrollArea::vertical().id_salt("grande timeline").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let used = show.timelines.get(frame.index).map_or(0, |t| t.blocks.iter().map(|b| b.track + 1).max().unwrap_or(0));
        let rows = (used + usize::from(editable)).clamp(2, MAX_TRACKS);
        let from_blocks = blocks::rows(ui, show, &frame, rows, &mut state.grab, &mut state.selected);
        asked = asked.take().or(from_blocks);
        curves::rows(ui, show, &frame);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(NAME_WIDTH);
            if editable {
                asked = asked.take().or_else(|| add_menu(ui, show, &frame, at));
                // Here, so that nothing moves under the pointer when a
                // block is taken.
                if show.records(frame.index) {
                    let help = "Enregistre ce que tu joues : scènes, cues, médias posés, réglages à la main · le bouton rouge finit, Ctrl+Z enlève tout";
                    ui.label(RichText::new(help).small().color(theme::DANGER));
                } else if !chosen_block(ui, show, state, &frame) {
                    let help = "Clic droit sur une piste : poser une scène, une cue, une vidéo · Glisser un média ici · Ctrl + molette : zoom";
                    ui.label(RichText::new(help).small().color(theme::TEXT_FAINT));
                }
            } else {
                ui.label(RichText::new("Live : la timeline joue, elle ne se modifie qu'en Édition (touche E)").small().color(theme::TEXT_FAINT));
            }
        });
    });
    if let Some(asked) = asked {
        answer(show, state, asked);
    }
    playhead(ui, &frame, at, top, show.running_at(state.open).is_some());
}

/// Nothing yet: what it is, and the button that makes the first one.
fn first_one(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel) {
    crate::widgets::empty_state(
        ui,
        icon::CHART_LINE_UP,
        "Grandes timelines",
        "Une timeline par morceau : pose des scènes, des cues et des vidéos sur la ligne de temps, et dessine des courbes de réglages.",
    );
    ui.vertical_centered(|ui| {
        if ui.add_enabled(show.layout_editable(), egui::Button::new(format!("{}  Nouvelle grande timeline", icon::PLUS))).on_disabled_hover_text("En Édition seulement (touche E)").clicked() {
            state.open = show.new_timeline().unwrap_or(0);
        }
        let with_song = egui::Button::new(format!("{}  Avec un morceau…", icon::MUSIC_NOTES));
        if ui.add_enabled(show.layout_editable(), with_song).on_hover_text("Choisir un fichier son : la timeline prend son nom et sa durée. Tu peux aussi en glisser plusieurs sur la fenêtre.").clicked() {
            state.songs.choose(ui.ctx(), None);
        }
    });
}

/// Back to the start, play or pause, stop, and where the playhead is.
fn transport(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel) {
    let index = state.open;
    let going = show.running_at(index).map(|r| r.going);
    if icon_button(ui, icon::SKIP_BACK, "Retour au début", false).clicked() {
        go_to(show, state, 0.0);
    }
    let plays = show.running_at(index).is_some_and(crate::model::Running::plays);
    let (glyph, tip) = if plays { (icon::PAUSE, "Pause : la lumière reste comme elle est") } else { (icon::PLAY, "Jouer") };
    let play = icon_button(ui, glyph, &format!("{tip} · clic droit : l'assigner au MIDI"), plays);
    assign_menu(&play, show, MidiTarget::timeline_play);
    if play.clicked() {
        if going.is_some() {
            show.toggle_timeline(index);
        } else {
            show.start_timeline(index, state.cursor);
        }
    }
    let stop = ui.add_enabled_ui(going.is_some(), |ui| icon_button(ui, icon::STOP, "Arrêter : la timeline laisse la place à la scène", false)).inner;
    assign_menu(&stop, show, MidiTarget::timeline_stop);
    if stop.clicked() {
        show.stop_timeline();
        state.cursor = 0.0;
    }
    record_button(ui, show, state);
    let Some(timeline) = show.timelines.get(index) else { return };
    let at = show.running_at(index).map_or(state.cursor.min(timeline.length), |r| r.at);
    let unit = timeline.clock.unit();
    ui.label(RichText::new(ground::moment(unit, at)).monospace().strong()).on_hover_text(if unit == Unit::Beats { "Mesure . temps" } else { "Minutes : secondes" });
    // Short: a bar on two lines would push the rows down.
    let note = match going {
        Some(Going::Waiting { .. }) => Some(("à la mesure…", "Elle part sur la prochaine mesure")),
        Some(Going::Paused) => Some(("en pause", "Tout reste comme c'est")),
        Some(Going::Ended) => Some(("finie", "Elle garde son dernier état, jusqu'à la prochaine scène ou « Arrêter »")),
        // Told by its timecode.
        Some(Going::Playing) => show.running_at(index).and_then(|r| match (r.is_out(), r.is_halted()) {
            (_, false) => None,
            (false, true) => Some(("attend le timecode", "Elle part quand il arrive")),
            (true, true) => Some(("timecode arrêté", "Tout reste comme c'est, jusqu'à ce qu'il reparte")),
        }),
        None => None,
    };
    if let Some((note, tip)) = note {
        ui.label(RichText::new(note).small().color(theme::ACCENT)).on_hover_text(tip);
    }
    // Another one plays: say it, and how to see it.
    if let Some(other) = show.running_timeline().map(|r| r.index).filter(|i| *i != index) {
        let name = show.timelines.get(other).map_or("?", |t| t.name.as_str());
        if ui.button(RichText::new(format!("{} {name}", icon::PLAY)).color(theme::OK)).on_hover_text("Cette timeline joue : la montrer").clicked() {
            state.open = other;
        }
    }
}

/// Recording what is played by hand: starts the timeline if needed.
fn record_button(ui: &mut Ui, show: &mut Show, state: &TimelinesPanel) {
    let index = state.open;
    let on = show.records(index);
    let tip = if on {
        "Finir l'enregistrement : il est écrit dans la timeline (Ctrl+Z l'enlève)"
    } else {
        "Enregistrer ce que tu joues : scènes, cues, médias posés, et réglages à la main (contrôleur, manette, téléphone, inspecteur)"
    };
    let color = if on { Color32::WHITE } else { theme::DANGER };
    let button = egui::Button::new(RichText::new(icon::RECORD).color(color)).fill(if on { theme::DANGER } else { theme::BG_CARD });
    let response = ui.add_enabled(on || show.layout_editable(), button).on_hover_text(tip).on_disabled_hover_text("En Édition seulement (touche E)");
    if response.clicked() {
        if on {
            show.stop_recording();
        } else {
            show.start_recording(index, state.cursor);
        }
    }
}

fn view_buttons(ui: &mut Ui, state: &mut TimelinesPanel) {
    if icon_button(ui, icon::MAGNET, "Aimantation : les blocs et les clés se calent sur la grille, les bords et les marqueurs", !state.free).clicked() {
        state.free = !state.free;
    }
    if icon_button(ui, icon::ARROWS_OUT_LINE_HORIZONTAL, "Tout voir (Ctrl + molette : zoom)", state.sight == Sight::default()).clicked() {
        state.sight = Sight::default();
    }
}

/// The wheel: with Ctrl, looks closer around the pointer; sideways (or
/// with Shift), moves along.
fn look_around(ui: &Ui, state: &mut TimelinesPanel, whole: Rect, sides: (f32, f32), length: f64) {
    if !ui.rect_contains_pointer(whole) {
        return;
    }
    let (zoom, slide, pointer) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta().x, i.pointer.hover_pos()));
    let width = sides.1 - sides.0;
    if (zoom - 1.0).abs() > f32::EPSILON
        && let Some(p) = pointer
    {
        state.sight.zoom(zoom.powf(ZOOM), p.x.max(sides.0), (sides.0, width, length));
    }
    if slide.abs() > 0.0 {
        state.sight.slide(-slide, width, length);
    }
}

/// The playhead at `at`, or where the timeline will start.
fn go_to(show: &mut Show, state: &mut TimelinesPanel, at: f64) {
    state.cursor = at;
    if show.running_at(state.open).is_some() {
        show.seek_timeline(at);
    }
}

/// The markers, then the ruler: a click or a drag moves the playhead.
fn ruler(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel, frame: &Frame) -> Option<Asked> {
    ui.spacing_mut().item_spacing.y = 2.0;
    let (_, flags) = frame.row(ui, MARKERS_HEIGHT, "Marqueurs");
    let mut asked = None;
    let ground = ui.interact(flags, ui.id().with("markers"), Sense::click());
    if frame.editable && ground.double_clicked() {
        asked = ground.interact_pointer_pos().map(|p| Asked::Marker(frame.caught(p.x)));
    }
    ground.on_hover_text(if frame.editable { "Double-clic : poser un marqueur" } else { "Clic sur un marqueur : y aller" });
    markers(ui, show, state, frame, flags);
    let (_, rect) = frame.row(ui, RULER_HEIGHT, if frame.unit == Unit::Beats { "Mesures" } else { "Temps" });
    ui.painter().rect_filled(rect, CornerRadius::same(2), theme::BG_CARD);
    ground::ruler(ui, rect, frame.scale, frame.unit, frame.length);
    let response = ui.interact(rect, ui.id().with("ruler"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if (response.clicked() || response.dragged())
        && let Some(p) = response.interact_pointer_pos()
    {
        go_to(show, state, frame.caught(p.x));
    }
    asked
}

/// The markers' flags: a click goes there, a drag moves one, its menu
/// names it or takes it out.
fn markers(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel, frame: &Frame, area: Rect) {
    let Some(timeline) = show.timelines.get_mut(frame.index) else { return };
    let (mut delete, mut go) = (None, None);
    for (index, marker) in timeline.markers.iter_mut().enumerate() {
        let x = frame.scale.x(marker.at);
        let painter = ui.painter_at(area.expand(1.0));
        let text = painter.layout_no_wrap(format!("{} {}", icon::FLAG, marker.name), theme::small_font(), theme::TEXT);
        let rect = Rect::from_min_size(Pos2::new(x, area.top()), Vec2::new(text.size().x + 6.0, area.height()));
        let sense = if frame.editable { Sense::click_and_drag() } else { Sense::click() };
        let response = ui.interact(rect.intersect(area), ui.id().with(("marker", index)), sense);
        painter.rect_filled(rect, CornerRadius::same(2), if response.hovered() { theme::BG_HOVER } else { theme::ACCENT_SOFT });
        painter.line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.5, theme::ACCENT));
        painter.galley(rect.left_top() + Vec2::new(3.0, 1.0), text, theme::TEXT);
        if response.clicked() {
            go = Some(marker.at);
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = response.interact_pointer_pos()
        {
            marker.at = frame.caught(p.x);
        }
        let response = response.on_hover_text(format!("{} · {}\nClic : y aller", marker.name, frame.moment(marker.at)));
        if frame.editable && marker_menu(&response, marker) {
            delete = Some(index);
        }
    }
    if let Some(index) = delete {
        timeline.markers.remove(index);
    }
    // In order once dropped: sorted while dragged, another would be held.
    if !ui.input(|i| i.pointer.any_down()) {
        timeline.sort_markers();
    }
    if let Some(at) = go {
        go_to(show, state, at);
    }
}

/// The marker's name, and whether it is to be deleted.
fn marker_menu(response: &Response, marker: &mut Marker) -> bool {
    let mut delete = false;
    // Typing the name must not close it.
    egui::Popup::context_menu(response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.horizontal(|ui| {
            ui.label("Nom :");
            ui.add(egui::TextEdit::singleline(&mut marker.name).desired_width(140.0));
        });
        if ui.button(format!("{}  Supprimer ce marqueur", icon::TRASH)).clicked() {
            delete = true;
            ui.close();
        }
    });
    delete
}

/// The chosen block's start and length, to type them; whether there is one.
fn chosen_block(ui: &mut Ui, show: &mut Show, state: &mut TimelinesPanel, frame: &Frame) -> bool {
    let Some(block) = state.selected.and_then(|id| show.timelines.get_mut(frame.index)?.block_mut(id)) else {
        state.selected = None;
        return false;
    };
    ui.separator();
    // Beats, or seconds: as the timeline counts.
    let suffix = if frame.unit == Unit::Beats { " temps" } else { " s" };
    ui.label(RichText::new("Bloc choisi : début").small());
    ui.add(egui::DragValue::new(&mut block.start).speed(0.05).range(0.0..=frame.length).max_decimals(2).suffix(suffix));
    ui.label(RichText::new("durée").small());
    ui.add(egui::DragValue::new(&mut block.length).speed(0.05).range(crate::show_timeline::MIN_BLOCK..=frame.length).max_decimals(2).suffix(suffix));
    if icon_button(ui, icon::TRASH, "Supprimer ce bloc", false).clicked()
        && let Some(id) = state.selected.take()
    {
        answer(show, state, Asked::Delete(id));
    }
    true
}

/// « Ajouter »: a block at the playhead, or a curve.
fn add_menu(ui: &mut Ui, show: &mut Show, frame: &Frame, at: f64) -> Option<Asked> {
    let mut asked = None;
    ui.menu_button(format!("{}  Ajouter à {}", icon::PLUS, frame.moment(at)), |ui| {
        ui.set_min_width(200.0);
        asked = blocks::lay_menu(ui, show, at, 0);
    });
    curves::add_menu(ui, show, frame.index, at);
    asked
}

/// Does what a menu or a drop asked.
fn answer(show: &mut Show, state: &mut TimelinesPanel, asked: Asked) {
    match asked {
        Asked::Lay { plays, at, track } => {
            let Some(unit) = show.timelines.get(state.open).map(|t| t.clock.unit()) else { return };
            let length = blocks::usual_length(show, unit, plays);
            if let Some(timeline) = show.timelines.get_mut(state.open) {
                state.selected = Some(timeline.add_block(at, length, timeline.free_track((at, length), track), plays));
            }
        }
        Asked::Marker(at) => {
            if let Some(timeline) = show.timelines.get_mut(state.open) {
                timeline.add_marker(at, format!("Repère {}", timeline.markers.len() + 1));
            }
        }
        Asked::Delete(id) => {
            if let Some(timeline) = show.timelines.get_mut(state.open) {
                timeline.blocks.retain(|b| b.id != id);
            }
        }
        Asked::PlayFrom(at) => {
            state.cursor = at;
            show.start_timeline(state.open, at);
        }
    }
}

/// The line of now, from the markers down to the last row.
fn playhead(ui: &Ui, frame: &Frame, at: f64, top: f32, in_place: bool) {
    let x = frame.scale.x(at);
    if !(frame.sides.0 - 1.0..=frame.sides.1 + 1.0).contains(&x) {
        return;
    }
    let color = if in_place { theme::ACCENT } else { theme::TEXT_MUTED };
    let bottom = ui.min_rect().bottom();
    ui.painter().line_segment([Pos2::new(x, top), Pos2::new(x, bottom)], Stroke::new(1.5, color));
    let head = vec![Pos2::new(x - 5.0, top), Pos2::new(x + 5.0, top), Pos2::new(x, top + 7.0)];
    ui.painter().add(egui::Shape::convex_polygon(head, color, Stroke::new(1.0, Color32::BLACK)));
}

#[cfg(test)]
mod tests;
