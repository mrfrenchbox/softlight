//! « Convertir en HAP » : a HAP copy of a video, made by `ffmpeg` next to
//! it (`clip.mp4` gives `clip.hap.mov`, never replacing a file), while the
//! show goes on. Its progress and its end are said in the status bar; the
//! copy joins the library of the show it was asked from.
//!
//! The library's right-click menu asks (`request`, Edit mode only, when
//! `ffmpeg` is there); the frame takes the request (`take_request`) and
//! starts the conversion (`Conversions::start`). Each conversion runs on a
//! thread of its own (`threads::Worker`): looking at the disk and starting
//! `ffmpeg` never happen under the application's lock. The frame follows
//! them (`Conversions::follow`), on the window's thread. Closing softlight
//! stops a conversion going on and removes what it wrote.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sl_video::convert::{Conversion, Progress, hap_path};

use crate::threads::Worker;

/// How often a conversion's thread looks at `ffmpeg`.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How often the status bar says how far a conversion got.
const TELL_EVERY: Duration = Duration::from_secs(1);

/// What a video's conversion needs to know of it.
#[derive(Debug, Clone)]
pub struct Asked {
    /// The video file.
    pub source: PathBuf,
    /// Some of its pixels may be transparent: HAP Alpha.
    pub alpha: bool,
    /// Its length in seconds, for the progress.
    pub duration: Option<f64>,
}

/// Where a request is left in egui's memory.
fn request_id() -> egui::Id {
    egui::Id::new("softlight: convertir en HAP")
}

/// Asks for a HAP copy of a video (the library's right-click menu).
pub fn request(ctx: &egui::Context, asked: Asked) {
    ctx.data_mut(|d| d.insert_temp(request_id(), Arc::new(asked)));
}

/// The conversion asked for since the last frame, if any.
#[must_use]
pub fn take_request(ctx: &egui::Context) -> Option<Asked> {
    ctx.data_mut(|d| {
        let asked = d.get_temp::<Arc<Asked>>(request_id());
        d.remove::<Arc<Asked>>(request_id());
        asked
    })
    .map(|asked| (*asked).clone())
}

/// The right-click menu of a library entry (`response`, its row): for a
/// video, « Convertir en HAP », in Edit mode and when `ffmpeg` is there.
pub fn library_menu(response: &egui::Response, show: &crate::model::Show, media: usize) {
    let Some(path) = show.video_file(media) else { return };
    let clip = show.videos.clip(path);
    let refusal = if !show.layout_editable() {
        Some("En mode Édition seulement")
    } else if crate::assets::ffmpeg_missing() {
        Some("Il faut le programme ffmpeg")
    } else if clip.is_some_and(|c| c.reader == sl_video::Reader::Hap) {
        Some("Cette vidéo est déjà en HAP")
    } else {
        None
    };
    response.context_menu(|ui| {
        let button = egui::Button::new(format!("{}  Convertir en HAP", egui_phosphor::regular::FILM_STRIP));
        let clicked = ui
            .add_enabled(refusal.is_none(), button)
            .on_hover_text("Une copie HAP à côté de la vidéo (« nom.hap.mov »), pour une lecture sans à-coup : vitesse, sauts et aller-retour, même en 4K. Le son n'est pas gardé.")
            .on_disabled_hover_text(refusal.unwrap_or_default())
            .clicked();
        if clicked {
            let alpha = clip.is_some_and(|c| c.alpha);
            request(ui.ctx(), Asked { source: path.to_path_buf(), alpha, duration: clip.and_then(|c| c.duration) });
            ui.close();
        }
    });
}

/// A conversion going on.
#[derive(Debug)]
struct Going {
    /// The video's file name, for the status bar.
    name: String,
    /// The video.
    source: PathBuf,
    /// Its copy, once made.
    copy: PathBuf,
    progress: Arc<Mutex<Progress>>,
    /// Asked from the show still on screen: the copy joins its library.
    for_this_show: bool,
    told_at: Option<Instant>,
    /// Stops it when dropped (`threads::Worker`).
    _worker: Worker,
}

/// What a conversion has to say.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// How far it got, for the status bar.
    Progress(String),
    /// The copy is there: the text for the status bar, and the copy when
    /// it is to join the library.
    Done(String, Option<PathBuf>),
    /// It could not be made.
    Failed(String),
}

