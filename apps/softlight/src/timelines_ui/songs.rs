//! The songs of the big timelines: chosen from a file or dropped on the
//! window, read once in the background for their length and their waveform
//! (`sl_audio::overview`), and drawn over the blocks, on the same time.
//!
//! `Songs` belongs to the panel. A song chosen waits there until it is
//! read: only then does the timeline take it, with its length, in one step
//! to undo; one that cannot be read changes nothing and says why. Playing
//! it is `sound.rs`.
//!
//! Drawn every frame by `timelines_ui.rs`, on the window's thread; reading
//! has a thread for each file.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Pos2, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as icon;
use sl_audio::Overview;

use super::Frame;
use crate::deferred::{Ask, ask};
use crate::model::Show;
use crate::show_timeline::{Clock, ShowTimeline, Song};
use crate::theme;
use crate::threads::{Worker, lock};

/// The sound files offered; `ffmpeg` reads them all.
pub const EXTENSIONS: [&str; 9] = ["mp3", "wav", "flac", "ogg", "opus", "m4a", "aac", "aif", "aiff"];
const ROW_HEIGHT: f32 = 38.0;
/// Between two lines of the waveform.
const LINE_EVERY: f32 = 2.0;
const WAVE_COLOR: Color32 = Color32::from_rgb(0x6F, 0x9C, 0xB3);
/// A file that could not be read is tried again after this long.
const RETRY: Duration = Duration::from_secs(10);

type Read = Result<Overview, String>;

/// What is known of a file.
#[derive(Debug)]
enum Look {
    Reading {
        /// Ends the reading when dropped.
        _worker: Worker,
        read: Arc<Mutex<Option<Read>>>,
    },
    Read(Overview),
    /// A short reason in French, and when.
    Failed(String, Instant),
}

/// The songs seen by the panel (never saved).
#[derive(Debug, Default)]
pub struct Songs {
    looks: Vec<(PathBuf, Look)>,
    /// Chosen and being read, with the timeline each is for; `None`: a new
    /// one of its own.
    chosen: VecDeque<(Option<usize>, PathBuf)>,
    /// The timeline the file dialog was opened for.
    asked_for: Option<usize>,
    /// Why the song that plays is not heard.
    trouble: Option<String>,
}

