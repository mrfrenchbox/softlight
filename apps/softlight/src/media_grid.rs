//! « Choisir un média »: a large grid of pictures over the plan, to choose
//! what one or several surfaces play. Decided with the user on 24 December
//! 2026, in place of a menu of names (`docs/roadmap.md`, 2.1).
//!
//! `Show::choose_media` opens it (the inspector of a surface or of a
//! group, the right-click menu of a surface); `media_grid` draws it, every
//! frame it is open, on the window's thread (`DesignApp::frame`). A click
//! plays the media at once and leaves the grid open, a double click also
//! closes it. What it holds is in the show (`Show::media_grid`, never
//! saved) because `Layers::update` draws the thumbnails while it is open.

use std::path::{Path, PathBuf};

use egui::{Align2, Color32, CornerRadius, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::media::{Category, Media, Source};
use crate::model::Show;
use crate::sidebar::category_icon;
use crate::state::{Setting, Value};
use crate::surface_id::SurfaceId;
use crate::theme;
use crate::widgets::choice_button;

/// What a surface plays: every category but the effects, laid over it.
const PLAYED: [Category; 4] = [Category::Video, Category::Image, Category::Material, Category::Live];
/// A tile: its picture, and its name below.
const PICTURE: Vec2 = Vec2::new(160.0, 90.0);
const NAME_HEIGHT: f32 = 20.0;
const GAP: f32 = 10.0;
/// Width of the folders' column.
const FOLDERS_WIDTH: f32 = 150.0;
/// The share of the window the grid covers.
const COVERED: f32 = 0.85;

/// The grid while it is open.
#[derive(Debug, Clone, Default)]
pub struct MediaGrid {
    /// The surfaces that receive the media.
    targets: Vec<SurfaceId>,
    /// The search field.
    query: String,
    /// `None`: every category.
    category: Option<Category>,
    /// Only the files of this folder; `None`: everything.
    folder: Option<PathBuf>,
    /// The search field was given the keyboard.
    focused: bool,
}

impl MediaGrid {
    /// Whether `media` is shown with what is searched and chosen.
    fn shows(&self, media: &Media) -> bool {
        PLAYED.contains(&media.category)
            && self.category.is_none_or(|c| c == media.category)
            && self.folder.as_deref().is_none_or(|f| folder_of(media) == Some(f))
            && media.name.to_lowercase().contains(&self.query.trim().to_lowercase())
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
        self.media_grid = Some(MediaGrid { targets, ..MediaGrid::default() });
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
        Source::Shader(_) => None,
    }
}

/// The folders the library's files are in, by name.
fn folders(library: &[Media]) -> Vec<&Path> {
    let mut list: Vec<&Path> = library.iter().filter_map(folder_of).collect();
    list.sort_unstable_by_key(|f| (folder_name(f).to_lowercase(), *f));
    list.dedup();
    list
}

fn folder_name(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

/// Plays `media` (`None`: nothing) on these surfaces.
fn play(show: &mut Show, surfaces: &[usize], media: Option<usize>) {
    for surface in surfaces {
        show.live.set(Setting::SurfaceMedia(*surface), Value::Media(media));
    }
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
        filters(ui, &mut grid);
        ui.add_space(theme::UNIT);
        ui.horizontal_top(|ui| {
            folder_column(ui, show, &mut grid);
            ui.separator();
            ui.vertical(|ui| close |= tiles(ui, show, &grid, layers));
        });
    });
    close |= modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape));
    show.media_grid = (!close).then_some(grid);
}

/// « Média pour… », the search field, « Fermer »; whether to close.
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

/// The categories, as buttons.
fn filters(ui: &mut Ui, grid: &mut MediaGrid) {
    ui.horizontal(|ui| {
        if ui.add(choice_button(grid.category.is_none(), "Tout")).clicked() {
            grid.category = None;
        }
        for category in PLAYED {
            let label = format!("{}  {}", category_icon(category), category.label());
            if ui.add(choice_button(grid.category == Some(category), &label)).clicked() {
                grid.category = Some(category);
            }
        }
    });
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
fn tiles(ui: &mut Ui, show: &mut Show, grid: &MediaGrid, layers: &Layers) -> bool {
    let none = (grid.query.trim().is_empty()).then_some(None);
    let found = PLAYED.into_iter().flat_map(|c| show.library.iter().enumerate().filter(move |(_, m)| m.category == c));
    let entries: Vec<Option<usize>> = none.into_iter().chain(found.filter(|(_, m)| grid.shows(m)).map(|(i, _)| Some(i))).collect();
    if entries.is_empty() {
        ui.label(RichText::new("Aucun média ne correspond.").color(theme::TEXT_MUTED));
        return false;
    }
    let targets = show.media_targets();
    let tile = PICTURE + Vec2::new(0.0, NAME_HEIGHT);
    let columns = columns_in(ui.available_width());
    let mut close = false;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    egui::ScrollArea::vertical().id_salt("media-tiles").auto_shrink(false).show_rows(ui, tile.y, entries.len().div_ceil(columns), |ui, rows| {
        for row in entries.chunks(columns).skip(rows.start).take(rows.len()) {
            ui.horizontal(|ui| {
                for entry in row {
                    let playing = !targets.is_empty() && targets.iter().all(|t| show.live.media(Setting::SurfaceMedia(*t)) == *entry);
                    let media = entry.and_then(|i| show.library.get(i));
                    let texture = entry.and_then(|i| layers.thumbnail(i));
                    let response = draw_tile(ui, media, texture, playing);
                    if response.clicked() {
                        play(show, &targets, *entry);
                    }
                    close |= response.double_clicked();
                }
            });
        }
    });
    close
}

/// How many tiles fit side by side.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a window's width
fn columns_in(width: f32) -> usize {
    (((width + GAP) / (PICTURE.x + GAP)).floor() as usize).max(1)
}

/// One tile, as a single button.
fn draw_tile(ui: &mut Ui, media: Option<&Media>, texture: Option<egui::TextureId>, playing: bool) -> egui::Response {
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
    let name = media.map_or("Aucun", |m| m.name.as_str());
    let color = if playing { theme::ACCENT } else { theme::TEXT };
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), theme::small_font(), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(PICTURE.x);
    let galley = painter.layout_job(job);
    painter.galley(egui::pos2(rect.left(), picture.bottom() + 3.0), galley, color);
    let tip = media.map_or_else(|| "Rien : la surface ne joue plus de média".to_owned(), |m| m.error().map_or_else(|| m.name.clone(), |e| format!("{}\n{e}", m.name)));
    response.on_hover_text(tip)
}

/// The inspector's button: the picture `texture` with « Choisir » on it.
/// Whether it was clicked.
pub fn picture_button(ui: &mut Ui, texture: Option<egui::TextureId>) -> bool {
    let (rect, response) = ui.allocate_exact_size(PICTURE, Sense::click());
    let corners = CornerRadius::same(4);
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(rect, corners, Color32::BLACK);
    if let Some(texture) = texture {
        painter.image(texture, rect, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    if texture.is_none() || response.hovered() {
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
        show.library.iter().filter(|m| grid.shows(m)).map(|m| m.name.clone()).collect()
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
        let images = MediaGrid { category: Some(Category::Image), ..all };
        assert_eq!(found(&show, &images).len(), 1);
    }

    #[test]
    fn effects_are_not_offered() {
        let show = Show::empty(Path::new("pas-de-materiaux"));
        assert!(show.library.iter().any(|m| m.category == Category::Effect), "the built-in effects");
        assert!(show.library.iter().filter(|m| MediaGrid::default().shows(m)).all(|m| m.category != Category::Effect));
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