/// The conversions going on. Owned by `DesignApp`.
#[derive(Debug, Default)]
pub struct Conversions {
    going: Vec<Going>,
}

impl Conversions {
    /// Starts converting `asked.source` with `ffmpeg`, on a thread of its
    /// own. `Err`, said in French: that video, or another one with the same
    /// copy (`clip.mp4` and `clip.mov`), is being converted already, or the
    /// thread could not start.
    pub fn start(&mut self, asked: Asked, ffmpeg: &Path) -> Result<(), String> {
        let name = file_name(&asked.source);
        let copy = hap_path(&asked.source);
        if self.going.iter().any(|going| going.source == asked.source) {
            return Err(format!("Conversion HAP de « {name} » déjà en cours"));
        }
        if self.going.iter().any(|going| going.copy == copy) {
            return Err(format!("La copie « {} » est déjà en cours, depuis une autre vidéo", file_name(&copy)));
        }
        let source = asked.source.clone();
        let progress = Arc::new(Mutex::new(Progress::Running(None)));
        let shared = Arc::clone(&progress);
        let ffmpeg = ffmpeg.to_path_buf();
        let worker = Worker::spawn("softlight conversion HAP", move |stop| convert(&asked, &ffmpeg, &shared, stop))
            .map_err(|e| format!("conversion impossible à démarrer ({e})"))?;
        self.going.push(Going { name, source, copy, progress, for_this_show: true, told_at: None, _worker: worker });
        Ok(())
    }

    /// Another show was put in place: the copies made from now on do not
    /// join its library.
    pub fn forget_show(&mut self) {
        for going in &mut self.going {
            going.for_this_show = false;
        }
    }

    /// What the conversions have to say now: their progress once a second,
    /// and their end, once (an ended one is let go).
    pub fn follow(&mut self) -> Vec<News> {
        let mut news = Vec::new();
        self.going.retain_mut(|going| {
            let progress = going.progress.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let (said, over) = say(&going.name, &progress, going.for_this_show);
            let due = going.told_at.is_none_or(|at| at.elapsed() >= TELL_EVERY);
            if over || due {
                going.told_at = Some(Instant::now());
                news.push(said);
            }
            !over
        });
        news
    }
}

impl crate::DesignApp {
    /// Starts the conversion asked during the frame (in Edit mode only),
    /// and says in the status bar what the ones going on did; a copy made
    /// for the show on screen joins its library. Called once per frame.
    pub(crate) fn follow_conversions(&mut self, ctx: &egui::Context) {
        if let Some(asked) = take_request(ctx).filter(|_| self.show.layout_editable()) {
            let started = crate::assets::ffmpeg().ok_or_else(|| "Conversion HAP impossible : ffmpeg est introuvable".to_owned()).and_then(|ffmpeg| self.conversions.start(asked, ffmpeg));
            if let Err(why) = started {
                self.files.tell(why, true);
            }
        }
        for news in self.conversions.follow() {
            match news {
                News::Progress(text) => self.files.tell(text, false),
                News::Done(text, copy) => {
                    if let Some(media) = copy.as_deref().and_then(crate::media::from_file) {
                        self.show.library.push(media);
                        // Made in the background: not a step to undo.
                        self.history.library_read(&self.show);
                    }
                    self.files.tell(text, false);
                }
                News::Failed(text) => self.files.tell(text, true),
            }
        }
    }
}

/// The last part of `path`, for the status bar.
fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// What a conversion of the file `name` says at `progress`, and whether
/// it is over.
fn say(name: &str, progress: &Progress, for_this_show: bool) -> (News, bool) {
    match progress {
        Progress::Running(Some(share)) => (News::Progress(format!("Conversion HAP de « {name} » : {:.0} %", share * 100.0)), false),
        Progress::Running(None) => (News::Progress(format!("Conversion HAP de « {name} »…")), false),
        Progress::Done(copy) => {
            let copy_name = file_name(copy);
            let text = if for_this_show {
                format!("Copie HAP prête : « {copy_name} », ajoutée à la bibliothèque")
            } else {
                format!("Copie HAP prête : « {copy_name} », à côté de la vidéo")
            };
            (News::Done(text, for_this_show.then(|| copy.clone())), true)
        }
        Progress::Failed(why) => (News::Failed(format!("Conversion HAP de « {name} » impossible : {why}")), true),
    }
}

