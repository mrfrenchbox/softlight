//! « Choisir un média »: a large grid of pictures over the plan, to choose
//! what one or several surfaces play. Decided with the user on 24 December
//! 2026, in place of a menu of names (`docs/vagues/roadmap-2026-12-24.md`, 2.1).
//!
//! `Show::choose_media` opens it (the inspector of a surface or of a
//! group, the right-click menu of a surface); `media_grid` draws it, every
//! frame it is open, on the window's thread (`DesignApp::frame`). A click
//! plays the media at once and leaves the grid open, a double click also
//! closes it; with « Essayer », a click shows it on the plan only and closes
//! the grid (`media_trial`). What it holds is in the show (`Show::media_grid`, never
//! saved) because `Layers::update` draws the thumbnails while it is open.

use std::path::{Path, PathBuf};

use egui::{Align2, Color32, CornerRadius, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::media::{Category, Media, Source};
use crate::media_marks::MediaMarks;
use crate::model::Show;
use crate::sidebar::category_icon;
use crate::state::Setting;
use crate::surface_id::SurfaceId;
use crate::theme;
use crate::widgets::choice_button;

/// What a surface plays: every category but the effects, laid over it.
const PLAYED: [Category; 5] = [Category::Video, Category::Image, Category::Material, Category::Live, Category::Laser];
/// A tile: its picture, and its name below.
const PICTURE: Vec2 = Vec2::new(160.0, 90.0);
const NAME_HEIGHT: f32 = 20.0;
const GAP: f32 = 10.0;
/// Side of the star's corner on a tile.
const STAR: f32 = 26.0;
/// Seconds the pointer stays on a picture before it moves: crossing the
/// grid starts no video.
const HOVER_DELAY: f64 = 0.25;
/// Width of the folders' column.
const FOLDERS_WIDTH: f32 = 150.0;
/// The share of the window the grid covers.
const COVERED: f32 = 0.85;

/// Which media the grid shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Shelf {
    #[default]
    All,
    /// The favourites of this computer.
    Favourites,
    /// The last ones played, the latest first.
    Recent,
    Of(Category),
}

/// The grid while it is open.
#[derive(Debug, Clone, Default)]
pub struct MediaGrid {
    /// The surfaces that receive the media.
    targets: Vec<SurfaceId>,
    /// The search field.
    query: String,
    /// What the row of buttons at the top chose.
    shelf: Shelf,
    /// What « Récents » shows, as it was when it was chosen: a media
    /// played from it stays under the pointer.
    recent: Vec<usize>,
    /// Only the files of this folder; `None`: everything.
    folder: Option<PathBuf>,
    /// The picture under the pointer, and since when (`Show::now`).
    hovered: Option<(usize, f64)>,
    /// « Essayer »: a click shows the media on the plan only.
    trying: bool,
    /// The search field was given the keyboard.
    focused: bool,
}

impl MediaGrid {
    /// The library entries shown, in order: by category, but the last ones
    /// played, the latest first.
    fn entries(&self, show: &Show) -> Vec<usize> {
        let order: Vec<usize> = if self.shelf == Shelf::Recent {
            self.recent.iter().copied().filter(|i| *i < show.library.len()).collect()
        } else {
            PLAYED.into_iter().flat_map(|c| (0..show.library.len()).filter(move |i| show.library[*i].category == c)).collect()
        };
        order.into_iter().filter(|i| self.shows(&show.library[*i], &show.media_marks)).collect()
    }

    /// Whether `media` is shown with what is searched and chosen.
    fn shows(&self, media: &Media, marks: &MediaMarks) -> bool {
        let on_shelf = match self.shelf {
            Shelf::All | Shelf::Recent => true,
            Shelf::Favourites => marks.is_favourite(media),
            Shelf::Of(category) => category == media.category,
        };
        PLAYED.contains(&media.category)
            && on_shelf
            && self.folder.as_deref().is_none_or(|f| folder_of(media) == Some(f))
            && media.name.to_lowercase().contains(&self.query.trim().to_lowercase())
    }

    /// The media whose picture moves now, and since how many seconds.
    #[must_use]
    pub fn moving(&self, now: f64) -> Option<(usize, f64)> {
        let (media, since) = self.hovered?;
        let seconds = now - since - HOVER_DELAY;
        (seconds >= 0.0).then_some((media, seconds))
    }

