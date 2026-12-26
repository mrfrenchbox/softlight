//! The blocks of a big timeline on their rows: a scene, a cue, a video.
//! Dragged along the time and from row to row, stretched by their ends,
//! caught by the grid; their menu, and the menu that lays a new one.
//!
//! Drawn every frame by `timelines_ui.rs`, on the window's thread. Nothing
//! changes in Live.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use egui_phosphor::regular as icon;

use super::{Frame, ROW_HEIGHT};
use crate::bank_cells;
use crate::media::Category;
use crate::model::{Clip, Focus, Show};
use crate::show_timeline::{BAR, Block, MIN_BLOCK, Plays, ShowTimeline, Unit};
use crate::sidebar::MediaDrag;
use crate::theme;

/// Width of a block's ends, which stretch it.
const END_WIDTH: f32 = 6.0;
const VIDEO_COLOR: Color32 = Color32::from_rgb(0x2C, 0x5F, 0x73);
const SCENE_COLOR: Color32 = Color32::from_rgb(0x45, 0x48, 0x50);

/// Which part of a block is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Start,
    End,
    Whole,
}

/// A block being dragged: which part, and where it was taken.
#[derive(Debug, Clone, Copy)]
pub struct Grab {
    id: u64,
    part: Part,
    /// From the block's start (its end when stretched by it) to the
    /// pointer, in the timeline's unit.
    offset: f64,
}

/// What the blocks' menus asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    Lay { plays: Plays, at: f64, track: usize },
    Marker(f64),
    Delete(u64),
    PlayFrom(f64),
}

/// The rows of blocks: draws them, moves what is dragged, and returns what
/// was asked in a menu or by a drop.
pub fn rows(ui: &mut Ui, show: &mut Show, frame: &Frame, count: usize, grab: &mut Option<Grab>, selected: &mut Option<u64>) -> Option<Asked> {
    let mut asked = None;
    let mut rects = Vec::with_capacity(count);
    for track in 0..count {
        let (row, area) = frame.row(ui, ROW_HEIGHT, &format!("Piste {}", track + 1));
        ui.painter().rect_filled(area.shrink2(egui::vec2(0.0, 1.0)), CornerRadius::same(3), theme::BG_CARD);
        let ground = ui.interact(area, row.id.with("ground"), Sense::click());
        if ground.clicked() {
            *selected = None;
        }
        if frame.editable {
            // The menu stays where it was opened.
            let id = ground.id.with("at");
            if ground.secondary_clicked()
                && let Some(p) = ground.interact_pointer_pos()
            {
                let at = frame.caught(p.x);
                ui.data_mut(|d| d.insert_temp(id, at));
            }
            ground.context_menu(|ui| {
                let at = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(0.0);
                asked = asked.take().or_else(|| lay_menu(ui, show, at, track));
            });
            asked = asked.or_else(|| dropped(ui, show, frame, &ground, track));
        }
        rects.push(area);
    }
    let Some(timeline) = show.timelines.get(frame.index) else { return asked };
    let looks: Vec<Look> = timeline.blocks.iter().map(|b| Look::of(show, timeline, b)).collect();
    for look in &looks {
        let Some(row) = rects.get(look.block.track) else { continue };
        tail(ui, frame, look, *row);
    }
    let mut moved = None;
    for look in &looks {
        let Some(row) = rects.get(look.block.track) else { continue };
        let response = block(ui, frame, look, *row, *selected == Some(look.block.id));
        if response.whole.clicked() || response.whole.drag_started() || response.whole.secondary_clicked() {
            *selected = Some(look.block.id);
        }
        moved = moved.or_else(|| drag(frame, look.block, &response, grab, &rects));
        if frame.editable {
            response.whole.context_menu(|ui| asked = asked.take().or_else(|| block_menu(ui, look.block)));
        }
    }
    if let Some(moved) = moved
        && let Some(block) = show.timelines.get_mut(frame.index).and_then(|t| t.block_mut(moved.id))
    {
        *block = moved;
    }
    asked
}

/// How a block looks.
struct Look<'a> {
    block: &'a Block,
    name: String,
    color: Color32,
    /// Until where its scene goes on, after the block.
    goes_on: Option<f64>,
}

