//! What the inspector shows of a video: what the file is (codec, size,
//! length, pictures, which reader plays it, what is wrong with it), and its
//! playback settings, as defaults on the media and as one surface's own
//! values. Every setting has its origin chip and its MIDI button, numbers
//! their tempo button too; every change goes to the live state, so « Mettre
//! à jour » stores it in the scene.
//!
//! Called by `inspector::media_panel` and `inspector::surface_panel`,
//! every frame they are shown, on the window's thread.

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_video::{ClipInfo, Reader};

use crate::model::Show;
use crate::state::{Setting, Value, VideoKey};
use crate::theme;
use crate::video_play::Viewer;
use crate::video_settings::{self, MAX_BEATS, unit_of_beats, unit_of_speed};
use crate::widgets::{LABEL_WIDTH, choice_button, choice_row, section_header, setting_row, setting_row_with};

/// Speeds offered as buttons, as factors.
const SPEEDS: [(f32, &str); 4] = [(0.0, "0 %"), (0.5, "50 %"), (1.0, "100 %"), (2.0, "200 %")];
/// Beats offered as buttons.
const BEATS: [f32; 5] = [4.0, 8.0, 16.0, 32.0, 64.0];

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT));
}

/// A video's information and default playback settings, in its media
/// panel.
pub fn media_section(ui: &mut Ui, show: &mut Show, media: usize) {
    let Some(path) = show.video_file(media).map(std::path::Path::to_path_buf) else { return };
    clip_lines(ui, show.videos.clip(&path));
    section_header(ui, "Lecture", None);
    hint(ui, "Pour toutes les surfaces qui la jouent (chacune peut avoir les siens), mémorisée dans la scène. L'aperçu ci-dessus joue avec ces réglages.");
    let setting = |key| Setting::MediaVideo(media, key);
    playback_rows(ui, show, &setting, &|key: VideoKey| key.default_unit(), (Viewer::Preview, &path));
    if ui.button(format!("{}  Relancer l'aperçu", icon::ARROW_COUNTER_CLOCKWISE)).on_hover_text("L'aperçu repart du point d'entrée, avec les surfaces qui jouent pareil").clicked() {
        show.restart_video(Viewer::Preview);
    }
}

/// One surface's playback settings, starting from the media's own.
pub fn surface_section(ui: &mut Ui, show: &mut Show, surface: usize) {
    let Some(media) = show.live.media(Setting::SurfaceMedia(surface)) else { return };
    let Some(path) = show.video_file(media).map(std::path::Path::to_path_buf) else { return };
    section_header(ui, "Lecture ici", None);
    hint(ui, "Valable pour cette surface seulement. Deux surfaces qui jouent la même vidéo avec les mêmes réglages restent sur le même instant.");
    let defaults = |key: VideoKey| show.media_video(media, key);
    let defaults: Vec<f32> = VideoKey::ALL.iter().map(|key| defaults(*key)).collect();
    let default_of = |key: VideoKey| VideoKey::ALL.iter().position(|k| *k == key).and_then(|i| defaults.get(i).copied()).unwrap_or_else(|| key.default_unit());
    let setting = |key| Setting::SurfaceVideo(surface, key);
    playback_rows(ui, show, &setting, &default_of, (Viewer::Surface(surface), &path));
    let own = |s: Setting| matches!(s, Setting::SurfaceVideo(i, _) | Setting::SurfaceVideoFx(i, _) if i == surface);
    let overridden = show.live.iter().any(|(s, _)| own(*s));
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(overridden, egui::Button::new(format!("{}  Réglages du média", icon::ARROW_COUNTER_CLOCKWISE))).on_hover_text("Reprendre la lecture réglée sur le média").clicked() {
            let own: Vec<Setting> = show.live.iter().map(|(s, _)| *s).filter(|s| own(*s)).collect();
            for setting in own {
                show.unset_by_hand(setting);
            }
        }
        if ui.button(format!("{}  Relancer", icon::PLAY)).on_hover_text("Repart du point d'entrée, avec les surfaces qui jouent pareil").clicked() {
            show.restart_video(Viewer::Surface(surface));
        }
    });
}