    /// Notes which picture the pointer is on.
    pub fn hover(&mut self, media: Option<usize>, now: f64) {
        if self.hovered.map(|(m, _)| m) != media {
            self.hovered = media.map(|m| (m, now));
        }
    }

    /// Shows another shelf.
    fn choose(&mut self, shelf: Shelf, show: &Show) {
        self.shelf = shelf;
        self.recent = show.media_marks.recent_in(&show.library);
    }

    /// What is said when the grid is empty.
    fn nothing(&self, marks: &MediaMarks) -> &'static str {
        match self.shelf {
            Shelf::Favourites if marks.favourites.is_empty() => "Pas encore de favori : clique sur l'étoile d'une image pour la retrouver ici, dans tous tes shows.",
            Shelf::Recent if marks.recent.is_empty() => "Rien de récent : les derniers médias joués arrivent ici.",
            _ => "Aucun média ne correspond.",
        }
    }

    /// Media were added (`media_add.rs`): nothing hides them any more.
    pub fn show_everything(&mut self) {
        self.query.clear();
        self.shelf = Shelf::All;
        self.folder = None;
    }

    /// Adds a surface to those that receive the media, or takes it out.
    fn toggle(&mut self, surface: SurfaceId) {
        if self.targets.contains(&surface) {
            self.targets.retain(|t| *t != surface);
        } else {
            self.targets.push(surface);
        }
    }
}

impl Show {
    /// Opens the grid to choose what these surfaces (indices) play.
    pub fn choose_media(&mut self, surfaces: &[usize]) {
        let targets = surfaces.iter().filter_map(|i| self.surfaces.get(*i)).map(|s| s.id).collect();
        // Opened again on what is tried: still trying.
        let trying = surfaces.iter().any(|i| self.tried_on(*i).is_some());
        self.media_grid = Some(MediaGrid { targets, trying, ..MediaGrid::default() });
    }

    /// The surfaces the grid is open for, by index: those still in the
    /// show, without the masks, which play nothing.
    fn media_targets(&self) -> Vec<usize> {
        let Some(grid) = &self.media_grid else { return Vec::new() };
        (0..self.surfaces.len()).filter(|i| !self.surfaces[*i].mask && grid.targets.contains(&self.surfaces[*i].id)).collect()
    }
}

/// The folder of a media that is an image or video file.
fn folder_of(media: &Media) -> Option<&Path> {
    match &media.source {
        Source::File(path) => path.parent(),
        Source::Shader(_) | Source::Camera(_) | Source::Laser(_) => None,
    }
}

/// The folders the library's files are in, by name.
fn folders(library: &[Media]) -> Vec<&Path> {
    let mut list: Vec<&Path> = library.iter().filter_map(folder_of).collect();
    list.sort_unstable_by_key(|f| (folder_name(f).to_lowercase(), *f));
    list.dedup();
    list
}

/// A folder as it is named to the user: its own name, or a whole disk's.
pub fn folder_name(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

/// Plays `media` (`None`: nothing) on these surfaces.
fn play(show: &mut Show, surfaces: &[usize], media: Option<usize>) {
    show.stop_trying(surfaces);
    for surface in surfaces {
        show.play_on(*surface, media);
    }
    if let Some(played) = media.filter(|_| !surfaces.is_empty()).and_then(|m| show.library.get(m)) {
        show.media_marks.note_played(played);
    }
}

/// `media` was chosen in the grid: played, or tried on the plan. Whether to
/// close, to see the plan: its line has the rest.
fn pick(show: &mut Show, grid: &MediaGrid, media: Option<usize>) -> bool {
    let targets = show.media_targets();
    let tried = grid.trying && !targets.is_empty();
    if tried {
        show.try_media(&targets, media);
    } else {
        play(show, &targets, media);
    }
    tried
}

/// Draws the grid if it is open.
pub fn media_grid(ctx: &egui::Context, show: &mut Show, layers: &Layers) {
    // Taken out while it is drawn, so the show can be changed meanwhile.
    let Some(mut grid) = show.media_grid.clone() else { return };
    let mut close = false;
    let size = ctx.content_rect().size() * COVERED;
    let modal = egui::Modal::new(egui::Id::new("softlight-choisir-media")).show(ctx, |ui| {
        ui.set_width(size.x);
        ui.set_height(size.y);
        close |= header(ui, show, &mut grid);
        close |= filters(ui, show, &mut grid);
        // At the bottom, before the pictures take the height left.
        if show.media_added.is_some() {
            egui::Panel::bottom("media-added").frame(egui::Frame::new().inner_margin(egui::Margin { top: 8, ..Default::default() })).show(ui, |ui| crate::media_add::told_line(ui, show));
        }
        ui.add_space(theme::UNIT);
        ui.horizontal_top(|ui| {
            folder_column(ui, show, &mut grid);
            ui.separator();
            ui.vertical(|ui| close |= tiles(ui, show, &mut grid, layers));
        });
    });
    close |= modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape));
    show.media_grid = (!close).then_some(grid);
}

