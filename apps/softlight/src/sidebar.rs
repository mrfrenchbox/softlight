//! Left column: one tab per kind of thing, so it is obvious what is used —
//! Surfaces, Lyres, Fixes, Groupes, Sorties, Médias. Each tab only lists
//! its own elements, with what they are doing right now. Lyres holds every
//! moving head (spot, beam, wash, hybrid), Fixes the fixed fixtures (LED
//! bars, PARs, dimmers, blinders, strobes); both list their fixtures by
//! model (`sidebar/fixture_list.rs`). The open tab (`show.tab`) also
//! decides what may move on the plan (`edit_rules`).
//!
//! `side_bar` is drawn by `DesignApp::side_panels` (`main.rs`) every
//! frame, on the window's thread. The open tab's list is built again each
//! frame (names lowercased for the search): cheap for a few hundred
//! entries. Thumbnails come ready from the graphics card (`layers`).

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::fixture_models::ModelKey;
use crate::layers::Layers;
use crate::media::Category;
use crate::model::{Focus, Kind, Show, Tab};
use crate::theme;
use crate::widgets::{choice_button, section_header};

mod fixture_list;

/// Drag-and-drop payload: index of an entry in the library
/// (`show.library`). Dropped on a surface, `canvas::drop_media` plays it.
#[derive(Debug, Clone, Copy)]
pub struct MediaDrag(pub usize);

/// Size of a library thumbnail on screen.
const THUMB: Vec2 = Vec2::new(48.0, 27.0);

/// Side bar state that is only about display. Reset when another show is
/// put in place (`DesignApp::replace_show`); never saved.
#[derive(Debug, Default)]
pub struct SidebarState {
    /// The search field: filters fixtures and media by name; the other
    /// tabs ignore it.
    pub search: String,
    /// Library filter; `None` shows every category.
    pub category: Option<Category>,
    /// The model chip chosen in a fixture tab, with that tab: it only
    /// changes what the list shows, never the selection. `None`, another
    /// tab, or a model no longer there: « Tout ».
    pub model: Option<(Tab, ModelKey)>,
    /// The fixture row a right press chose in the Lyres or Fixes list
    /// (`right_click`), by canvas number.
    pub right: crate::right_click::RightPress<usize>,
    /// The row whose menu opens this frame (chosen on the last frame's
    /// release).
    pub menu_for: Option<usize>,
}

impl SidebarState {
    /// Fixtures changed numbers (a deletion, an undo, a redo): forgets the
    /// row whose menu is open and a right press going on, so no menu
    /// opens on the fixture that took the number.
    pub fn forget_numbers(&mut self) {
        self.menu_for = None;
        self.right = crate::right_click::RightPress::default();
    }
}

/// The tabs, in order: which, icon, name, and what it holds when the name
/// alone does not say it.
const TABS: [(Tab, &str, &str, &str); 6] = [
    (Tab::Surfaces, icon::SQUARES_FOUR, "Surfaces", ""),
    (Tab::MovingHeads, icon::FLASHLIGHT, "Lyres", "Toutes les lyres : spot, beam, wash, hybride"),
    (Tab::Fixed, icon::LINE_SEGMENT, "Fixes", "Projecteurs fixes : barres LED, PAR, gradateurs, blinders, strobes"),
    (Tab::Groups, icon::STACK, "Groupes", ""),
    (Tab::Outputs, icon::MONITOR, "Sorties", ""),
    (Tab::Media, icon::FILM_STRIP, "Médias", ""),
];

/// A fixture kind's icon, the same in its tab, the groups and the
/// inspector: one lyre icon for every moving head.
#[must_use]
pub const fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::MovingHead => icon::FLASHLIGHT,
        Kind::LedBar => icon::LINE_SEGMENT,
    }
}

/// A media category's icon, the same in the library and the inspector.
#[must_use]
pub const fn category_icon(category: Category) -> &'static str {
    match category {
        Category::Image => icon::IMAGE,
        Category::Video => icon::FILM_STRIP,
        Category::Material => icon::SPARKLE,
        Category::Live => icon::VIDEO_CAMERA,
        Category::Laser => icon::LINE_SEGMENTS,
        Category::Effect => icon::MAGIC_WAND,
    }
}