/// What the file is, in a few lines.
fn clip_lines(ui: &mut Ui, clip: Option<&ClipInfo>) {
    let Some(clip) = clip else {
        hint(ui, "Lecture du fichier…");
        return;
    };
    let mut parts = vec![clip.codec.clone(), format!("{} × {}", clip.size.0, clip.size.1)];
    parts.extend(clip.duration.map(clock));
    let about = if clip.reader == Reader::Ffmpeg { "≈ " } else { "" };
    parts.extend(clip.frames.map(|n| format!("{about}{n} images")));
    parts.push(format!("{:.2} img/s", clip.rate.value()));
    ui.label(RichText::new(parts.join(" · ")).small().color(theme::TEXT_MUTED));
    let reader = match clip.reader {
        Reader::Hap => "Lue par softlight (HAP) : vitesse, sauts et aller-retour sans à-coup.",
        Reader::Ffmpeg => "Lue par ffmpeg. Pour un live sans à-coup, surtout en 4K, convertis-la en HAP (clic droit sur la vidéo dans la bibliothèque, mode Édition).",
    };
    ui.label(RichText::new(format!("{}  {}", icon::FILM_STRIP, reader)).small().color(theme::TEXT_FAINT));
    if clip.missing_frames > 0 {
        let text = format!("{}  Vidéo incomplète : {} images manquantes (elle joue jusqu'à la coupure)", icon::WARNING, clip.missing_frames);
        ui.label(RichText::new(text).small().color(theme::WARN));
    }
    if clip.edit_list_ignored {
        let text = format!("{}  Ce fichier demande des coupes ou des vitesses que softlight ne suit pas : toute la vidéo est jouée", icon::INFO);
        ui.label(RichText::new(text).small().color(theme::WARN));
    }
}

/// A length in seconds as « 1:02.5 ».
fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round();
    // A video's length: far below what overflows.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let tenths = tenths as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// Every playback setting: `setting` says where each is stored, `default`
/// its value when this level does not set it; `viewer` plays the video of
/// `path` with them.
fn playback_rows(ui: &mut Ui, show: &mut Show, setting: &dyn Fn(VideoKey) -> Setting, default: &dyn Fn(VideoKey) -> f32, (viewer, path): (Viewer, &std::path::Path)) {
    let duration = show.videos.clip(path).and_then(|c| c.duration);
    let synced = show.output.number(setting(VideoKey::TempoSync), default(VideoKey::TempoSync)) >= 0.5;
    choice_row(ui, show, VideoKey::Mode.label(), setting(VideoKey::Mode), default(VideoKey::Mode), &video_settings::MODES.map(|(_, name)| name));
    speed_row(ui, show, setting(VideoKey::Speed), default(VideoKey::Speed), synced);
    choice_row(ui, show, VideoKey::TempoSync.label(), setting(VideoKey::TempoSync), default(VideoKey::TempoSync), &["Non", "Oui"]);
    if synced {
        beats_row(ui, show, setting(VideoKey::Beats), default(VideoKey::Beats));
    }
    for key in [VideoKey::In, VideoKey::Out] {
        point_row(ui, show, (key, setting(key), default(key)), duration, viewer);
    }
    choice_row(ui, show, VideoKey::End.label(), setting(VideoKey::End), default(VideoKey::End), &video_settings::ENDS);
    choice_row(ui, show, VideoKey::Start.label(), setting(VideoKey::Start), default(VideoKey::Start), &video_settings::STARTS);
    setting_row(ui, show, VideoKey::Volume.label(), setting(VideoKey::Volume), default(VideoKey::Volume));
    if crate::sound::mute_by_playback(show, viewer) {
        hint(ui, "Muette : le son ne s'entend qu'à 100 % de vitesse, en boucle ou une fois.");
    } else {
        hint(ui, "S'entend quand le haut-parleur en haut est allumé et que « Vidéo » est envoyée.");
    }
    let settings = show.output.number(setting(VideoKey::Mode), default(VideoKey::Mode));
    let ping_pong = video_settings::choice_of(settings, video_settings::MODES.len()) == 2;
    let playback = crate::video_settings::VideoSettings::read(|key| show.output.number(setting(key), default(key))).playback;
    if ping_pong && show.videos.loops_instead(path, &playback) {
        let text = format!("{}  Aller-retour impossible avec ffmpeg pour cette vidéo (trop d'images à garder en mémoire pour le retour) : elle tourne en boucle. Convertis-la en HAP.", icon::WARNING);
        ui.label(RichText::new(text).small().color(theme::WARN));
    }
}

/// The speed: a slider, and a few speeds as buttons.
fn speed_row(ui: &mut Ui, show: &mut Show, setting: Setting, default: f32, synced: bool) {
    ui.add_enabled_ui(!synced, |ui| {
        setting_row_with(ui, show, VideoKey::Speed.label(), setting, default, &|unit| format!("{:>3.0} %", video_settings::speed_of(unit) * 100.0));
        quick_buttons(ui, show, setting, &SPEEDS.map(|(factor, name)| (unit_of_speed(factor), name.to_owned())));
    });
    if synced {
        hint(ui, "Calée sur le tempo : la vitesse suit le nombre de temps.");
    }
}