/// « Média pour… », the search field, « Ajouter », « Fermer »; whether to
/// close.
fn header(ui: &mut Ui, show: &Show, grid: &mut MediaGrid) -> bool {
    let targets = show.media_targets();
    let names = match targets.as_slice() {
        [] => "aucune surface".to_owned(),
        [one] => show.surfaces[*one].name.clone(),
        [first, others @ ..] => format!("{} et {} autre(s)", show.surfaces[*first].name, others.len()),
    };
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Média pour").heading());
        let menu = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new(RichText::new(format!("{names}  {}", icon::CARET_DOWN)).color(theme::ACCENT)).config(menu).ui(ui, |ui| surface_list(ui, show, grid));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui.button(format!("{}  Fermer", icon::X)).clicked();
            crate::media_add::button(ui, show);
            let search = ui.add(egui::TextEdit::singleline(&mut grid.query).hint_text(format!("{}  Rechercher", icon::MAGNIFYING_GLASS)).desired_width(240.0));
            if !grid.focused {
                search.request_focus();
                grid.focused = true;
            }
        });
    });
    close
}

/// The surfaces that receive the media, ticked, from the top layer down.
fn surface_list(ui: &mut Ui, show: &Show, grid: &mut MediaGrid) {
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for surface in show.surfaces.iter().rev().filter(|s| !s.mask) {
            let mut chosen = grid.targets.contains(&surface.id);
            if ui.checkbox(&mut chosen, &surface.name).changed() {
                grid.toggle(surface.id);
            }
        }
    });
}

/// Everything, the favourites, the last ones played, then the categories,
/// as buttons; with the live ones, the menu that adds a camera. Whether to
/// close.
fn filters(ui: &mut Ui, show: &mut Show, grid: &mut MediaGrid) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        let marked = [(Shelf::All, "Tout".to_owned()), (Shelf::Favourites, format!("{}  Favoris", icon::STAR)), (Shelf::Recent, format!("{}  Récents", icon::CLOCK_COUNTER_CLOCKWISE))];
        let present = PLAYED.into_iter().filter(|c| *c != Category::Laser || show.library.iter().any(|m| m.category == *c));
        let categories: Vec<_> = present.map(|c| (Shelf::Of(c), format!("{}  {}", category_icon(c), c.label()))).collect();
        for (shelf, label) in marked.into_iter().chain(categories) {
            if ui.add(choice_button(grid.shelf == shelf, &label)).clicked() {
                grid.choose(shelf, show);
            }
        }
        if grid.shelf == Shelf::Of(Category::Live)
            && let Some(camera) = crate::camera_ui::add_menu(ui, show)
        {
            close = pick(show, grid, Some(camera));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = ui.add(choice_button(grid.trying, &format!("{}  Essayer", icon::EYE)));
            if button.on_hover_text("Le média choisi se voit sur le plan seulement ; « Envoyer » le joue ensuite pour le public").clicked() {
                grid.trying = !grid.trying;
            }
            if grid.trying {
                ui.label(RichText::new("Un clic montre le média sur le plan, pas au public").small().color(theme::ACCENT));
            }
        });
    });
    close
}

/// The folders of the disk the files are in.
fn folder_column(ui: &mut Ui, show: &Show, grid: &mut MediaGrid) {
    ui.vertical(|ui| {
        ui.set_width(FOLDERS_WIDTH);
        ui.label(RichText::new("DOSSIERS").small().strong().color(theme::TEXT_MUTED));
        egui::ScrollArea::vertical().id_salt("media-folders").auto_shrink(false).show(ui, |ui| {
            if ui.add(choice_button(grid.folder.is_none(), "Tous").truncate()).clicked() {
                grid.folder = None;
            }
            for folder in folders(&show.library) {
                let selected = grid.folder.as_deref() == Some(folder);
                let label = format!("{}  {}", icon::FOLDER, folder_name(folder));
                if ui.add(choice_button(selected, &label).truncate()).on_hover_text(folder.display().to_string()).clicked() {
                    grid.folder = Some(folder.to_path_buf());
                }
            }
        });
    });
}