impl<'a> Look<'a> {
    fn of(show: &Show, timeline: &'a ShowTimeline, block: &'a Block) -> Self {
        let (name, color) = match block.plays {
            Plays::Scene(i) => (format!("{} {}", icon::FILM_SLATE, show.scenes.get(i).map_or("?", |s| s.name.as_str())), color_of(show, Clip::Scene(i)).unwrap_or(SCENE_COLOR)),
            Plays::Cue(i) => (format!("{} {}", icon::LIGHTNING, show.cues.get(i).map_or("?", |c| c.name.as_str())), color_of(show, Clip::Cue(i)).unwrap_or(theme::BG_HOVER)),
            Plays::Clip { surface, media } => {
                let (surface, media) = (show.surfaces.get(surface).map_or("?", |s| s.name.as_str()), show.library.get(media).map_or("?", |m| m.name.as_str()));
                (format!("{} {media} · {surface}", icon::FILM_STRIP), VIDEO_COLOR)
            }
        };
        let is_scene = |b: &Block| matches!(b.plays, Plays::Scene(_));
        let next = || timeline.blocks.iter().filter(|b| is_scene(b) && b.start > block.start).map(|b| b.start).fold(timeline.length, f64::min);
        Self { block, name, color, goes_on: is_scene(block).then(next) }
    }
}

fn color_of(show: &Show, clip: Clip) -> Option<Color32> {
    bank_cells::tint(show.cell(clip)?, clip)
}

/// The line that says a scene goes on after its block.
fn tail(ui: &Ui, frame: &Frame, look: &Look<'_>, row: Rect) {
    let Some(until) = look.goes_on.filter(|until| *until > look.block.end()) else { return };
    let y = row.center().y;
    let stroke = Stroke::new(3.0, look.color.gamma_multiply(0.7));
    ui.painter_at(row).line_segment([Pos2::new(frame.scale.x(look.block.end()), y), Pos2::new(frame.scale.x(until) - 2.0, y)], stroke);
}

/// The responses of a block's parts.
struct Held {
    start: Response,
    end: Response,
    whole: Response,
}

