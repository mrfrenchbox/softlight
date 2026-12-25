//! What whoever shows a video asks of a decoder, and the `Player` that
//! opens a file with the right one.
//!
//! The window's thread asks every frame (`Decoder::request`), with where
//! the playhead is and where it goes (`Want`); it never waits: it gets the
//! best picture decoded so far, the last one shown until a better one
//! comes. All the waiting (disk, `ffmpeg`, decompression) is on threads of
//! the decoder's own, which the last `Want` guides.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::clip::ClipInfo;
use crate::ffmpeg::{FfmpegDecoder, program};
use crate::hap::HapDecoder;
use crate::picture::Picture;
use crate::playhead::{Mode, Playhead, Span};

/// Where a video is and where it goes: everything a decoder needs to know
/// to have the next pictures ready.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Want {
    /// The playhead now.
    pub head: Playhead,
    /// The part that plays.
    pub span: Span,
    /// What happens at its end.
    pub mode: Mode,
    /// Seconds of video per real second, never negative (the way is the
    /// playhead's). 0: stopped.
    pub rate: f64,
    /// The largest picture useful, in pixels: a decoder that can make
    /// smaller ones does.
    pub limit: (u32, u32),
}

impl Want {
    /// The instant to show now, in seconds from the video's start.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.head.shown(self.span)
    }

    /// The instant to show `seconds` of real time from now, if nothing
    /// changes meanwhile.
    #[must_use]
    pub fn after(&self, seconds: f64) -> f64 {
        self.ahead(seconds).shown(self.span)
    }

    /// The playhead `seconds` of real time from now.
    #[must_use]
    pub fn ahead(&self, seconds: f64) -> Playhead {
        self.head
            .advance(self.rate * seconds, self.span, self.mode)
    }

    /// Whether the picture will stay the same: stopped, or at the end of a
    /// video that plays once.
    #[must_use]
    pub fn is_still(&self) -> bool {
        self.rate <= 0.0 || self.span.is_empty() || self.head.ended(self.span, self.mode)
    }
}

/// Where a decoder stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The file is being opened, or no picture came yet.
    Starting,
    /// Pictures come.
    Playing,
    /// It will give no picture.
    Failed(Failure),
}

/// Why a video gives no picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Only `ffmpeg` could read it, and it is nowhere to be found.
    NoFfmpeg,
    /// The reason, in a few French words.
    Because(String),
}

impl Failure {
    /// The reason shown to the user; `None` when `ffmpeg` is missing,
    /// which is said apart.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::NoFfmpeg => None,
            Self::Because(reason) => Some(reason),
        }
    }
}

/// A video being decoded.
pub trait Decoder: std::fmt::Debug + Send {
    /// The best picture decoded so far for `want` (the last one shown
    /// until a better one comes; `None` before the first). Returns at
    /// once; the decoder then works towards `want`.
    fn request(&mut self, want: &Want) -> Option<Arc<Picture>>;
    /// Where it stands.
    fn status(&self) -> Status;
    /// What the file is, once known. It may change once: a length learnt
    /// by playing to the end.
    fn clip(&self) -> Option<ClipInfo>;
}

/// What opening a video needs to know.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The `ffmpeg` program, if there is one.
    pub ffmpeg: Option<PathBuf>,
    /// The graphics card takes block-compressed textures: HAP pictures are
    /// handed over as they are. Otherwise the processor decodes them.
    pub blocks: bool,
    /// `ffmpeg` decodes on a single core: slower on a heavy video, but it
    /// leaves the others to what is being shown.
    pub one_core: bool,
    /// `ffmpeg` may ask the graphics card to decode pictures larger than
    /// Full HD. When the card cannot, the processor does it.
    pub card: bool,
}

/// Why a video did not open with the reader tried.
#[derive(Debug)]
pub(crate) enum OpenError {
    /// Not for this reader: try the other.
    NotMine,
    /// It cannot be read.
    Failed(Failure),
}

/// Why a file could not be opened, in French.
pub(crate) fn open_reason(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "fichier introuvable".to_owned(),
        std::io::ErrorKind::PermissionDenied => "accès refusé".to_owned(),
        _ => format!("lecture de la vidéo impossible : {error}"),
    }
}

/// A video file played by whichever decoder reads it: softlight's own for
/// HAP, `ffmpeg` for anything else. Opened on a thread of its own.
#[derive(Debug)]
pub struct Player {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Debug)]
enum Inner {
    Opening,
    Open(Box<dyn Decoder>),
    Failed(Failure),
}