/// The pictures: « Aucun », then the library's. Only the rows on screen
/// are drawn. Whether to close.
fn tiles(ui: &mut Ui, show: &mut Show, grid: &mut MediaGrid, layers: &Layers) -> bool {
    let found = grid.entries(show);
    let marked = matches!(grid.shelf, Shelf::Favourites | Shelf::Recent);
    let none = (grid.query.trim().is_empty() && !marked).then_some(None);
    let entries: Vec<Option<usize>> = none.into_iter().chain(found.into_iter().map(Some)).collect();
    if entries.is_empty() {
        grid.hover(None, show.now);
        ui.label(RichText::new(grid.nothing(&show.media_marks)).color(theme::TEXT_MUTED));
        return false;
    }
    let targets = show.media_targets();
    let tile = PICTURE + Vec2::new(0.0, NAME_HEIGHT);
    let columns = columns_in(ui.available_width());
    let mut close = false;
    let mut hovered = None;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    let mut area = egui::ScrollArea::vertical().id_salt("media-tiles").auto_shrink(false);
    if let Some(row) = row_of_the_new(show, &entries, columns) {
        #[allow(clippy::cast_precision_loss)] // a few hundred rows
        let above = row as f32 * (tile.y + GAP);
        area = area.vertical_scroll_offset(above);
    }
    area.show_rows(ui, tile.y, entries.len().div_ceil(columns), |ui, rows| {
        for row in entries.chunks(columns).skip(rows.start).take(rows.len()) {
            ui.horizontal(|ui| {
                for entry in row {
                    let playing = !targets.is_empty() && targets.iter().all(|t| {
                        let tried = show.tried_on(*t).filter(|_| grid.trying);
                        tried.unwrap_or_else(|| show.live.media(Setting::SurfaceMedia(*t))) == *entry
                    });
                    let media = entry.and_then(|i| show.library.get(i));
                    let texture = entry.and_then(|i| layers.thumbnail(i));
                    let favourite = media.map(|m| show.media_marks.is_favourite(m));
                    let new = entry.is_some_and(|i| show.just_added(i));
                    let (response, starred) = draw_tile(ui, (show, *entry), texture, (playing, new), favourite);
                    if response.contains_pointer() {
                        hovered = *entry;
                    }
                    if starred {
                        if let Some(media) = media {
                            show.media_marks.toggle_favourite(media);
                        }
                    } else if response.clicked() {
                        close |= pick(show, grid, *entry);
                    }
                    close |= response.double_clicked() && !starred;
                }
            });
        }
    });
    grid.hover(hovered, show.now);
    close
}

/// Once after media were added, the row of the first new one: the pictures
/// scroll to it, for the new ones come after those of their category.
fn row_of_the_new(show: &mut Show, entries: &[Option<usize>], columns: usize) -> Option<usize> {
    let shown = show.take_unseen_media();
    entries.iter().position(|e| shown && e.is_some_and(|i| show.just_added(i))).map(|place| place / columns)
}

/// How many tiles fit side by side.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a window's width
fn columns_in(width: f32) -> usize {
    (((width + GAP) / (PICTURE.x + GAP)).floor() as usize).max(1)
}

