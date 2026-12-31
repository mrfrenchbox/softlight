//! Right side bar: everything about what is in focus — fixtures, a surface,
//! a media, an output, a group, a scene or a cue. Settings changed here go
//! to the live state, held by hand: they pass over the cues and the
//! timeline until a scene is launched or « Revenir à la scène »
//! (`model/by_hand.rs`); "Mettre à jour" writes them into the current
//! scene.
//! Shapes, cut-outs and calibration are shared by every scene instead.
//!
//! `inspector` is drawn by `DesignApp::side_panels` (`main_panels.rs`) every
//! frame, on the window's thread; `show.focus` picks the panel. Fixtures,
//! groups, outputs and parts of the surface panel live in the
//! `inspector_*` modules. Costly views: a media's preview is computed on
//! the graphics card every frame while it has the focus (`layers`), and an
//! output's preview draws its whole picture (`inspector_output`).

use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2};
use egui_phosphor::regular as icon;

use crate::layers::Layers;
use crate::media::Category;
use crate::model::{Clip, Focus, Show, TriggerMode};
use crate::output_window::Monitor;
use crate::sidebar::category_icon;
use crate::state::{EffectSlot, Setting, Value};
use crate::theme;
use crate::widgets::{chip, origin_chip, section_header, setting_row};

/// The inspector: the panel for `show.focus`, in a scroll area.
/// `patch`: the fixtures' card changes it with the plan.
/// `pins`: what is pinned at the top of the fixtures' panel, a preference
/// of this computer that its right-clicks change (`inspector_fixtures/pins.rs`).
/// `monitors`: the displays, offered as an output's destination.
pub fn inspector(ui: &mut Ui, show: &mut Show, patch: &mut sl_show::Show, pins: &mut crate::inspector_fixtures::pins::Pins, layers: &Layers, monitors: &[Monitor]) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| match show.focus {
            Focus::Media(index) => media_panel(ui, show, index, layers),
            Focus::Surface(index) => surface_panel(ui, show, index, layers),
            Focus::Output(index) => crate::inspector_output::output_panel(ui, show, index, layers, monitors),
            Focus::Group(index) => crate::inspector_groups::group_panel(ui, show, index),
            Focus::Scene(index) => scene_panel(ui, show, index),
            Focus::Cue(index) => cue_panel(ui, show, index),
            Focus::Fixtures => crate::inspector_fixtures::fixtures_panel(ui, show, patch, pins),
        });
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

// ---------------------------------------------------------------- media

/// A library entry (`index` in `show.library`): preview, errors,
/// explanation, its default settings, a variant, and where it plays.
fn media_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
    let Some(media) = show.library.get(index).cloned() else {
        return;
    };
    ui.label(RichText::new(format!("{}  {}", category_icon(media.category), media.name)).heading());
    chip(ui, media.category.label(), theme::TEXT_MUTED);
    if media.laser().is_some() {
        crate::laser_media_ui::preview(ui, show, index);
    } else {
        preview(ui, layers.preview());
    }
    if let Some(error) = media.error().or_else(|| layers.shader_error(&media)) {
        ui.label(RichText::new(format!("{}  {error}", icon::WARNING)).color(theme::DANGER));
    }
    if let Some(warning) = media.warning() {
        ui.label(RichText::new(format!("{}  {warning}", icon::INFO)).small().color(theme::WARN));
    }
    ui.label(RichText::new(media.explanation()).color(theme::TEXT_MUTED));
    crate::inspector_library::user_file_actions(ui, &media);
    crate::camera_ui::camera_section(ui, show, index, layers);
    crate::laser_media_ui::drawing_section(ui, show, index);
    if matches!(media.source, crate::media::Source::File(_) | crate::media::Source::Camera(_)) {
        hint(ui, "Une image, une vidéo ou une caméra se règle sur la surface qui la joue : cadrage, couleur, fusion, effets.");
    }
    let hap = show.video_file(index).and_then(|path| show.videos.clip(path)).is_some_and(|clip| clip.reader == sl_video::Reader::Hap);
    if media.category == Category::Video && !hap && crate::assets::ffmpeg_missing() {
        let install = if cfg!(target_os = "macos") { "brew install ffmpeg" } else { "ffmpeg.org, puis ajoute son dossier bin au PATH" };
        ui.label(RichText::new(format!("Vidéo impossible : le programme ffmpeg est introuvable ({install}), puis relance softlight. Les vidéos HAP, elles, jouent sans ffmpeg.")).small().color(theme::DANGER));
    }
    if let Some(reason) = layers.video_error(&media) {
        ui.label(RichText::new(format!("{}  Vidéo illisible : {reason}", icon::WARNING)).small().color(theme::DANGER));
    }
    crate::inspector_video::media_section(ui, show, index);
    if media.inputs().iter().any(|i| i.kind != crate::isf::InputKind::Image) {
        section_header(ui, "Réglages par défaut", None);
        hint(ui, "Pour toutes les surfaces qui le jouent, mémorisés dans la scène. Piano : contrôle MIDI · Métronome : bouge au tempo.");
        let defaults = media.defaults;
        crate::inspector_inputs::input_rows(ui, show, index, &defaults, &|key| Setting::MediaParam(index, key));
        crate::widgets::revert_row(ui, show, |s| matches!(s, Setting::MediaParam(m, _) | Setting::MediaParamFx(m, _) | Setting::MediaVideo(m, _) | Setting::MediaVideoFx(m, _) if m == index));
    }
    if ui
        .button(format!("{}  Dupliquer (variante)", icon::COPY))
        .on_hover_text("Une copie de ce média avec ses propres réglages, pour l'utiliser autrement ailleurs")
        .clicked()
    {
        show.duplicate_media(index);
    }
    crate::inspector_surface::played_on(ui, show, index);
    section_header(ui, "Jouer sur une surface", None);
    hint(ui, "Glisse-le sur une surface du plan, ou choisis-la ici :");
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for (surface, s) in show.surfaces.iter().enumerate() {
            if !s.mask && ui.button(format!("{}  {}", icon::PLAY, s.name)).clicked() {
                chosen = Some(surface);
            }
        }
    });
    if let Some(surface) = chosen {
        show.set_surface_media(surface, index);
    }
}