/// The left column: tab bar, search field, then the open tab's list.
pub fn side_bar(ui: &mut Ui, show: &mut Show, state: &mut SidebarState, layers: &Layers) {
    tab_bar(ui, show);
    ui.add_space(theme::UNIT * 0.5);
    // From the right: « Ajouter » in its tab, the search field over the rest.
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), theme::ROW_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if show.tab == Tab::Media {
            crate::media_add::button(ui, show);
        }
        ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(format!("{}  Rechercher", icon::MAGNIFYING_GLASS)).desired_width(f32::INFINITY));
    });
    if show.tab == Tab::Media {
        crate::media_add::told_line(ui, show);
    }
    ui.separator();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match show.tab {
            Tab::Surfaces => crate::surface_list::surface_list(ui, show),
            Tab::MovingHeads => fixture_list::fixture_list(ui, show, Kind::MovingHead, state),
            Tab::Fixed => fixture_list::fixture_list(ui, show, Kind::LedBar, state),
            Tab::Groups => crate::inspector_groups::group_list(ui, show),
            Tab::Outputs => crate::outputs::output_list(ui, show),
            Tab::Media => library(ui, show, state, layers),
        });
}

/// MadMapper-style tab bar: icons only, the active tab also shows its name;
/// every icon has a tooltip with the name, what is in it, and how many.
fn tab_bar(ui: &mut Ui, show: &mut Show) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        for (tab, glyph, label, holds) in TABS {
            let active = show.tab == tab;
            let count = tab_count(show, tab);
            let text = if active {
                format!("{glyph}  {label}")
            } else {
                glyph.to_owned()
            };
            let tip = if holds.is_empty() { format!("{label} · {count}") } else { format!("{label} · {count}\n{holds}") };
            let button = choice_button(active, &text).min_size(Vec2::new(30.0, 28.0));
            if ui.add(button).on_hover_text(tip).clicked() {
                show.tab = tab;
            }
        }
    });
}

/// How many things a tab lists, for its tooltip.
fn tab_count(show: &Show, tab: Tab) -> usize {
    match tab {
        Tab::Surfaces => show.surfaces.len(),
        Tab::MovingHeads => show.kind_members(Kind::MovingHead).count(),
        Tab::Fixed => show.kind_members(Kind::LedBar).count(),
        Tab::Groups => show.groups.len(),
        Tab::Outputs => show.outputs.len(),
        Tab::Media => show.library.len(),
    }
}

/// The Médias tab: category filters, the entries by category, then the
/// tools to make your own materials (`inspector_library`).
fn library(ui: &mut Ui, show: &mut Show, state: &mut SidebarState, layers: &Layers) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        if ui
            .add(choice_button(state.category.is_none(), "Tout"))
            .clicked()
        {
            state.category = None;
        }
        for category in Category::ALL {
            let count = show
                .library
                .iter()
                .filter(|m| m.category == category)
                .count();
            // Only a show with a laser has any.
            if category == Category::Laser && count == 0 {
                continue;
            }
            let label = format!("{} {}", category_icon(category), count);
            let selected = state.category == Some(category);
            if ui
                .add(choice_button(selected, &label))
                .on_hover_text(format!("{} : {}", category.label(), category.explanation()))
                .clicked()
            {
                state.category = Some(category);
            }
        }
    });
    if let Some(category) = state.category {
        ui.label(
            RichText::new(category.explanation())
                .small()
                .color(theme::TEXT_FAINT),
        );
    }
    ui.add_space(theme::UNIT * 0.5);
    let needle = state.search.to_lowercase();
    for category in Category::ALL
        .into_iter()
        .filter(|c| state.category.is_none_or(|f| f == *c))
    {
        let items: Vec<usize> = show
            .library
            .iter()
            .enumerate()
            .filter(|(_, media)| media.category == category && media.name.to_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect();
        if items.is_empty() {
            continue;
        }
        section_header(
            ui,
            &format!("{}  {}", category_icon(category), category.label()),
            Some(items.len()),
        );
        if category == Category::Live
            && let Some(camera) = crate::camera_ui::add_menu(ui, show)
        {
            show.focus = Focus::Media(camera);
        }
        for index in items {
            let row = media_row(ui, show, index, layers);
            // The first one just added: the list goes to it, once.
            if show.just_added(index) && show.take_unseen_media() {
                ui.scroll_to_rect(row, Some(egui::Align::Center));
            }
        }
    }
    ui.add_space(theme::UNIT);
    crate::inspector_library::library_tools(ui, show);
    ui.label(RichText::new("Glisse un média ou un effet sur une surface du plan. « Ajouter », en haut, prend tes images et tes vidéos, ou tout un dossier ; tu peux aussi les glisser dans la fenêtre, comme les SVG.").small().color(theme::TEXT_FAINT));
}