impl Player {
    /// Starts opening `path`; returns at once.
    #[must_use]
    pub fn open(path: PathBuf, options: Options) -> Self {
        let inner = Arc::new(Mutex::new(Inner::Opening));
        let slot = Arc::clone(&inner);
        let opening = move || {
            let opened = match open(&path, &options) {
                Ok(decoder) => Inner::Open(decoder),
                Err(failure) => Inner::Failed(failure),
            };
            // Dropped while opening: nobody shares the slot any more, and
            // the decoder ends with it.
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = opened;
        };
        let named = std::thread::Builder::new().name("softlight vidéo ouverture".to_owned());
        if let Err(e) = named.spawn(opening) {
            let failure = Failure::Because(format!("lecture impossible à démarrer ({e})"));
            *inner.lock().unwrap_or_else(PoisonError::into_inner) = Inner::Failed(failure);
        }
        Self { inner }
    }
}

/// Opens `path` with the reader that can. Waits for the disk. A show file
/// may hold any text as a video's path: an address is refused first.
fn open(path: &Path, options: &Options) -> Result<Box<dyn Decoder>, Failure> {
    if program::is_address(path) {
        return Err(Failure::Because(program::NOT_A_LOCAL_FILE.to_owned()));
    }
    match HapDecoder::open(path, options.blocks) {
        Ok(decoder) => return Ok(Box::new(decoder)),
        Err(OpenError::Failed(failure)) => return Err(failure),
        Err(OpenError::NotMine) => {}
    }
    let program = options.ffmpeg.as_deref().ok_or(Failure::NoFfmpeg)?;
    match FfmpegDecoder::open(path, program, options) {
        Ok(decoder) => Ok(Box::new(decoder)),
        Err(failure) => Err(failure),
    }
}

impl Decoder for Player {
    fn request(&mut self, want: &Want) -> Option<Arc<Picture>> {
        match &mut *self.inner.lock().unwrap_or_else(PoisonError::into_inner) {
            Inner::Open(decoder) => decoder.request(want),
            Inner::Opening | Inner::Failed(_) => None,
        }
    }

    fn status(&self) -> Status {
        match &*self.inner.lock().unwrap_or_else(PoisonError::into_inner) {
            Inner::Opening => Status::Starting,
            Inner::Open(decoder) => decoder.status(),
            Inner::Failed(failure) => Status::Failed(failure.clone()),
        }
    }

    fn clip(&self) -> Option<ClipInfo> {
        match &*self.inner.lock().unwrap_or_else(PoisonError::into_inner) {
            Inner::Open(decoder) => decoder.clip(),
            Inner::Opening | Inner::Failed(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(time: f64, rate: f64, mode: Mode) -> Want {
        Want {
            head: Playhead {
                time,
                backwards: false,
            },
            span: Span::of(Some(10.0), 0.0, 1.0),
            mode,
            rate,
            limit: (1920, 1080),
        }
    }

    #[test]
    fn what_comes_next_follows_the_loop_and_the_speed() {
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} instead of {b}");
        close(want(1.0, 1.0, Mode::Loop).time(), 1.0);
        close(want(1.0, 2.0, Mode::Loop).after(0.25), 1.5);
        close(want(9.5, 2.0, Mode::Loop).after(0.5), 0.5);
        close(want(9.5, 2.0, Mode::PingPong).after(0.5), 9.5);
        assert!(want(9.5, 2.0, Mode::PingPong).ahead(0.5).backwards);
        assert!(want(9.5, 2.0, Mode::Once).after(0.5) > 9.999);
    }

    #[test]
    fn a_stopped_or_finished_video_stays_on_its_picture() {
        assert!(want(1.0, 0.0, Mode::Loop).is_still());
        assert!(want(10.0, 1.0, Mode::Once).is_still());
        assert!(!want(10.0, 1.0, Mode::Loop).is_still());
        assert!(!want(9.0, 1.0, Mode::Once).is_still());
    }

    /// Asks until the player has opened, or a few seconds went by.
    fn opened(player: &mut Player) -> Status {
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            player.request(&want(0.0, 1.0, Mode::Loop));
            let status = player.status();
            if status != Status::Starting || std::time::Instant::now() > give_up {
                return status;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn without_ffmpeg_hap_plays_and_the_rest_says_so() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sl-hap/tests/data");
        let mut player = Player::open(data.join("hap-snappy.mov"), Options::default());
        assert_eq!(opened(&mut player), Status::Playing);
        assert!(player.clip().is_some_and(|c| c.codec == "HAP"));
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("clip.mp4");
        std::fs::write(&other, b"pas une video").unwrap();
        let mut player = Player::open(other, Options::default());
        assert_eq!(opened(&mut player), Status::Failed(Failure::NoFfmpeg));
        assert_eq!(player.clip(), None);
    }

    #[test]
    fn a_missing_file_says_so_in_french() {
        let mut player = Player::open(PathBuf::from("disparu.mov"), Options::default());
        let Status::Failed(failure) = opened(&mut player) else { panic!("it opened") };
        assert_eq!(failure.reason(), Some("fichier introuvable"));
        let mut player = Player::open(PathBuf::from("http://x/clip.mov"), Options::default());
        let Status::Failed(failure) = opened(&mut player) else { panic!("it opened") };
        assert_eq!(failure.reason(), Some("pas un fichier de cet ordinateur"));
    }
}