/// The focused media's picture, as `layers` computed it: a 16:9 frame,
/// where an image or a video shows whole with its own shape.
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

/// A surface (`index` in `show.surfaces`): what it plays (scene
/// settings; a mask plays nothing), its geometry and calibration (shared,
/// Edit mode only), fit actions, visibility, mask, lock, then actions.
fn surface_panel(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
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
        media_picker(ui, show, index, layers);
        effects(ui, show, index);
        crate::inspector_surface::media_settings(ui, show, index);
        crate::inspector_video::surface_section(ui, show, index);
        section_header(ui, "Affichage", None);
        setting_row(ui, show, "Opacité", Setting::SurfaceOpacity(index), 1.0);
        crate::inspector_surface::look_settings(ui, show, index);
        crate::widgets::revert_row(ui, show, |s| crate::model::surface_of(s) == Some(index));
    }
    // Shape, cut-outs and calibration are locked during a show, and by the
    // shape's padlock or its group's, as on the plan (`edit_rules.rs`).
    let editable = show.layout_editable();
    let shape_locked = show.is_locked(crate::edit_rules::PlanItem::Surface(index));
    ui.add_enabled_ui(editable && !shape_locked, |ui| {
        crate::inspector_surface::cutouts_section(ui, show, index);
        crate::inspector_surface::calibration_section(ui, show, index);
        crate::inspector_surface::corner_fields(ui, show, index);
    });
    if editable && shape_locked {
        hint(ui, "Forme verrouillée (surface ou groupe) : découpes, calage et coins sont figés.");
    }
    section_header(ui, "Ajuster", None);
    crate::surface_fit_ui::turn_row(ui, show, index);
    crate::surface_fit_ui::fit_actions(ui, show, layers, index, false);
    let mut visible = show.live.get(Setting::SurfaceVisible(index)) != Some(&Value::Flag(false));
    ui.horizontal(|ui| {
        if ui.checkbox(&mut visible, "Visible").changed() {
            show.set_by_hand(Setting::SurfaceVisible(index), Value::Flag(visible));
        }
        origin_chip(ui, show, Setting::SurfaceVisible(index));
    });
    let Some(surface) = show.surfaces.get_mut(index) else { return };
    ui.add_enabled_ui(editable, |ui| {
        ui.checkbox(&mut surface.mask, "Masque (cache en noir ce qui est dessous)");
        ui.checkbox(&mut surface.locked, "Verrouiller la forme");
    });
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

/// The media a surface plays: its picture as it plays, which opens the
/// grid (`media_grid`); effects are added below instead (`effects`).
fn media_picker(ui: &mut Ui, show: &mut Show, index: usize, layers: &Layers) {
    let current = show.live.media(Setting::SurfaceMedia(index));
    let name = current.and_then(|m| show.library.get(m)).map_or("Aucun", |m| m.name.as_str()).to_owned();
    ui.horizontal(|ui| {
        if crate::media_grid::picture_button(ui, layers.surface_texture(index), show, current) {
            show.choose_media(&[index]);
        }
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(&name).color(theme::TEXT)).truncate()).on_hover_text(&name);
            origin_chip(ui, show, Setting::SurfaceMedia(index));
        });
    });
}

