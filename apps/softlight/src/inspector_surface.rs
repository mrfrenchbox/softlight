//! Surface inspector sections for what the surface plays: the media's
//! settings for this surface only (same media, another speed elsewhere),
//! colour correction and blend mode. Every number has its MIDI and tempo
//! buttons, and every change is stored in the scene with "Mettre à jour".
//! Then the sections about its geometry, shared by every scene and not
//! stored in scenes: cut-outs, calibration (fine warp, soft edges, the
//! picture's frame) and exact corners. Last, `played_on`, for the media
//! inspector.
//!
//! Called by `inspector::surface_panel` (and `media_panel` for
//! `played_on`), every frame they are shown, on the window's thread.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;

use crate::model::{Focus, Show};
use crate::state::{Adjust, BLEND_MODES, Setting, Value};
use crate::theme;
use crate::widgets::{origin_chip, section_header, setting_row};

/// The media settings of one surface, starting from the media's own.
pub fn media_settings(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(media) = show.live.media(Setting::SurfaceMedia(index)) else { return };
    let Some(entry) = show.library.get(media) else { return };
    if !entry.inputs().iter().any(|i| i.kind != crate::isf::InputKind::Image) {
        return;
    }
    let name = entry.name.clone();
    section_header(ui, &format!("Réglages de « {name} » ici"), None);
    ui.label(RichText::new("Valables pour cette surface seulement : le même média peut tourner plus vite ailleurs.").small().color(theme::TEXT_FAINT));
    let defaults = show.media_params(media);
    crate::laser_media_ui::surface_notes(ui, show, index, media);
    crate::inspector_inputs::input_rows(ui, show, media, &defaults, &|key| Setting::SurfaceParam(index, key));
    let overridden = show.live.iter().any(|(s, _)| matches!(s, Setting::SurfaceParam(i, _) | Setting::SurfaceParamFx(i, _) if *i == index));
    ui.horizontal(|ui| {
        if ui.add_enabled(overridden, egui::Button::new(format!("{}  Reprendre les réglages du média", icon::ARROW_COUNTER_CLOCKWISE))).clicked() {
            let own: Vec<Setting> = show.live.iter().map(|(s, _)| *s).filter(|s| matches!(s, Setting::SurfaceParam(i, _) | Setting::SurfaceParamFx(i, _) if *i == index)).collect();
            for setting in own {
                show.unset_by_hand(setting);
            }
        }
        if ui.button(format!("{}  Média", icon::FILM_STRIP)).on_hover_text("Ouvrir le média et ses réglages par défaut").clicked() {
            show.focus = Focus::Media(media);
        }
    });
    if let Some(group) = show.live.index(Setting::SurfaceSpan(index)) {
        let group_name = show.groups.get(group).map_or("?", |g| g.name.as_str()).to_owned();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}  Image étalée sur le groupe « {group_name} »", icon::FRAME_CORNERS)).small().color(theme::ACCENT));
            if ui.small_button("Voir le groupe").clicked() {
                show.focus = Focus::Group(group);
            }
        });
    }
}

/// Colour correction and blend mode of a surface.
pub fn look_settings(ui: &mut Ui, show: &mut Show, index: usize) {
    section_header(ui, "Correction de couleur", None);
    for adjust in Adjust::ALL {
        setting_row(ui, show, adjust.label(), Setting::SurfaceAdjust(index, adjust), adjust.neutral());
    }
    let setting = Setting::SurfaceBlend(index);
    let current = show.live.index(setting).unwrap_or(0);
    let mut chosen = current;
    ui.horizontal(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new("Fusion").color(theme::TEXT_MUTED)));
        egui::ComboBox::from_id_salt(("blend", index))
            .selected_text(BLEND_MODES.get(current).copied().unwrap_or("Normal"))
            .show_ui(ui, |ui| {
                for (i, name) in BLEND_MODES.iter().enumerate() {
                    ui.selectable_value(&mut chosen, i, *name);
                }
            });
        origin_chip(ui, show, setting);
    });
    if chosen != current {
        show.set_by_hand(setting, Value::Index(Some(chosen)));
    }
}

