//! Right side bar: everything about what is in focus — fixtures, a surface,
//! a media, an output, a scene or a cue. Settings changed here go to the
//! live state; "Mettre à jour" writes them into the current scene.

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::canvas_draw::Scene as DrawScene;
use crate::layers::Layers;
use crate::media::Category;
use crate::model::{Clip, Focus, Show};
use crate::outputs::{DISPLAYS, RESOLUTIONS};
use crate::sidebar::category_icon;
use crate::state::{EffectSlot, Setting, Value};
use crate::theme;
use crate::widgets::{chip, origin_chip, param_row, section_header};

pub fn inspector(ui: &mut Ui, show: &mut Show, layers: &Layers) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match show.focus {
            Focus::Media(index) => media_panel(ui, show, index, layers),
            Focus::Surface(index) => surface_panel(ui, show, index),
            Focus::Output(index) => output_panel(ui, show, index, layers),
            Focus::Scene(index) => scene_panel(ui, show, index),
            Focus::Cue(index) => cue_panel(ui, show, index),
            Focus::Fixtures => crate::inspector_fixtures::fixtures_panel(ui, show),
        });
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

// ---------------------------------------------------------------- media

fn media_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
    let Some(media) = show.library.get(index).cloned() else {
        return;
    };
    ui.label(RichText::new(format!("{}  {}", category_icon(media.category), media.name)).heading());
    chip(ui, media.category.label(), theme::TEXT_MUTED);
    preview(ui, layers.preview());
    ui.label(RichText::new(media.explanation()).color(theme::TEXT_MUTED));
    let sliders = media.sliders();
    if !sliders.is_empty() {
        section_header(ui, "Réglages (mémorisés dans les scènes)", None);
        for (param, label) in sliders {
            let value = show.media_params(index).get(param);
            param_row(
                ui,
                show,
                label,
                Setting::MediaParam(index, param.into()),
                value,
            );
        }
    }
    section_header(ui, "Jouer sur une surface", None);
    hint(ui, "Glisse-le sur une surface du plan, ou choisis-la ici :");
    let names: Vec<String> = show.surfaces.iter().map(|s| s.name.clone()).collect();
    ui.horizontal_wrapped(|ui| {
        for (surface, name) in names.iter().enumerate() {
            if !show.surfaces[surface].mask
                && ui.button(format!("{}  {name}", icon::PLAY)).clicked()
            {
                show.set_surface_media(surface, index);
            }
        }
    });
}

fn preview(ui: &mut Ui, texture: Option<egui::TextureId>) {
    let Some(texture) = texture else { return };
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::hover());
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    ui.painter()
        .rect_filled(rect, CornerRadius::same(theme::RADIUS), Color32::BLACK);
    ui.painter().image(texture, rect, uv, Color32::WHITE);
}

// ---------------------------------------------------------------- surface

fn surface_panel(ui: &mut Ui, show: &mut Show, index: usize) {
    let Some(surface) = show.surfaces.get_mut(index) else {
        return;
    };
    ui.label(
        RichText::new(format!(
            "{}  {}",
            surface.shape.icon(),
            surface.shape.kind_label()
        ))
        .heading(),
    );
    ui.add(egui::TextEdit::singleline(&mut surface.name).desired_width(f32::INFINITY));
    hint(
        ui,
        "La forme est commune à toutes les scènes ; ce qu'elle joue (média, effets, opacité) est mémorisé dans chaque scène.",
    );
    let is_mask = surface.mask;
    if !is_mask {
        section_header(ui, "Média", None);
        media_picker(ui, show, index);
        effects(ui, show, index);
        section_header(ui, "Affichage", None);
        param_row(ui, show, "Opacité", Setting::SurfaceOpacity(index), 1.0);
    }
    let mut visible = show.live.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false));
    ui.horizontal(|ui| {
        if ui.checkbox(&mut visible, "Visible").changed() {
            show.live
                .set(Setting::SurfaceVisible(index), Value::Flag(visible));
        }
        origin_chip(ui, show, Setting::SurfaceVisible(index));
    });
    let surface = &mut show.surfaces[index];
    ui.checkbox(
        &mut surface.mask,
        "Masque (cache en noir ce qui est dessous)",
    );
    ui.checkbox(&mut surface.locked, "Verrouiller la forme");
    hint(
        ui,
        &format!(
            "{} poignée(s) · glisse-les sur le plan en mode Édition",
            surface.shape.handles().len()
        ),
    );
    section_header(ui, "Actions", None);
    surface_actions(ui, show, index);
}