/// The surface's effects, applied top to bottom: an amount and a remove
/// button each, and a menu to add one.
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
    // Changing the layout is for Edit mode; a locked shape cannot be deleted.
    let editable = show.layout_editable();
    let deletable = editable && show.surfaces.get(index).is_some_and(|s| !s.locked);
    if ui
        .add_enabled(editable, egui::Button::new(format!("{}  Monter d'un calque", icon::ARROW_UP)))
        .clicked()
    {
        crate::surfaces::move_layer(show, index, 1);
        ui.close();
    }
    if ui
        .add_enabled(editable, egui::Button::new(format!("{}  Descendre d'un calque", icon::ARROW_DOWN)))
        .clicked()
    {
        crate::surfaces::move_layer(show, index, -1);
        ui.close();
    }
    if ui.add_enabled(editable, egui::Button::new(format!("{}  Dupliquer", icon::COPY))).clicked() {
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
    // Its file dialog would freeze the outputs: not in Live.
    if ui
        .add_enabled(show.file_actions_allowed(), egui::Button::new(format!("{}  Exporter les surfaces en SVG…", icon::FILE_ARROW_UP)))
        .on_disabled_hover_text(crate::edit_rules::FILE_ACTION_LOCKED)
        .clicked()
    {
        crate::svg::export_with_dialog(ui.ctx());
        ui.close();
    }
    if ui
        .add_enabled(deletable, egui::Button::new(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER)))
        .on_disabled_hover_text("Forme verrouillée, ou mode Live")
        .clicked()
    {
        show.delete_surface(index);
        ui.close();
    }
}

// ---------------------------------------------------------------- scene and cue

/// The big timeline that starts with scene `index`.
fn big_timeline_of(ui: &mut Ui, show: &mut Show, index: usize) {
    if show.timelines.is_empty() {
        return;
    }
    let current = show.timeline_of_scene(index);
    let mut wanted = current;
    ui.horizontal(|ui| {
        ui.label("Grande timeline :");
        let name = |i: Option<usize>| i.and_then(|i| show.timelines.get(i)).map_or("Aucune", |t| t.name.as_str());
        egui::ComboBox::from_id_salt("timeline of the scene").selected_text(name(current)).show_ui(ui, |ui| {
            for choice in std::iter::once(None).chain((0..show.timelines.len()).map(Some)) {
                ui.selectable_value(&mut wanted, choice, name(choice));
            }
        });
    })
    .response
    .on_hover_text("Elle part quand la scène est lancée");
    if wanted != current {
        show.set_timeline_of_scene(index, wanted);
    }
}

/// A scene (`index` in `show.scenes`): name, fade, launch, update (when it
/// is the current one), delete.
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
    let fade = ui.add(egui::Slider::new(&mut scene.fade, 0.0..=crate::midi::targets::MAX_FADE).text("Fondu (s)")).on_hover_text("Clic droit : l'assigner au MIDI");
    let mut in_auto = !scene.skip_auto;
    if ui
        .checkbox(&mut in_auto, "Dans l'enchaînement auto")
        .on_hover_text("Décoché : l'enchaînement auto (bouton Auto en haut) saute cette scène ; elle se lance toujours à la main.")
        .changed()
    {
        scene.skip_auto = !in_auto;
    }
    hint(
        ui,
        &format!(
            "{} réglage(s) mémorisé(s) · timeline : {} couloir(s)",
            scene.state.len(),
            scene.timeline.lanes.len()
        ),
    );
    crate::midi_list::assign_menu(&fade, show, || crate::model::MidiTarget::scene_fade(index));
    big_timeline_of(ui, show, index);
    crate::bank_cells::settings(ui, show, Clip::Scene(index));
    crate::midi_list::entries(ui, show, &crate::model::MidiTarget::scene(index));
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
            show.delete_scene(index);
        }
    });
}

/// A cue (`index` in `show.cues`): name, its settings (each removable),
/// start or stop, its animation in the bottom panel, delete.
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
    ui.horizontal(|ui| {
        ui.label("Déclenchement :");
        ui.radio_value(&mut cue.trigger, TriggerMode::Toggle, "Bascule");
        ui.radio_value(&mut cue.trigger, TriggerMode::Held, "Tenue (tant qu'on appuie)");
    });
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
    crate::bank_cells::settings(ui, show, Clip::Cue(index));
    crate::midi_list::entries(ui, show, &crate::model::MidiTarget::cue(index));
    ui.horizontal(|ui| {
        let label = if running {
            format!("{}  Arrêter", icon::STOP)
        } else {
            format!("{}  Lancer", icon::PLAY)
        };
        if ui.button(label).clicked() {
            show.toggle_cue(index);
            if let Some(note) = show.covered_cue_note(index) {
                crate::files::notify(ui.ctx(), note, false);
            }
        }
        if ui
            .button(format!("{}  Animation", icon::WAVE_SINE))
            .on_hover_text("Voir et éditer son animation en bas")
            .clicked()
        {
            show.clip = Some(Clip::Cue(index));
            show.bank_view.timeline = true;
        }
        if ui
            .button(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER))
            .clicked()
        {
            show.delete_cue(index);
        }
    });
}