/// Holes in the surface: parts that must not be projected.
pub fn cutouts_section(ui: &mut Ui, show: &mut Show, index: usize) {
    let count = show.surfaces.get(index).map_or(0, |s| s.cutouts.len());
    section_header(ui, "Découpes", Some(count));
    ui.label(RichText::new("Des zones de la surface qui ne reçoivent rien (une porte, une fenêtre…). Elles suivent la surface quand on la déforme.").small().color(theme::TEXT_FAINT));
    let mut remove = None;
    let sizes: Vec<usize> = show.surfaces[index].cutouts.iter().map(|c| c.points.len()).collect();
    for (c, points) in sizes.into_iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{}  Découpe {} · {points} points", icon::SCISSORS, c + 1));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::icon_button(ui, icon::TRASH, "Supprimer la découpe", false).clicked() {
                    remove = Some(c);
                }
            });
        });
    }
    if let Some(c) = remove {
        show.surfaces[index].cutouts.remove(c);
    }
    ui.horizontal(|ui| {
        if ui.button(format!("{}  Rectangle", icon::PLUS)).on_hover_text("Une découpe à 4 coins au milieu, à ajuster en glissant ses coins carrés").clicked() {
            show.surfaces[index].cutouts.push(crate::surfaces::Cutout::centered());
        }
        if ui.button(format!("{}  Point par point", icon::PEN_NIB)).on_hover_text("Clique le contour sur le plan, reclique le premier point pour fermer").clicked() {
            show.aids.start_pen(crate::model::PenTarget::Cutout(index));
        }
    });
}

/// Grid sizes offered for the fine warp: label, cells per side.
const WARP_SIZES: [(&str, usize); 4] = [("Non", 0), ("3 × 3", 2), ("4 × 4", 3), ("6 × 6", 5)];

/// Fine warp, soft edges and the picture's frame: calibration shared by
/// every scene, like the shape.
pub fn calibration_section(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(surface) = show.surfaces.get_mut(index) else { return };
    section_header(ui, "Calage", None);
    ui.label(RichText::new("Commun à toutes les scènes, comme la forme.").small().color(theme::TEXT_FAINT));
    let current = surface.warp.as_ref().map_or(0, |g| g.cols);
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new("Grille fine").color(theme::TEXT_MUTED)))
            .on_hover_text("Des points en plus (losanges violets) pour épouser une surface courbe ou inégale");
        for (label, cells) in WARP_SIZES {
            if ui.add(crate::widgets::choice_button(current == cells, label)).clicked() && current != cells {
                surface.warp = (cells > 0).then(|| crate::warp::WarpGrid::new(cells, cells));
            }
        }
    });
    if surface.warp.as_ref().is_some_and(|g| !g.is_flat()) && ui.small_button("Remettre la grille à plat").clicked() {
        surface.warp = surface.warp.as_ref().map(|g| crate::warp::WarpGrid::new(g.cols, g.rows));
    }
    let frame = &mut surface.frame;
    let feather = &mut surface.feather;
    // The fit buttons come further down, in the inspector's « Ajuster »
    // section (`surface_fit_ui`), after the corner fields.
    number(ui, "Bords adoucis", feather, 0.0..=0.3, "Fond l'image vers le noir près des bords et des découpes, pour cacher un calage imparfait");
    ui.label(RichText::new("Image dans la surface").small().color(theme::TEXT_MUTED));
    number(ui, "Zoom", &mut frame.zoom, 0.25..=4.0, "1 : toute l'image · plus : on agrandit une partie");
    number(ui, "Décalage X", &mut frame.offset.x, -1.0..=1.0, "Déplace l'image dans la surface");
    number(ui, "Décalage Y", &mut frame.offset.y, -1.0..=1.0, "Déplace l'image dans la surface");
    number(ui, "Rotation", &mut frame.rotation, -180.0..=180.0, "Tourne l'image dans la surface, en degrés");
    if !frame.is_plain() && ui.small_button("Image entière, droite").clicked() {
        *frame = crate::surfaces::PictureFrame::default();
    }
}