/// One tile, a button with a star in its corner (`favourite`; `None`: no
/// star), outlined while it plays, marked « Nouveau » when just added. Its
/// answer, and whether the star was clicked.
fn draw_tile(ui: &mut Ui, (show, entry): (&Show, Option<usize>), texture: Option<egui::TextureId>, (playing, new): (bool, bool), favourite: Option<bool>) -> (egui::Response, bool) {
    let media = entry.and_then(|i| show.library.get(i));
    let (rect, response) = ui.allocate_exact_size(PICTURE + Vec2::new(0.0, NAME_HEIGHT), Sense::click());
    let picture = Rect::from_min_size(rect.min, PICTURE);
    let corners = CornerRadius::same(4);
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(picture, corners, Color32::BLACK);
    let glyph = media.map_or(icon::PROHIBIT, |m| if m.error().is_some() { icon::WARNING } else { category_icon(m.category) });
    match texture.filter(|_| media.is_some_and(|m| m.error().is_none())) {
        Some(texture) => {
            let whole = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            painter.image(texture, picture, whole, Color32::WHITE);
        }
        None if entry.is_some_and(|i| media.is_some_and(|m| m.error().is_none()) && crate::laser_draw::draw_media(&painter.with_clip_rect(picture), picture, show, i)) => {}
        None => {
            painter.text(picture.center(), Align2::CENTER_CENTER, glyph, egui::FontId::proportional(26.0), theme::TEXT_FAINT);
        }
    }
    let border = match (playing, response.hovered()) {
        (true, _) => Stroke::new(2.0, theme::ACCENT),
        (false, true) => Stroke::new(1.0, theme::TEXT_MUTED),
        (false, false) => Stroke::new(1.0, theme::BORDER),
    };
    painter.rect_stroke(picture, corners, border, StrokeKind::Outside);
    if new {
        let text = painter.layout_no_wrap("Nouveau".to_owned(), theme::small_font(), theme::ACCENT);
        let tag = Rect::from_min_size(picture.left_top(), text.size() + Vec2::new(10.0, 4.0));
        painter.rect_filled(tag, corners, Color32::from_black_alpha(200));
        painter.galley(tag.min + Vec2::new(5.0, 2.0), text, theme::ACCENT);
    }
    let name = media.map_or("Aucun", |m| m.name.as_str());
    let color = if playing { theme::ACCENT } else { theme::TEXT };
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), theme::small_font(), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(PICTURE.x);
    let galley = painter.layout_job(job);
    painter.galley(egui::pos2(rect.left(), picture.bottom() + 3.0), galley, color);
    let tip = media.map_or_else(|| "Rien : la surface ne joue plus de média".to_owned(), |m| m.error().map_or_else(|| m.name.clone(), |e| format!("{}\n{e}", m.name)));
    let starred = favourite.is_some_and(|favourite| star(ui, picture, &response, favourite));
    (response.on_hover_text(tip), starred)
}

/// The star in the corner of a tile's picture: always there on a favourite,
/// else while the pointer is on the tile. Whether it was clicked.
fn star(ui: &Ui, picture: Rect, tile: &egui::Response, favourite: bool) -> bool {
    if !favourite && !tile.contains_pointer() {
        return false;
    }
    let corner = Rect::from_min_size(picture.right_top() - Vec2::new(STAR, 0.0), Vec2::splat(STAR));
    // Laid after the tile: the click is the star's, not the tile's.
    let response = ui.interact(corner, tile.id.with("favori"), Sense::click());
    let color = if favourite || response.hovered() { theme::ACCENT } else { theme::TEXT };
    ui.painter().rect_filled(corner, CornerRadius::same(4), Color32::from_black_alpha(160));
    ui.painter().text(corner.center(), Align2::CENTER_CENTER, icon::STAR, egui::FontId::proportional(16.0), color);
    response.on_hover_text(if favourite { "Retirer des favoris" } else { "Ajouter aux favoris" }).clicked()
}