/// The number of beats the part lasts.
fn beats_row(ui: &mut Ui, show: &mut Show, setting: Setting, default: f32) {
    setting_row_with(ui, show, VideoKey::Beats.label(), setting, default, &|unit| format!("{:.0} temps", video_settings::beats_of(unit)));
    quick_buttons(ui, show, setting, &BEATS.map(|beats| (unit_of_beats(beats), format!("{beats:.0}"))));
    hint(ui, &format!("La partie jouée (de l'entrée à la sortie) dure ce nombre de temps, de 1 à {MAX_BEATS:.0} ; en aller-retour, l'aller et le retour ensemble durent ce nombre de temps."));
}

/// The in or out point: a slider, its time when the length is known, and
/// a button that puts it where the video is now.
fn point_row(ui: &mut Ui, show: &mut Show, (key, setting, default): (VideoKey, Setting, f32), duration: Option<f64>, viewer: Viewer) {
    let format = move |unit: f32| duration.map_or_else(|| format!("{:>3.0} %", unit * 100.0), |d| clock(f64::from(unit) * d));
    setting_row_with(ui, show, key.label(), setting, default, &format);
    let now = show.videos.showing(viewer).map(|s| s.want.head.time);
    let here = now.zip(duration.filter(|d| *d > 0.0)).map(|(time, d)| time / d);
    ui.horizontal(|ui| {
        ui.add_space(LABEL_WIDTH);
        let label = if key == VideoKey::In { "Entrée ici" } else { "Sortie ici" };
        let button = egui::Button::new(RichText::new(format!("{}  {label}", icon::MAP_PIN)).small());
        if ui.add_enabled(here.is_some(), button).on_hover_text("À l'instant que la vidéo montre maintenant").clicked()
            && let Some(share) = here
        {
            #[allow(clippy::cast_possible_truncation)] // a share of 0 to 1
            show.set_by_hand(setting, Value::Number(share.clamp(0.0, 1.0) as f32));
        }
    });
}

/// Buttons that set `setting` to one of `values` (its number, its name).
fn quick_buttons(ui: &mut Ui, show: &mut Show, setting: Setting, values: &[(f32, String)]) {
    let current = show.live.get(setting).cloned();
    ui.horizontal(|ui| {
        ui.add_space(LABEL_WIDTH);
        ui.spacing_mut().item_spacing.x = 3.0;
        for (unit, name) in values {
            let chosen = matches!(current, Some(Value::Number(v)) if (v - unit).abs() < 1e-4);
            if ui.add(choice_button(chosen, name).small()).clicked() {
                show.set_by_hand(setting, Value::Number(*unit));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_as_minutes_seconds_and_tenths() {
        assert_eq!(clock(0.0), "0:00.0");
        assert_eq!(clock(12.04), "0:12.0");
        assert_eq!(clock(62.55), "1:02.6");
        assert_eq!(clock(3600.0), "60:00.0");
        assert_eq!(clock(-3.0), "0:00.0");
    }

    /// Draws `section` once, without a window.
    fn drawn(show: &mut Show, section: impl FnOnce(&mut Ui, &mut Show)) {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 1200.0))), ..Default::default() };
        let mut section = Some(section);
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(section) = section.take() {
                section(ui, show);
            }
        });
        // No graphics card here: the font atlas is never uploaded.
        output.textures_delta.clear();
    }

    #[test]
    fn the_sections_of_a_video_are_drawn_and_leave_the_show_alone() {
        let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
        let quad = crate::surfaces::Shape::Quad([egui::pos2(0.0, 0.0), egui::pos2(4.0, 0.0), egui::pos2(4.0, 3.0), egui::pos2(0.0, 3.0)]);
        show.add_surface(crate::surfaces::Surface::new("Mur", quad));
        show.library.push(crate::media::from_file(std::path::Path::new("clip.mov")).unwrap());
        let media = show.library.len() - 1;
        show.set_surface_media(0, media);
        show.update(1.0);
        let before = show.live.clone();
        drawn(&mut show, |ui, show| media_section(ui, show, media));
        drawn(&mut show, |ui, show| surface_section(ui, show, 0));
        show.live.set(Setting::SurfaceVideo(0, VideoKey::TempoSync), Value::Number(1.0));
        show.update(1.1);
        drawn(&mut show, |ui, show| surface_section(ui, show, 0));
        show.live.remove(Setting::SurfaceVideo(0, VideoKey::TempoSync));
        assert_eq!(show.live, before, "drawing changes nothing");
        // Not a video: nothing drawn, nothing changed.
        drawn(&mut show, |ui, show| media_section(ui, show, 0));
        assert_eq!(show.live, before);
    }

    #[test]
    fn the_quick_values_are_what_they_say() {
        let speeds: Vec<f64> = SPEEDS.iter().map(|(factor, _)| video_settings::speed_of(unit_of_speed(*factor))).collect();
        assert_eq!(speeds, [0.0, 0.5, 1.0, 2.0]);
        assert!(BEATS.iter().all(|b| (video_settings::beats_of(unit_of_beats(*b)) - b).abs() < 1e-6));
    }
}