/// The conversion's thread: starts `ffmpeg`, then follows it until it is
/// over or `stop` is asked (what it wrote is then removed).
fn convert(asked: &Asked, ffmpeg: &Path, progress: &Mutex<Progress>, stop: &AtomicBool) {
    let set = |now: Progress| *progress.lock().unwrap_or_else(PoisonError::into_inner) = now;
    let mut conversion = match Conversion::start(&asked.source, asked.alpha, asked.duration, ffmpeg) {
        Ok(conversion) => conversion,
        Err(why) => return set(Progress::Failed(why)),
    };
    while !stop.load(Ordering::Acquire) {
        let now = conversion.poll();
        let over = !matches!(now, Progress::Running(_));
        set(now);
        if over {
            return;
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_is_told_how_far_and_how_it_ended() {
        let (going, over) = say("clip.mp4", &Progress::Running(Some(0.416)), true);
        assert_eq!((going, over), (News::Progress("Conversion HAP de « clip.mp4 » : 42 %".to_owned()), false));
        let copy = PathBuf::from("films/clip.hap.mov");
        let (done, over) = say("clip.mp4", &Progress::Done(copy.clone()), true);
        assert!(over);
        assert_eq!(done, News::Done("Copie HAP prête : « clip.hap.mov », ajoutée à la bibliothèque".to_owned(), Some(copy.clone())));
        let (elsewhere, _) = say("clip.mp4", &Progress::Done(copy), false);
        assert!(matches!(elsewhere, News::Done(_, None)), "another show is on screen: not added to it");
        let (failed, over) = say("clip.mp4", &Progress::Failed("fichier introuvable".to_owned()), true);
        assert!(over && failed == News::Failed("Conversion HAP de « clip.mp4 » impossible : fichier introuvable".to_owned()));
    }

    #[test]
    fn a_conversion_that_cannot_start_says_why_and_is_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("boucle.mp4");
        std::fs::write(&source, b"video").unwrap();
        let mut conversions = Conversions::default();
        let asked = Asked { source, alpha: false, duration: None };
        conversions.start(asked, &dir.path().join("pas-de-ffmpeg")).unwrap();
        let give_up = Instant::now() + Duration::from_secs(20);
        let failed = loop {
            if let Some(News::Failed(why)) = conversions.follow().into_iter().last() {
                break why;
            }
            assert!(Instant::now() < give_up);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(failed.contains("ffmpeg n'a pas démarré"), "{failed}");
        assert!(conversions.going.is_empty());
    }

    #[test]
    fn a_video_being_converted_is_not_converted_again_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("boucle.mp4");
        std::fs::write(&source, b"video").unwrap();
        let no_ffmpeg = dir.path().join("pas-de-ffmpeg");
        let asked = |source: &Path| Asked { source: source.to_path_buf(), alpha: false, duration: None };
        let mut conversions = Conversions::default();
        conversions.start(asked(&source), &no_ffmpeg).unwrap();
        let twice = conversions.start(asked(&source), &no_ffmpeg).unwrap_err();
        assert_eq!(twice, "Conversion HAP de « boucle.mp4 » déjà en cours");
        let same_copy = conversions.start(asked(&dir.path().join("boucle.mov")), &no_ffmpeg).unwrap_err();
        assert_eq!(same_copy, "La copie « boucle.hap.mov » est déjà en cours, depuis une autre vidéo");
        assert_eq!(conversions.going.len(), 1);
        let give_up = Instant::now() + Duration::from_secs(20);
        while !conversions.follow().iter().any(|news| matches!(news, News::Failed(_))) {
            assert!(Instant::now() < give_up);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(conversions.start(asked(&source), &no_ffmpeg).is_ok(), "over: it can be asked again");
    }

    #[test]
    fn a_request_is_taken_once() {
        let ctx = egui::Context::default();
        assert!(take_request(&ctx).is_none());
        request(&ctx, Asked { source: PathBuf::from("a.mp4"), alpha: true, duration: Some(2.0) });
        let asked = take_request(&ctx).unwrap();
        assert_eq!((asked.source, asked.alpha), (PathBuf::from("a.mp4"), true));
        assert!(take_request(&ctx).is_none());
    }
}