fn media_picker(ui: &mut Ui, show: &mut Show, index: usize) {
    let current = show.live.media(Setting::SurfaceMedia(index));
    let label = current
        .and_then(|m| show.library.get(m))
        .map_or("Aucun".to_owned(), |m| m.name.clone());
    let mut chosen: Option<Option<usize>> = None;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("surface-media", index))
            .selected_text(label)
            .width(ui.available_width() - 90.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_none(), "Aucun").clicked() {
                    chosen = Some(None);
                }
                for category in [
                    Category::Image,
                    Category::Video,
                    Category::Material,
                    Category::Live,
                ] {
                    ui.label(
                        RichText::new(category.label())
                            .small()
                            .color(theme::TEXT_FAINT),
                    );
                    for (m, media) in show
                        .library
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.category == category)
                    {
                        if ui
                            .selectable_label(current == Some(m), &media.name)
                            .clicked()
                        {
                            chosen = Some(Some(m));
                        }
                    }
                }
            });
        origin_chip(ui, show, Setting::SurfaceMedia(index));
    });
    if let Some(choice) = chosen {
        show.live
            .set(Setting::SurfaceMedia(index), Value::Media(choice));
    }
}

fn effects(ui: &mut Ui, show: &mut Show, index: usize) {
    let setting = Setting::SurfaceEffects(index);
    let list: Vec<EffectSlot> = show.live.effects(setting).to_vec();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Effets, appliqués de haut en bas")
                .small()
                .color(theme::TEXT_MUTED),
        );
        origin_chip(ui, show, setting);
    });
    let mut edited = list.clone();
    let mut remove = None;
    for (position, slot) in edited.iter_mut().enumerate() {
        let name = show
            .library
            .get(slot.media)
            .map_or("?", |m| m.name.as_str())
            .to_owned();
        ui.horizontal(|ui| {
            ui.add_sized(
                [crate::widgets::LABEL_WIDTH, theme::ROW_HEIGHT],
                egui::Label::new(RichText::new(name)).truncate(),
            );
            ui.add(egui::Slider::new(&mut slot.amount, 0.0..=1.0).show_value(false));
            if crate::widgets::icon_button(ui, icon::TRASH, "Retirer l'effet", false).clicked() {
                remove = Some(position);
            }
        });
    }
    if let Some(position) = remove {
        edited.remove(position);
    }
    if edited != list {
        show.live.set(setting, Value::Effects(edited));
    }
    let catalogue: Vec<(usize, String)> = show
        .library
        .iter()
        .enumerate()
        .filter(|(_, m)| m.category == Category::Effect)
        .map(|(i, m)| (i, m.name.clone()))
        .collect();
    egui::ComboBox::from_id_salt(("add-effect", index))
        .selected_text(format!("{}  Ajouter un effet", icon::PLUS))
        .show_ui(ui, |ui| {
            for (m, name) in catalogue {
                if ui.selectable_label(false, name).clicked() {
                    show.set_surface_media(index, m);
                }
            }
        });
}

/// Actions on one surface, shared by the inspector and the right-click menu.
pub fn surface_actions(ui: &mut Ui, show: &mut Show, index: usize) {
    if ui
        .button(format!("{}  Monter d'un calque", icon::ARROW_UP))
        .clicked()
    {
        crate::surfaces::move_layer(show, index, 1);
        ui.close();
    }
    if ui
        .button(format!("{}  Descendre d'un calque", icon::ARROW_DOWN))
        .clicked()
    {
        crate::surfaces::move_layer(show, index, -1);
        ui.close();
    }
    if ui.button(format!("{}  Dupliquer", icon::COPY)).clicked() {
        show.duplicate_surface(index);
        ui.close();
    }
    if ui
        .button(format!(
            "{}  Nouvelle cue avec cette surface",
            icon::LIGHTNING
        ))
        .clicked()
    {
        show.focus = Focus::Surface(index);
        show.new_cue_from_selection();
        ui.close();
    }
    if ui
        .button(format!(
            "{}  Exporter les surfaces en SVG…",
            icon::FILE_ARROW_UP
        ))
        .clicked()
    {
        crate::svg::export_with_dialog(show);
        ui.close();
    }
    if ui
        .button(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER))
        .clicked()
    {
        show.delete_surface(index);
        ui.close();
    }
}

// ---------------------------------------------------------------- output