/// One library entry. The whole row is a single control: a click selects
/// the media (its settings open in the inspector), a drag carries it onto
/// a surface of the plan. (egui's `dnd_drag_source` senses drags only, so
/// clicks on it never selected anything.) Returns the row's area.
fn media_row(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) -> egui::Rect {
    let selected = show.focus == Focus::Media(index);
    let Some(media) = show.library.get(index) else { return egui::Rect::NOTHING };
    let row = ui
        .horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(THUMB, Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(3), Color32::BLACK);
            // Asked for by the rows on screen only: that is what gets it made.
            let picture = ui.is_rect_visible(rect).then(|| layers.thumbnail(index)).flatten();
            if crate::laser_draw::draw_media(&ui.painter_at(rect), rect, show, index) {
                // Lines: drawn here, nothing on the graphics card.
            } else if let Some(texture) = picture {
                let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                ui.painter().image(texture, rect, uv, Color32::WHITE);
            } else {
                // Not drawn yet, a file that cannot be read, or a camera that is off.
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, category_icon(media.category), egui::FontId::proportional(14.0), theme::TEXT_FAINT);
            }
            let color = if selected { theme::ACCENT } else { theme::TEXT_MUTED };
            ui.label(RichText::new(&media.name).color(color));
            if show.just_added(index) {
                ui.label(RichText::new("nouveau").small().color(theme::ACCENT));
            } else if let Some(error) = media.error() {
                ui.label(RichText::new(icon::WARNING).color(theme::DANGER)).on_hover_text(error);
            } else if media.user_file().is_some() {
                ui.label(RichText::new(icon::PENCIL_SIMPLE).small().color(theme::TEXT_FAINT)).on_hover_text("Ton matériau (fichier modifiable)");
            } else if media.imitates_live() {
                ui.label(RichText::new("simulée").small().color(theme::TEXT_FAINT)).on_hover_text("Un dessin qui imite une caméra, pour préparer un show sans elle");
            }
        })
        .response;
    let response = ui.interact(row.rect, ui.id().with(("media", index)), Sense::click_and_drag());
    response.dnd_set_drag_payload(MediaDrag(index));
    if selected || response.hovered() {
        let stroke = egui::Stroke::new(1.0, if selected { theme::ACCENT } else { theme::BORDER });
        ui.painter().rect_stroke(row.rect.expand(2.0), CornerRadius::same(4), stroke, egui::StrokeKind::Outside);
    }
    if response.dragged() {
        drag_label(ui, &format!("{}  {}", category_icon(media.category), media.name));
    }
    crate::video_convert::library_menu(&response, show, index);
    let tip = format!("{}\nClic : voir et régler · Glisser sur une surface : jouer", media.explanation());
    if response.on_hover_text(tip).clicked() {
        show.focus = Focus::Media(index);
    }
    row.rect
}