fn block(ui: &Ui, frame: &Frame, look: &Look<'_>, row: Rect, selected: bool) -> Held {
    let block = look.block;
    let (left, right) = (frame.scale.x(block.start), frame.scale.x(block.end()));
    let rect = Rect::from_min_max(Pos2::new(left, row.top() + 2.0), Pos2::new(right.max(left + 4.0), row.bottom() - 2.0));
    let seen = rect.intersect(row);
    let id = ui.id().with(("block", block.id));
    let sense = if frame.editable { Sense::click_and_drag() } else { Sense::click() };
    // Out of sight, nothing to hold; the ends come last, to be on top.
    let nothing = Rect::NOTHING;
    let whole = ui.interact(if seen.is_positive() { seen } else { nothing }, id, sense);
    let ends = frame.editable && rect.width() > 3.0 * END_WIDTH && seen.is_positive();
    let end_at = |x: f32| if ends { Rect::from_center_size(Pos2::new(x, rect.center().y), egui::vec2(END_WIDTH, rect.height())).intersect(row) } else { nothing };
    let start = ui.interact(end_at(rect.left() + END_WIDTH / 2.0), id.with("start"), sense).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let end = ui.interact(end_at(rect.right() - END_WIDTH / 2.0), id.with("end"), sense).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if seen.is_positive() {
        let painter = ui.painter().with_clip_rect(seen.intersect(ui.clip_rect()));
        let radius = CornerRadius::same(4);
        let fill = if whole.hovered() || start.hovered() || end.hovered() { look.color.lerp_to_gamma(Color32::WHITE, 0.12) } else { look.color };
        painter.rect_filled(rect, radius, fill);
        if selected {
            painter.rect_stroke(rect, radius, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
        }
        // Its name stays in sight while its start is out at the left.
        painter.text(Pos2::new(rect.left().max(row.left()) + 6.0, rect.center().y), Align2::LEFT_CENTER, &look.name, theme::small_font(), Color32::WHITE);
    }
    let whole = whole.on_hover_ui(|ui| {
        ui.label(&look.name);
        let (from, to) = (frame.moment(block.start), frame.moment(block.end()));
        ui.label(match block.plays {
            Plays::Scene(_) => format!("Lancée à {from}, avec son fondu ; elle continue jusqu'à la suivante"),
            Plays::Cue(_) => format!("Tenue de {from} à {to}"),
            Plays::Clip { .. } => format!("Joue de {from} à {to}"),
        });
    });
    Held { start, end, whole }
}

/// The block as the drag going on leaves it.
fn drag(frame: &Frame, block: &Block, held: &Held, grab: &mut Option<Grab>, rows: &[Rect]) -> Option<Block> {
    let parts = [(&held.start, Part::Start), (&held.end, Part::End), (&held.whole, Part::Whole)];
    let (response, part) = parts.into_iter().find(|(r, _)| r.dragged_by(egui::PointerButton::Primary) || r.drag_stopped())?;
    if response.drag_stopped() {
        *grab = None;
        return None;
    }
    let pointer = response.interact_pointer_pos()?;
    if response.drag_started() || grab.is_none_or(|g| g.id != block.id) {
        let origin = response.ctx.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
        let from = if part == Part::End { block.end() } else { block.start };
        *grab = Some(Grab { id: block.id, part, offset: frame.scale.at(origin.x) - from });
    }
    let grab = (*grab)?;
    let to = frame.scale.at(pointer.x) - grab.offset;
    let mut moved = stretched(block, grab.part, to, |at| frame.caught_beside(at, block), frame.length);
    if grab.part == Part::Whole
        && let Some(track) = rows.iter().position(|r| r.y_range().contains(pointer.y))
    {
        moved.track = track;
    }
    Some(moved)
}

/// `block` with one part brought to `to`, both its ends caught by `catch`.
fn stretched(block: &Block, part: Part, to: f64, catch: impl Fn(f64) -> f64, length: f64) -> Block {
    let mut moved = block.clone();
    match part {
        Part::Start => {
            moved.start = catch(to).clamp(0.0, block.end() - MIN_BLOCK);
            moved.length = block.end() - moved.start;
        }
        Part::End => moved.length = (catch(to).min(length.max(block.end())) - block.start).max(MIN_BLOCK),
        Part::Whole => {
            // The end nearest to something it can be caught by decides.
            let (start, end) = (catch(to), catch(to + block.length) - block.length);
            let start = if (start - to).abs() <= (end - to).abs() { start } else { end };
            moved.start = start.clamp(0.0, (length - MIN_BLOCK).max(0.0));
        }
    }
    moved
}

/// A media of the library dropped on a row.
fn dropped(ui: &Ui, show: &Show, frame: &Frame, ground: &Response, track: usize) -> Option<Asked> {
    if ground.dnd_hover_payload::<MediaDrag>().is_some() {
        ui.painter().rect_stroke(ground.rect, CornerRadius::same(3), Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
    }
    let media = ground.dnd_release_payload::<MediaDrag>()?.0;
    let x = ui.input(|i| i.pointer.interact_pos())?.x;
    let playable = show.library.get(media).is_some_and(|m| m.category != Category::Effect);
    if show.surfaces.is_empty() || !playable {
        let why = if playable { "Ajoute d'abord une surface : une vidéo de la timeline joue sur une surface" } else { "Un effet ne se pose pas sur la timeline : pose-le sur une surface" };
        crate::files::notify(ui.ctx(), why.to_owned(), true);
        return None;
    }
    let surface = if let Focus::Surface(i) = show.focus { i.min(show.surfaces.len() - 1) } else { 0 };
    Some(Asked::Lay { plays: Plays::Clip { surface, media }, at: frame.caught(x), track })
}

/// The menu of an empty place, and « Ajouter »: what to lay at `at`.
pub fn lay_menu(ui: &mut Ui, show: &Show, at: f64, track: usize) -> Option<Asked> {
    let mut chosen = None;
    ui.menu_button(format!("{}  Scène", icon::FILM_SLATE), |ui| {
        names(ui, show.scenes.iter().map(|s| s.name.as_str()), "Aucune scène", |i| chosen = Some(Plays::Scene(i)));
    });
    ui.menu_button(format!("{}  Cue", icon::LIGHTNING), |ui| {
        names(ui, show.cues.iter().map(|c| c.name.as_str()), "Aucune cue", |i| chosen = Some(Plays::Cue(i)));
    });
    ui.menu_button(format!("{}  Vidéo ou image", icon::FILM_STRIP), |ui| {
        if show.surfaces.is_empty() {
            ui.label("Aucune surface");
        }
        for (surface, s) in show.surfaces.iter().enumerate().filter(|(_, s)| !s.mask) {
            ui.menu_button(format!("Sur « {} »", s.name), |ui| {
                let playable: Vec<usize> = (0..show.library.len()).filter(|m| show.library[*m].category != Category::Effect).collect();
                names(ui, playable.iter().map(|m| show.library[*m].name.as_str()), "Aucun média", |i| chosen = Some(Plays::Clip { surface, media: playable[i] }));
            });
        }
    });
    ui.separator();
    if ui.button(format!("{}  Marqueur ici", icon::FLAG)).clicked() {
        ui.close();
        return Some(Asked::Marker(at));
    }
    chosen.map(|plays| Asked::Lay { plays, at, track })
}

/// One button per name, in a list that scrolls.
fn names<'a>(ui: &mut Ui, list: impl Iterator<Item = &'a str>, none: &str, mut chosen: impl FnMut(usize)) {
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        let mut empty = true;
        for (index, name) in list.enumerate() {
            empty = false;
            if ui.button(name).clicked() {
                chosen(index);
                ui.close();
            }
        }
        if empty {
            ui.label(none);
        }
    });
}