/// Exact positions of a surface's corners, in metres on the plan, for
/// precise placement (a click-drag on a value moves it finely). Not shown
/// for a shape of more than `MAX_FIELDS` points; a locked shape keeps its
/// corners.
pub fn corner_fields(ui: &mut Ui, show: &mut Show, index: usize) {
    const MAX_FIELDS: usize = 12;
    moved_note(ui, show.surface_move(index));
    let Some(surface) = show.surfaces.get_mut(index) else { return };
    let handles = surface.shape.handles();
    if handles.len() > MAX_FIELDS {
        return;
    }
    egui::CollapsingHeader::new(RichText::new("Coins (en mètres)").small().color(theme::TEXT_MUTED))
        .id_salt(("corners", index))
        .show(ui, |ui| {
            let names = match surface.shape {
                crate::surfaces::Shape::Quad(_) => vec!["Haut gauche", "Haut droit", "Bas droit", "Bas gauche"],
                crate::surfaces::Shape::Ellipse { .. } => vec!["Bord droit", "Bord bas"],
                _ => Vec::new(),
            };
            for (i, mut point) in handles.into_iter().enumerate() {
                let label = names.get(i).map_or_else(|| format!("Point {}", i + 1), |n| (*n).to_owned());
                let changed = ui
                    .horizontal(|ui| {
                        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)));
                        let x = ui.add(egui::DragValue::new(&mut point.x).speed(0.005).max_decimals(3).prefix("x ")).changed();
                        let y = ui.add(egui::DragValue::new(&mut point.y).speed(0.005).max_decimals(3).prefix("y ")).changed();
                        x || y
                    })
                    .inner;
                if changed && !surface.locked {
                    surface.shape.set_handle(i, point);
                }
            }
            ui.label(RichText::new("Sur le plan : flèches du clavier pour déplacer le coin choisi (Maj : ×10), Ctrl en glissant pour un réglage fin, Alt pour couper l'aimant.").small().color(theme::TEXT_FAINT));
        });
}

/// Says that a big timeline has something elsewhere than on the plan.
pub fn moved_note(ui: &mut Ui, moved: Option<crate::moved::Move>) {
    if let Some(moved) = moved {
        ui.label(RichText::new(format!("Déplacé par la grande timeline : {}. Sa place sur le plan ne change pas.", moved.text())).small().color(theme::ACCENT));
    }
}

/// A labelled slider for a calibration value (shared, no MIDI or tempo).
fn number(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, tip: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)));
        ui.add(egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits).max_decimals(2)).on_hover_text(tip);
    });
}

/// Surfaces playing a media right now, to jump to their own settings.
pub fn played_on(ui: &mut Ui, show: &mut Show, media: usize) {
    let surfaces: Vec<(usize, String)> = show
        .surfaces
        .iter()
        .enumerate()
        .filter(|(i, _)| show.live.media(Setting::SurfaceMedia(*i)) == Some(media))
        .map(|(i, s)| (i, s.name.clone()))
        .collect();
    if surfaces.is_empty() {
        return;
    }
    section_header(ui, "Joué sur", Some(surfaces.len()));
    ui.label(RichText::new("Clique une surface pour lui donner ses propres réglages (vitesse, taille…).").small().color(theme::TEXT_FAINT));
    ui.horizontal_wrapped(|ui| {
        for (surface, name) in surfaces {
            let own = show.live.iter().any(|(s, _)| matches!(s, Setting::SurfaceParam(i, _) if *i == surface));
            let label = if own { format!("{}  {name} · réglé", icon::SQUARES_FOUR) } else { format!("{}  {name}", icon::SQUARES_FOUR) };
            if ui.button(label).clicked() {
                show.focus = Focus::Surface(surface);
            }
        }
    });
}