/// The inspector's button: the picture `texture`, or the laser drawing
/// `playing`, with « Choisir » on it. Whether it was clicked.
pub fn picture_button(ui: &mut Ui, texture: Option<egui::TextureId>, show: &Show, playing: Option<usize>) -> bool {
    let (rect, response) = ui.allocate_exact_size(PICTURE, Sense::click());
    let corners = CornerRadius::same(4);
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(rect, corners, Color32::BLACK);
    if let Some(texture) = texture {
        painter.image(texture, rect, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    let laser = playing.is_some_and(|i| crate::laser_draw::draw_media(&painter.with_clip_rect(rect), rect, show, i));
    if (texture.is_none() && !laser) || response.hovered() {
        painter.rect_filled(rect, corners, Color32::from_black_alpha(140));
        painter.text(rect.center(), Align2::CENTER_CENTER, format!("{}  Choisir", icon::SQUARES_FOUR), theme::body_font(), theme::TEXT);
    }
    let border = if response.hovered() { theme::ACCENT } else { theme::BORDER };
    painter.rect_stroke(rect, corners, Stroke::new(1.0, border), StrokeKind::Outside);
    response.on_hover_text("Ouvrir la grille des médias").clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::{Shape, Surface};
    use egui::Pos2;

    fn file(path: &str) -> Media {
        crate::media::from_file(Path::new(path)).unwrap()
    }

    /// Three surfaces, the last a mask, and a library of files.
    fn show() -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        for name in ["Étoile", "Panneau", "Cache"] {
            show.add_surface(Surface::new(name, Shape::Quad([Pos2::ZERO, Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)])));
        }
        show.surfaces[2].mask = true;
        show.library = ["/v/Tribal/Totem.mp4", "/v/Tribal/Lave.mov", "/v/neon/Onde.mp4", "/images/Logo.png"].map(file).to_vec();
        show
    }

    fn found(show: &Show, grid: &MediaGrid) -> Vec<String> {
        grid.entries(show).into_iter().map(|i| show.library[i].name.clone()).collect()
    }

    #[test]
    fn folders_are_those_of_the_files_once_each_by_name() {
        let show = show();
        let names: Vec<String> = folders(&show.library).into_iter().map(folder_name).collect();
        assert_eq!(names, ["images", "neon", "Tribal"]);
    }

    #[test]
    fn search_category_and_folder_narrow_the_grid_together() {
        let show = show();
        let all = MediaGrid::default();
        assert_eq!(found(&show, &all).len(), 4);
        let tribal = MediaGrid { folder: Some("/v/Tribal".into()), ..all.clone() };
        assert_eq!(found(&show, &tribal).len(), 2);
        let searched = MediaGrid { query: " LAV ".into(), ..tribal };
        assert_eq!(found(&show, &searched).len(), 1);
        let images = MediaGrid { shelf: Shelf::Of(Category::Image), ..all };
        assert_eq!(found(&show, &images).len(), 1);
    }

    #[test]
    fn effects_are_not_offered() {
        let show = Show::empty(Path::new("pas-de-materiaux"));
        assert!(show.library.iter().any(|m| m.category == Category::Effect), "the built-in effects");
        assert!(MediaGrid::default().entries(&show).into_iter().all(|i| show.library[i].category != Category::Effect));
    }

    #[test]
    fn favourites_and_the_last_ones_played_have_their_own_shelf() {
        let mut show = show();
        let favourites = MediaGrid { shelf: Shelf::Favourites, ..MediaGrid::default() };
        let mut recent = MediaGrid::default();
        recent.choose(Shelf::Recent, &show);
        assert!(found(&show, &favourites).is_empty() && found(&show, &recent).is_empty());
        show.media_marks.toggle_favourite(&show.library[1].clone());
        play(&mut show, &[0], Some(3));
        play(&mut show, &[0], Some(0));
        play(&mut show, &[], Some(2));
        play(&mut show, &[0], None);
        assert_eq!(found(&show, &favourites), ["Lave"]);
        recent.choose(Shelf::Recent, &show);
        assert_eq!(found(&show, &recent), ["Totem", "Logo"], "played on a surface, the latest first");
        play(&mut show, &[0], Some(3));
        assert_eq!(found(&show, &recent), ["Totem", "Logo"], "nothing moves under the pointer");
    }

    #[test]
    fn several_surfaces_receive_the_same_media_but_never_a_mask() {
        let mut show = show();
        show.choose_media(&[0, 1, 2]);
        let targets = show.media_targets();
        assert_eq!(targets, [0, 1]);
        play(&mut show, &targets, Some(3));
        assert_eq!([0, 1, 2].map(|s| show.live.media(Setting::SurfaceMedia(s))), [Some(3), Some(3), None]);
    }

    #[test]
    fn the_choice_follows_its_surface_when_another_is_deleted() {
        let mut show = show();
        show.choose_media(&[1]);
        show.delete_surface(0);
        assert_eq!(show.media_targets(), [0], "the panel, one place down");
        show.delete_surface(0);
        assert!(show.media_targets().is_empty());
    }

    /// One frame of the grid with these events at `time`.
    fn frame(ctx: &egui::Context, show: &mut Show, time: f64, events: Vec<egui::Event>) -> egui::FullOutput {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        let input = egui::RawInput { time: Some(time), events, screen_rect: Some(screen), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| media_grid(ui.ctx(), show, &Layers::default()));
        output.textures_delta.clear();
        output
    }

    /// Where a text is drawn.
    fn place_of(output: &egui::FullOutput, text: &str) -> Pos2 {
        fn find(shape: &egui::Shape, text: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(list) => list.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|s| find(&s.shape, text)).unwrap_or_else(|| panic!("« {text} » not drawn"))
    }

    /// Presses and releases the button at `at`, from `time` on.
    fn click(ctx: &egui::Context, show: &mut Show, time: f64, at: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(ctx, show, time, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, show, time + 0.02, Vec::new());
        frame(ctx, show, time + 0.04, vec![button(true)]);
        frame(ctx, show, time + 0.06, vec![button(false)]);
    }

    #[test]
    fn only_the_pictures_on_screen_are_asked_for() {
        let mut show = show();
        show.library = (0..500).map(|n| file(&format!("/v/{n:03}.mp4"))).collect();
        show.choose_media(&[0]);
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        let mut layers = Layers::default();
        for time in 0..3 {
            layers = Layers::default();
            let input = egui::RawInput { time: Some(f64::from(time)), screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| media_grid(ui.ctx(), &mut show, &layers)).textures_delta.clear();
        }
        let asked = layers.asked();
        assert!(asked.contains(&0) && (5..80).contains(&asked.len()), "{asked:?}");
    }

    #[test]
    fn a_picture_moves_once_the_pointer_has_stayed_on_it() {
        let mut grid = MediaGrid::default();
        grid.hover(Some(2), 10.0);
        assert_eq!(grid.moving(10.1), None, "the pointer only crosses it");
        grid.hover(Some(2), 11.0);
        assert_eq!(grid.moving(11.25), Some((2, 1.0)));
        grid.hover(Some(3), 11.3);
        assert_eq!(grid.moving(11.4), None, "another one waits its turn");
        grid.hover(None, 11.5);
        assert_eq!(grid.moving(20.0), None);
    }

    #[test]
    fn with_essayer_a_click_changes_the_plan_only_and_closes_the_grid() {
        let ctx = egui::Context::default();
        let mut show = show();
        show.choose_media(&[0]);
        let name = show.library[2].name.clone();
        frame(&ctx, &mut show, 0.0, Vec::new());
        let button = place_of(&frame(&ctx, &mut show, 0.1, Vec::new()), &format!("{}  Essayer", icon::EYE));
        click(&ctx, &mut show, 0.2, button);
        let picture = place_of(&frame(&ctx, &mut show, 1.0, Vec::new()), &name);
        click(&ctx, &mut show, 1.1, picture);
        assert!(show.media_grid.is_none());
        assert_eq!((show.tried_on(0), show.live.media(Setting::SurfaceMedia(0))), (Some(Some(2)), None));
        show.choose_media(&[0]);
        assert!(show.media_grid.as_ref().is_some_and(|g| g.trying), "« Autre média » goes on trying");
        play(&mut show, &[0], Some(1));
        assert_eq!(show.tried_on(0), None, "played: no longer tried");
    }

    #[test]
    fn a_click_on_the_star_marks_the_media_without_playing_it() {
        let ctx = egui::Context::default();
        let mut show = show();
        show.choose_media(&[0]);
        let name = show.library[2].name.clone();
        frame(&ctx, &mut show, 0.0, Vec::new());
        let under = place_of(&frame(&ctx, &mut show, 0.1, Vec::new()), &name);
        // The star shows once the pointer is on the picture, over the name.
        frame(&ctx, &mut show, 0.15, vec![egui::Event::PointerMoved(under - Vec2::new(0.0, 40.0))]);
        let star = place_of(&frame(&ctx, &mut show, 0.2, Vec::new()), icon::STAR);
        click(&ctx, &mut show, 0.3, star);
        assert!(show.media_marks.is_favourite(&show.library[2]));
        assert_eq!(show.live.media(Setting::SurfaceMedia(0)), None, "not played");
    }

    #[test]
    fn a_click_on_a_picture_plays_it_and_the_grid_stays_until_escape() {
        let ctx = egui::Context::default();
        let mut show = show();
        show.choose_media(&[0, 1]);
        let name = show.library[2].name.clone();
        frame(&ctx, &mut show, 0.0, Vec::new());
        let at = place_of(&frame(&ctx, &mut show, 0.1, Vec::new()), &name);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(&ctx, &mut show, 0.2, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, &mut show, 0.3, vec![button(true)]);
        frame(&ctx, &mut show, 0.35, vec![button(false)]);
        assert_eq!([0, 1].map(|s| show.live.media(Setting::SurfaceMedia(s))), [Some(2), Some(2)]);
        assert!(show.media_grid.is_some(), "open, to try another one");
        let escape = egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(&ctx, &mut show, 1.0, vec![escape]);
        assert!(show.media_grid.is_none());
    }
}