/// Whether `path` is a sound file, by its extension.
#[must_use]
pub fn is_sound(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Reads `path` on a thread of its own.
fn start(path: &Path) -> Look {
    let failed = |why: String| Look::Failed(why, Instant::now());
    let Some(ffmpeg) = crate::assets::ffmpeg().map(Path::to_path_buf) else { return failed("ffmpeg est introuvable".to_owned()) };
    let read = Arc::new(Mutex::new(None));
    let (result, path) = (Arc::clone(&read), path.to_path_buf());
    let body = move |stop: &std::sync::atomic::AtomicBool| {
        if let Some(seen) = sl_audio::overview(&ffmpeg, &path, stop).transpose() {
            *lock(&result) = Some(seen);
        }
    };
    match Worker::spawn("softlight morceau", body) {
        Ok(worker) => Look::Reading { _worker: worker, read },
        Err(e) => failed(format!("lecture impossible à démarrer ({e})")),
    }
}

impl Songs {
    /// With `path` already read.
    #[cfg(test)]
    pub fn knowing(path: &str, overview: Overview) -> Self {
        Self { looks: vec![(path.into(), Look::Read(overview))], ..Self::default() }
    }

    /// Opens the file dialog, for the timeline `index` or for a new one.
    pub fn choose(&mut self, ctx: &egui::Context, index: Option<usize>) {
        self.asked_for = index;
        ask(ctx, Ask::Song);
    }

    /// The file dialog's answer.
    pub fn picked(&mut self, path: PathBuf) {
        self.chosen.push_back((self.asked_for.take(), path));
    }

    /// A file dropped on the window: a timeline of its own.
    pub fn dropped(&mut self, path: PathBuf) {
        self.chosen.push_back((None, path));
    }

    /// What the speaker says of the song in place.
    pub fn hear(&mut self, trouble: Option<String>) {
        self.trouble = trouble;
    }

    /// The names of the songs being read before a timeline takes them.
    fn waited(&self) -> Option<String> {
        self.chosen.front().map(|(_, path)| file_name(path))
    }

    /// What is known of `path`, read from now on if nothing is.
    fn look(&mut self, path: &Path) -> Option<&Look> {
        let index = match self.looks.iter().position(|(known, _)| known == path) {
            Some(index) => index,
            None => {
                self.looks.push((path.to_path_buf(), start(path)));
                self.looks.len() - 1
            }
        };
        let look = &mut self.looks.get_mut(index)?.1;
        let done = if let Look::Reading { read, .. } = look { lock(read).take() } else { None };
        match done {
            Some(Ok(overview)) => *look = Look::Read(overview),
            Some(Err(why)) => *look = Look::Failed(why, Instant::now()),
            None => {}
        }
        if matches!(look, Look::Failed(_, since) if since.elapsed() > RETRY) {
            *look = start(path);
        }
        Some(look)
    }

    /// Gives the songs just read to their timelines. Returns the timeline
    /// to show, when one took its song, and what went wrong.
    pub fn settle(&mut self, show: &mut Show) -> (Option<usize>, Option<String>) {
        let used = |path: &PathBuf| show.timelines.iter().any(|t| t.clock.song().is_some_and(|s| s.path == *path));
        let chosen = &self.chosen;
        self.looks.retain(|(path, _)| used(path) || chosen.iter().any(|(_, c)| c == path));
        // Read while in Edit, given back in Edit.
        if !show.layout_editable() {
            return (None, None);
        }
        let Some((index, path)) = self.chosen.front().cloned() else { return (None, None) };
        let outcome = match self.look(&path) {
            Some(Look::Read(overview)) => take(show, index, Song { path: path.clone(), seconds: overview.seconds }),
            Some(Look::Failed(why, _)) => Err(format!("« {} » : {why}", file_name(&path))),
            Some(Look::Reading { .. }) | None => return (None, None),
        };
        self.chosen.pop_front();
        match outcome {
            Ok(index) => (Some(index), None),
            Err(why) => (None, Some(why)),
        }
    }
}

/// Timeline `index`, or a new one named after it, plays `song`.
fn take(show: &mut Show, index: Option<usize>, song: Song) -> Result<usize, String> {
    let bpm = show.bpm;
    let name = song.path.file_stem().map(|n| n.to_string_lossy().into_owned());
    if index.is_some_and(|i| show.running_at(i).is_some()) {
        return Err("arrête la timeline avant de changer son morceau".to_owned());
    }
    let taken = match index {
        Some(index) => index,
        None => {
            let index = show.new_timeline().ok_or("trop de grandes timelines dans ce show")?;
            if let (Some(name), Some(timeline)) = (name, show.timelines.get_mut(index)) {
                timeline.name = name;
            }
            index
        }
    };
    show.timelines.get_mut(taken).ok_or("cette timeline n'existe plus")?.set_song(song, bpm);
    Ok(taken)
}

/// The song's button beside the clock, for a timeline that counts seconds:
/// choose one, its volume, another, none.
pub fn button(ui: &mut Ui, songs: &mut Songs, timeline: &mut ShowTimeline, (index, running): (usize, bool)) {
    let Clock::Seconds { song, volume } = &mut timeline.clock else { return };
    if let Some(name) = songs.waited() {
        ui.add(egui::Spinner::new().size(14.0));
        ui.label(RichText::new(format!("Lecture de {name}…")).small().color(theme::TEXT_MUTED));
        return;
    }
    let locked = "Arrête la timeline pour changer son morceau";
    let Some(known) = song else {
        let choose = ui.add_enabled(!running, egui::Button::new(format!("{}  Choisir un morceau…", icon::MUSIC_NOTES)));
        if choose.on_hover_text("Un fichier son que la timeline joue (mp3, wav, flac…). Il reste où il est, softlight ne le copie pas.").on_disabled_hover_text(locked).clicked() {
            songs.choose(ui.ctx(), Some(index));
        }
        return;
    };
    let path = known.path.clone();
    let mut remove = false;
    // The slider must not close it.
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let title = format!("{}  {}  {}", icon::MUSIC_NOTES, shortened(&file_name(&path)), icon::CARET_DOWN);
    egui::containers::menu::MenuButton::new(title).config(config).ui(ui, |ui| {
        ui.set_min_width(240.0);
        ui.label(RichText::new(path.display().to_string()).small().color(theme::TEXT_FAINT));
        ui.horizontal(|ui| {
            ui.label("Volume");
            let mut percent = (*volume * 100.0).round();
            if ui.add(egui::Slider::new(&mut percent, 0.0..=100.0).suffix(" %").clamping(egui::SliderClamping::Edits)).changed() {
                *volume = percent / 100.0;
            }
        });
        ui.label(RichText::new("Le volume général et la sortie sont dans le menu du haut-parleur, en haut.").small().color(theme::TEXT_FAINT));
        if ui.add_enabled(!running, egui::Button::new(format!("{}  Changer de morceau…", icon::FOLDER_OPEN))).on_disabled_hover_text(locked).clicked() {
            songs.choose(ui.ctx(), Some(index));
            ui.close();
        }
        if ui.add_enabled(!running, egui::Button::new(format!("{}  Retirer le morceau", icon::TRASH))).on_disabled_hover_text(locked).clicked() {
            remove = true;
            ui.close();
        }
    });
    if remove {
        *song = None;
    }
}

pub(super) fn shortened(name: &str) -> String {
    const MOST: usize = 26;
    if name.chars().count() <= MOST { name.to_owned() } else { name.chars().take(MOST - 1).chain(['…']).collect() }
}

/// The song's row: its waveform. A click or a drag moves the playhead:
/// returns where.
pub(super) fn row(ui: &mut Ui, show: &Show, songs: &mut Songs, frame: &Frame) -> Option<f64> {
    let song = show.timelines.get(frame.index)?.clock.song()?;
    let (_, area) = frame.row(ui, ROW_HEIGHT, "Morceau");
    let painter = ui.painter_at(area);
    painter.rect_filled(area, CornerRadius::same(3), theme::BG_CARD);
    let trouble = songs.trouble.clone();
    let mut note = None;
    match songs.look(&song.path) {
        Some(Look::Read(overview)) => {
            let middle = area.center().y;
            let mut x = area.left();
            while x < area.right() {
                let height = overview.peak(frame.scale.at(x), frame.scale.at(x + LINE_EVERY)) * (area.height() / 2.0 - 2.0);
                if height > 0.0 {
                    painter.line_segment([Pos2::new(x, middle - height), Pos2::new(x, middle + height)], Stroke::new(LINE_EVERY * 0.75, WAVE_COLOR));
                }
                x += LINE_EVERY;
            }
        }
        Some(Look::Failed(why, _)) => note = Some((format!("{}  {} : {why}. La timeline joue sans lui.", icon::WARNING, file_name(&song.path)), theme::WARN)),
        Some(Look::Reading { .. }) | None => note = Some(("Lecture du morceau…".to_owned(), theme::TEXT_FAINT)),
    }
    let note = note.or_else(|| trouble.map(|why| (format!("{}  Pas de son : {why}", icon::SPEAKER_X), theme::DANGER)));
    if let Some((text, color)) = note {
        painter.text(area.left_center() + egui::vec2(8.0, 0.0), Align2::LEFT_CENTER, text, theme::small_font(), color);
    }
    let response = ui.interact(area, ui.id().with("morceau"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let moved = response.clicked() || response.dragged();
    // Exactly there: a song has its own beats, not the grid's.
    moved.then(|| response.interact_pointer_pos().map(|p| frame.scale.at(p.x).clamp(0.0, frame.length))).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show() -> Show {
        Show::empty(Path::new("pas-de-materiaux"))
    }

    /// A song already read, chosen for `index`.
    fn read(path: &str, index: Option<usize>, look: Look) -> Songs {
        Songs { looks: vec![(path.into(), look)], chosen: [(index, path.into())].into(), ..Songs::default() }
    }

    #[test]
    fn a_dropped_song_makes_a_timeline_named_after_it_as_long_as_it() {
        let mut show = show();
        let mut songs = read("/musique/Le tube.mp3", None, Look::Read(Overview { seconds: 205.0, peaks: vec![9] }));
        assert_eq!(songs.settle(&mut show), (Some(0), None));
        let timeline = &show.timelines[0];
        assert_eq!((timeline.name.as_str(), timeline.length), ("Le tube", 205.0));
        assert_eq!(timeline.clock.song().map(|s| file_name(&s.path)).as_deref(), Some("Le tube.mp3"));
        assert_eq!(songs.settle(&mut show), (None, None), "once");
        assert_eq!(songs.looks.len(), 1, "its waveform is kept");
        show.timelines.clear();
        songs.settle(&mut show);
        assert!(songs.looks.is_empty(), "and goes with it");
    }

    #[test]
    fn a_song_that_cannot_be_read_changes_nothing_and_is_said() {
        let mut show = show();
        show.new_timeline();
        let before = show.timelines.clone();
        let mut songs = read("/musique/abime.mp3", Some(0), Look::Failed("fichier abîmé".to_owned(), Instant::now()));
        assert_eq!(songs.settle(&mut show), (None, Some("« abime.mp3 » : fichier abîmé".to_owned())));
        assert_eq!(show.timelines, before);
    }

    #[test]
    fn nothing_changes_in_live_nor_under_a_timeline_that_plays() {
        let mut show = show();
        show.new_timeline();
        let song = || Look::Read(Overview { seconds: 10.0, peaks: vec![9] });
        show.mode = crate::model::Mode::Live;
        let mut songs = read("a.wav", Some(0), song());
        assert_eq!(songs.settle(&mut show), (None, None));
        show.mode = crate::model::Mode::Edit;
        show.start_timeline(0, 0.0);
        assert!(songs.settle(&mut show).1.is_some());
        assert_eq!(show.timelines[0].clock, Clock::Tempo);
    }

    #[test]
    fn sound_files_are_known_by_their_extension() {
        assert_eq!(["a.MP3", "b.wav", "c.mp4", "mp3"].map(|p| is_sound(Path::new(p))), [true, true, false, false]);
    }
}