fn output_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
    let Some(output) = show.outputs.get(index).cloned() else {
        return;
    };
    ui.label(RichText::new(format!("{}  {}", output.kind.icon(), output.kind.label())).heading());
    hint(
        ui,
        "Une sortie ne choisit pas de média : elle diffuse la zone du plan encadrée en bleu, avec toutes les surfaces qui s'y trouvent. Déplace ou redimensionne le cadre sur le plan.",
    );
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(
            width,
            width * output.region.height() / output.region.width(),
        ),
        Sense::hover(),
    );
    let scene = DrawScene {
        show: &*show,
        layers,
        t: crate::canvas_draw::Transform {
            origin: egui::Pos2::ZERO,
            zoom: 1.0,
        },
        time: ui.input(|i| i.time),
    };
    crate::surface_draw::draw_output_preview(ui.painter(), &scene, output.region, rect);
    crate::outputs::preview_frame(ui.painter(), rect);
    let o = &mut show.outputs[index];
    ui.add(egui::TextEdit::singleline(&mut o.name).desired_width(f32::INFINITY));
    ui.checkbox(&mut o.enabled, "Sortie active");
    section_header(ui, "Appareil", None);
    egui::ComboBox::from_label("Écran physique")
        .selected_text(DISPLAYS.get(o.display).copied().unwrap_or(""))
        .show_ui(ui, |ui| {
            for (i, name) in DISPLAYS.iter().enumerate() {
                ui.selectable_value(&mut o.display, i, *name);
            }
        });
    let resolution = |i: usize| {
        RESOLUTIONS
            .get(i)
            .map_or_else(String::new, |(w, h)| format!("{w} × {h}"))
    };
    egui::ComboBox::from_label("Résolution")
        .selected_text(resolution(o.resolution))
        .show_ui(ui, |ui| {
            for i in 0..RESOLUTIONS.len() {
                ui.selectable_value(&mut o.resolution, i, resolution(i));
            }
        });
    hint(
        ui,
        &format!(
            "Zone diffusée : {:.1} × {:.1} m sur le plan",
            o.region.width(),
            o.region.height()
        ),
    );
}

// ---------------------------------------------------------------- scene and cue

fn scene_panel(ui: &mut Ui, show: &mut Show, index: usize) {
    let current = show.current_scene == Some(index);
    let Some(scene) = show.scenes.get_mut(index) else {
        return;
    };
    ui.label(RichText::new(format!("{}  Scène", icon::FILM_SLATE)).heading());
    ui.add(egui::TextEdit::singleline(&mut scene.name).desired_width(f32::INFINITY));
    hint(
        ui,
        "Une scène mémorise tous les réglages : médias et effets des surfaces, couleurs, intensités, mouvements, pixel mapping. Les formes et positions restent communes à toutes les scènes.",
    );
    ui.add(egui::Slider::new(&mut scene.fade, 0.0..=10.0).text("Fondu (s)"));
    hint(
        ui,
        &format!(
            "{} réglage(s) mémorisé(s) · timeline : {} couloir(s)",
            scene.state.len(),
            scene.timeline.lanes.len()
        ),
    );
    ui.horizontal(|ui| {
        if ui.button(format!("{}  Lancer", icon::PLAY)).clicked() {
            show.launch_scene(index);
        }
        if current
            && ui
                .add_enabled(
                    show.scene_modified(),
                    egui::Button::new(format!("{}  Mettre à jour", icon::FLOPPY_DISK)),
                )
                .clicked()
        {
            show.update_scene();
        }
        if ui
            .button(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER))
            .clicked()
        {
            show.scenes.remove(index);
            show.current_scene = None;
            show.clip = None;
            show.focus = Focus::Fixtures;
        }
    });
}

fn cue_panel(ui: &mut Ui, show: &mut Show, index: usize) {
    let running = show.cue_running(index);
    let labels: Vec<(Setting, String)> = show
        .cues
        .get(index)
        .map(|c| {
            c.state
                .iter()
                .map(|(s, _)| (*s, show.setting_label(*s)))
                .collect()
        })
        .unwrap_or_default();
    let Some(cue) = show.cues.get_mut(index) else {
        return;
    };
    ui.label(RichText::new(format!("{}  Cue", icon::LIGHTNING)).heading());
    ui.add(egui::TextEdit::singleline(&mut cue.name).desired_width(f32::INFINITY));
    hint(
        ui,
        "Une cue ne contient que quelques réglages (et éventuellement une animation). Elle se lance par-dessus la scène sans l'effacer.",
    );
    section_header(ui, "Réglages de la cue", Some(labels.len()));
    let mut remove = None;
    for (setting, label) in &labels {
        ui.horizontal(|ui| {
            ui.label(label);
            if crate::widgets::icon_button(ui, icon::X, "Retirer de la cue", false).clicked() {
                remove = Some(*setting);
            }
        });
    }
    if let Some(setting) = remove {
        cue.state = cue.state.subset(|s| s != setting);
    }
    ui.horizontal(|ui| {
        let label = if running {
            format!("{}  Arrêter", icon::STOP)
        } else {
            format!("{}  Lancer", icon::PLAY)
        };
        if ui.button(label).clicked() {
            show.toggle_cue(index);
        }
        if ui
            .button(format!("{}  Animation", icon::WAVE_SINE))
            .on_hover_text("Voir et éditer son animation en bas")
            .clicked()
        {
            show.clip = Some(Clip::Cue(index));
        }
        if ui
            .button(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER))
            .clicked()
        {
            show.active_cues.retain(|(i, _)| *i != index);
            show.cues.remove(index);
            show.clip = None;
            show.focus = Focus::Fixtures;
        }
    });
}