/// The name of what is being dragged, next to the pointer, so it is clear
/// what will land where the button is released.
fn drag_label(ui: &Ui, text: &str) {
    let Some(pointer) = ui.ctx().pointer_interact_pos() else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    egui::Area::new(egui::Id::new("softlight: média glissé"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pointer + Vec2::new(14.0, 10.0))
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(RichText::new(text).color(theme::TEXT)));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Runs one frame showing the first library entry, with these input
    /// events at `time`; returns the row's area.
    fn frame(ctx: &egui::Context, show: &mut Show, time: f64, events: Vec<egui::Event>) -> egui::Rect {
        let layers = Layers::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 600.0));
        let input = egui::RawInput { time: Some(time), events, screen_rect: Some(screen), ..Default::default() };
        let mut row = egui::Rect::NOTHING;
        let mut output = ctx.run_ui(input, |ui| row = media_row(ui, show, 0, &layers));
        // No graphics card here: the font atlas is never uploaded.
        output.textures_delta.clear();
        row
    }

    fn button(at: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn only_the_thumbnails_on_screen_are_asked_for() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.library = (0..500).map(|n| crate::media::from_file(Path::new(&format!("/v/{n:03}.mp4"))).unwrap()).collect();
        show.tab = Tab::Media;
        let (ctx, mut state, mut layers) = (egui::Context::default(), SidebarState::default(), Layers::default());
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(320.0, 600.0));
        for time in 0..3 {
            layers = Layers::default();
            let input = egui::RawInput { time: Some(f64::from(time)), screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| side_bar(ui, &mut show, &mut state, &layers)).textures_delta.clear();
        }
        let asked = layers.asked();
        assert!(asked.contains(&0) && (5..40).contains(&asked.len()), "{asked:?}");
    }

    /// The room inside the column's margins when it opens: its tabs make it
    /// a little wider than `main_panels.rs` asks.
    const COLUMN: Vec2 = Vec2::new(274.0, 600.0);

    /// The demonstration show, with a long name in each list.
    fn long_names() -> Show {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        show.surfaces[1].name = "Mur gauche derrière le bar, côté jardin".to_owned();
        show.groups[0].name = "Toutes les lyres de la scène, face et contre".to_owned();
        show.outputs[0].name = "Vidéoprojecteur du plafond, côté jardin".to_owned();
        show
    }

    /// The texts drawn in the column with `tab` open, and their room.
    fn column(show: &mut Show, tab: Tab) -> Vec<(String, egui::Rect)> {
        let (ctx, mut state, layers) = (egui::Context::default(), SidebarState::default(), Layers::default());
        theme::apply(&ctx);
        show.tab = tab;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, COLUMN);
        let mut output = egui::FullOutput::default();
        for time in 0..3 {
            let input = egui::RawInput { time: Some(f64::from(time)), screen_rect: Some(screen), ..Default::default() };
            output = ctx.run_ui(input, |ui| side_bar(ui, show, &mut state, &layers));
            output.textures_delta.clear();
        }
        crate::off_screen::texts_in(&output)
    }

    #[test]
    fn no_text_of_a_list_runs_over_another() {
        let mut show = long_names();
        for (tab, name) in [(Tab::Surfaces, "Mur gauche derrière"), (Tab::Groups, "Toutes les lyres"), (Tab::Outputs, "Vidéoprojecteur du plafond")] {
            let texts = column(&mut show, tab);
            assert!(texts.iter().any(|(text, _)| text.contains(name)), "{tab:?} lists it");
            for (i, (a, room)) in texts.iter().enumerate() {
                assert!(room.right() <= COLUMN.x, "{tab:?}: {a} goes out of the column");
                for (b, other) in &texts[i + 1..] {
                    let over = room.intersect(*other);
                    assert!(over.width() < 1.0 || over.height() < 1.0, "{tab:?}: {a} over {b}");
                }
            }
        }
    }

    /// `SOFTLIGHT_IMAGES=<folder> cargo test -p softlight images_of`.
    #[test]
    fn images_of_the_lists() {
        let (mut show, mut state, layers) = (long_names(), SidebarState::default(), Layers::default());
        for (tab, name) in [(Tab::Surfaces, "surfaces"), (Tab::Groups, "groupes"), (Tab::Outputs, "sorties")] {
            show.tab = tab;
            let size = COLUMN + Vec2::splat(20.0); // the picture has margins of 10
            crate::off_screen::picture(&format!("liste-{name}"), size, &[], |ui| side_bar(ui, &mut show, &mut state, &layers));
        }
    }

    #[test]
    fn a_click_on_a_library_entry_selects_it() {
        let ctx = egui::Context::default();
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let at = frame(&ctx, &mut show, 0.0, Vec::new()).center();
        frame(&ctx, &mut show, 0.1, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, &mut show, 0.2, vec![button(at, true)]);
        frame(&ctx, &mut show, 0.25, vec![button(at, false)]);
        assert_eq!(show.focus, Focus::Media(0));
    }

    #[test]
    fn dragging_a_library_entry_carries_it_without_selecting_it() {
        let ctx = egui::Context::default();
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let at = frame(&ctx, &mut show, 0.0, Vec::new()).center();
        frame(&ctx, &mut show, 0.1, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, &mut show, 0.2, vec![button(at, true)]);
        frame(&ctx, &mut show, 0.3, vec![egui::Event::PointerMoved(at + Vec2::new(40.0, 0.0))]);
        frame(&ctx, &mut show, 0.35, vec![egui::Event::PointerMoved(at + Vec2::new(80.0, 0.0))]);
        assert!(egui::DragAndDrop::has_payload_of_type::<MediaDrag>(&ctx), "carried while the button is held");
        // egui reports a click only on release: let go back over the entry,
        // where a drag could most easily pass for a click.
        frame(&ctx, &mut show, 0.4, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, &mut show, 0.45, vec![button(at, false)]);
        assert_ne!(show.focus, Focus::Media(0), "letting go of a drag is not a click");
    }

    #[test]
    fn the_row_menu_is_forgotten_after_a_deletion() {
        let mut state = SidebarState { menu_for: Some(3), ..SidebarState::default() };
        state.right.follow(crate::right_click::Button { pressed: true, down: true, released: false }, || Some(3));
        state.forget_numbers();
        assert_eq!(state.menu_for, None);
        assert_eq!(state.right.follow(crate::right_click::Button { pressed: false, down: false, released: true }, || None), None);
    }
}