fn block_menu(ui: &mut Ui, block: &Block) -> Option<Asked> {
    if ui.button(format!("{}  Jouer d'ici", icon::PLAY)).clicked() {
        ui.close();
        return Some(Asked::PlayFrom(block.start));
    }
    if ui.button(format!("{}  Supprimer ce bloc", icon::TRASH)).clicked() {
        ui.close();
        return Some(Asked::Delete(block.id));
    }
    None
}

/// How long a new block is: a bar for a cue, a video's own length, eight
/// bars otherwise, or as many seconds.
pub fn usual_length(show: &Show, unit: Unit, plays: Plays) -> f64 {
    let beat = 60.0 / f64::from(show.bpm.max(1.0));
    let beats = match plays {
        Plays::Cue(_) => BAR,
        Plays::Scene(_) => 8.0 * BAR,
        Plays::Clip { media, .. } => {
            let seconds = show.video_file(media).and_then(|path| show.videos.clip(path)).and_then(|clip| clip.duration);
            seconds.map_or(8.0 * BAR, |s| s / beat)
        }
    };
    if unit == Unit::Beats { beats } else { beats * beat }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block() -> Block {
        Block { id: 1, start: 8.0, length: 4.0, track: 0, plays: Plays::Cue(0) }
    }

    fn grid(at: f64) -> f64 {
        at.round()
    }

    #[test]
    fn a_block_moves_with_the_grid_and_stays_on_the_timeline() {
        let to = |to| stretched(&block(), Part::Whole, to, grid, 64.0).start;
        assert_eq!([10.3, -5.0, 900.0].map(to), [10.0, 0.0, 64.0 - MIN_BLOCK]);
    }

    #[test]
    fn its_ends_stretch_it_and_never_cross() {
        let start = stretched(&block(), Part::Start, 5.8, grid, 64.0);
        assert_eq!((start.start, start.end()), (6.0, 12.0));
        let crossed = stretched(&block(), Part::Start, 40.0, grid, 64.0);
        assert!((crossed.length - MIN_BLOCK).abs() < 1e-9 && (crossed.end() - 12.0).abs() < 1e-9);
        let end = stretched(&block(), Part::End, 19.9, grid, 64.0);
        assert_eq!((end.start, end.length), (8.0, 12.0));
        assert_eq!(stretched(&block(), Part::End, 2.0, grid, 64.0).length, MIN_BLOCK);
        assert_eq!(stretched(&block(), Part::End, 90.0, grid, 64.0).end(), 64.0);
    }

    #[test]
    fn a_new_block_is_as_long_as_what_it_plays_usually_lasts() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        show.bpm = 120.0;
        assert_eq!(usual_length(&show, Unit::Beats, Plays::Cue(0)), 4.0);
        assert_eq!(usual_length(&show, Unit::Seconds, Plays::Scene(0)), 16.0);
    }
}
