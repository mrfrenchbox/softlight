//! Loads image files and plays video files for the mock-up, as RGBA bytes
//! ready to upload to the graphics card. Videos are decoded by the
//! `ffmpeg` command, each at its own shape fitted inside 1280 × 720; the
//! final software will use a native decoder (HAP, H.264). A video plays
//! only while something asks for its pictures: a surface, the preview, or
//! its thumbnail in the open Media tab until it got one picture (`layers`
//! then stops asking). A video `ffmpeg` cannot read gives a short reason
//! (`video_error`), shown by the media inspector; its thumbnail leaves it
//! alone (`video_failed`), so its player is forgotten like any other nobody
//! asks for, and tries it again now and then.
//!
//! Asked by `layers` inside `Layers::update`, on the window's thread, for
//! each picture it draws every frame. An image file is read and decoded on
//! that thread the first time it is asked for, which blocks it, then kept
//! for the show. Each video runs its own `ffmpeg` process, a reader thread
//! that keeps only the newest picture (so asking never waits) and a thread
//! that keeps `ffmpeg`'s first error lines. `DesignApp::replace_show` puts
//! a fresh `Assets` in place when another show is opened, which stops
//! every player.

mod video_stream;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use video_stream::{FrameError, FrameReader, VideoState};

/// Largest size videos are decoded at; each keeps its own shape inside.
const VIDEO_W: u32 = 1280;
const VIDEO_H: u32 = 720;
/// Largest side images are kept at.
const IMAGE_MAX_SIDE: u32 = 2048;
/// Seconds a video player keeps running once nobody asks for its pictures.
const IDLE_AFTER: f64 = 2.0;
/// A player is kept for at least this many frames without a request, when
/// frames are far apart (`idle_limit`).
const IDLE_FRAMES: f64 = 3.0;

/// How long a player nobody asks for is kept, in seconds, when the last
/// two calls of `Assets::retire_idle` were `interval` seconds apart:
/// `IDLE_AFTER`, or `IDLE_FRAMES` frames when that is longer. With frames
/// more than `IDLE_AFTER` apart (the processor drawing alone on a very
/// slow computer), a video that every frame asks for would otherwise be
/// stopped and started again at each of them, and never show a picture.
/// An interval that is no length of time (the first call, another show's
/// clock) gives `IDLE_AFTER`.
fn idle_limit(interval: f64) -> f64 {
    if interval.is_finite() { (interval * IDLE_FRAMES).max(IDLE_AFTER) } else { IDLE_AFTER }
}

/// One picture to upload: its pixels and a number that changes when they do.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    /// RGBA, 8 bits per channel, top row first.
    pub rgba: &'a [u8],
    /// Width and height, in pixels.
    pub size: (u32, u32),
    /// Changes with the pixels: the texture is uploaded again only then.
    pub version: u64,
}

/// A decoded picture, kept between frames.
#[derive(Debug)]
struct Picture {
    rgba: Vec<u8>,
    size: (u32, u32),
    /// 1 for an image; one more for each new picture of a video.
    version: u64,
}

/// What a video's reader thread hands to the window's thread.
#[derive(Debug, Default)]
struct Shared {
    /// Newest picture and its size, taken by the next frame.
    latest: Option<(Vec<u8>, (u32, u32))>,
    /// A spent picture's buffer handed back by the window's thread, filled
    /// again by the reader so a playing video allocates no new frame.
    spare: Option<Vec<u8>>,
    /// Starting, playing, or failed with a reason.
    state: VideoState,
}

impl Shared {
    /// A buffer for the reader's next picture: the newest one nobody took
    /// yet (a newer one replaces it), else the spare, else a new one.
    fn take_buffer(&mut self) -> Vec<u8> {
        self.latest.take().map(|(rgba, _)| rgba).or_else(|| self.spare.take()).unwrap_or_default()
    }

    /// Hands over a new picture, keeping any buffer it replaces as spare.
    fn publish(&mut self, rgba: Vec<u8>, size: (u32, u32)) {
        if let Some((old, _)) = self.latest.replace((rgba, size)) {
            self.spare = Some(old);
        }
        self.state = std::mem::take(&mut self.state).after_frame();
    }
}

/// One video being decoded: its `ffmpeg` process and what it gave.
#[derive(Debug)]
struct VideoPlayer {
    /// The `ffmpeg` process, killed when the player is dropped.
    child: Child,
    /// Filled by the reader thread.
    shared: Arc<Mutex<Shared>>,
    /// The picture last taken, shown again until a newer one comes.
    last: Option<Picture>,
    /// Why the video stopped, copied from `shared` once it failed.
    failure: Option<String>,
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        // Best effort: the process may already have exited.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl VideoPlayer {
    /// Takes the reader thread's newest picture and notes a failure.
    fn poll(&mut self) {
        let Ok(mut shared) = self.shared.lock() else { return };
        if let Some((rgba, size)) = shared.latest.take() {
            let version = self.last.as_ref().map_or(1, |p| p.version + 1);
            if let Some(spent) = self.last.replace(Picture { rgba, size, version }) {
                // Back to the reader, which fills it with a later picture.
                shared.spare = Some(spent.rgba);
            }
        }
        if self.failure.is_none() {
            self.failure = shared.state.failure().map(str::to_owned);
        }
    }
}

/// Why a video player did not start.
#[derive(Debug)]
enum StartError {
    /// `ffmpeg` is nowhere to be found (`ffmpeg_missing` says so).
    NoFfmpeg,
    /// It could not be started: why, in French.
    Failed(String),
}

/// A video's player and when it was last asked for, in seconds.
#[derive(Debug)]
struct Playing {
    player: Result<VideoPlayer, StartError>,
    asked: f64,
}

/// Image files and video players of the show, by path. Owned by
/// `DesignApp`.
#[derive(Debug, Default)]
pub struct Assets {
    /// Decoded images; `None` when the file could not be read (not tried
    /// again until another show is opened).
    images: HashMap<PathBuf, Option<Picture>>,
    /// Running players, stopped after a pause without a request
    /// (`retire_idle`).
    videos: HashMap<PathBuf, Playing>,
    /// This frame's time, in seconds, stamped on the videos asked for.
    now: f64,
}

impl Assets {
    /// The current picture of an image or video file, if it can be read.
    /// The first call for an image decodes it here; for a video it starts
    /// `ffmpeg`, whose first picture comes a moment later (`None` until
    /// then).
    pub fn frame(&mut self, path: &Path, video: bool) -> Option<Frame<'_>> {
        let picture = if video { self.video_frame(path) } else { self.image(path) }?;
        Some(Frame { rgba: &picture.rgba, size: picture.size, version: picture.version })
    }

    /// Why a video asked for lately cannot play, in a few French words
    /// (`None` while it starts or plays, and when `ffmpeg` is missing).
    /// Up to date once its picture was asked for this frame.
    #[must_use]
    pub fn video_error(&self, path: &Path) -> Option<&str> {
        match &self.videos.get(path)?.player {
            Ok(player) => player.failure.as_deref(),
            Err(StartError::Failed(reason)) => Some(reason),
            Err(StartError::NoFfmpeg) => None,
        }
    }

    /// Whether the video at `path`, asked for lately, will give no picture:
    /// it could not start (no `ffmpeg` either), or its `ffmpeg` stopped
    /// with an error. `false` while it starts or plays, and for a video
    /// nobody asked for. Up to date once its picture was asked for this
    /// frame. A thumbnail then stops asking for a while (`layers`).
    #[must_use]
    pub fn video_failed(&self, path: &Path) -> bool {
        match self.videos.get(path).map(|playing| &playing.player) {
            Some(Ok(player)) => player.failure.is_some(),
            Some(Err(_)) => true,
            None => false,
        }
    }

    /// Notes this frame's time and stops the video players nobody asked for
    /// during `IDLE_AFTER`, or three frames when frames are further apart
    /// than that (`idle_limit`; dropping a player ends its `ffmpeg`), so a
    /// video that is not shown stops decoding. A video that could not
    /// start or failed is forgotten the same way, so it is tried again
    /// only when asked for after such a pause, never in a loop. Call once
    /// per frame, before asking for any picture.
    pub fn retire_idle(&mut self, now: f64) {
        let limit = idle_limit(now - self.now);
        self.now = now;
        self.videos.retain(|_, playing| now - playing.asked < limit);
    }

    /// Video players running now (each one an `ffmpeg` decoding), for the
    /// Performances window.
    #[must_use]
    pub fn players(&self) -> usize {
        self.videos.values().filter(|playing| playing.player.is_ok()).count()
    }

    /// The decoded image at `path`, read and decoded the first time. Looked
    /// up by reference: `layers` asks for a still image every frame (to know
    /// whether its picture changed), which must not allocate.
    fn image(&mut self, path: &Path) -> Option<&Picture> {
        if !self.images.contains_key(path) {
            self.images.insert(path.to_path_buf(), load_image(path));
        }
        self.images.get(path)?.as_ref()
    }

    fn video_frame(&mut self, path: &Path) -> Option<&Picture> {
        let now = self.now;
        if !self.videos.contains_key(path) {
            self.videos.insert(path.to_path_buf(), Playing { player: start_video(path), asked: now });
        }
        let playing = self.videos.get_mut(path)?;
        playing.asked = now;
        let player = playing.player.as_mut().ok()?;
        player.poll();
        player.last.as_ref()
    }
}

/// Reads and decodes an image file, shrunk to `IMAGE_MAX_SIDE` at most.
/// Blocks the calling thread while it works.
fn load_image(path: &Path) -> Option<Picture> {
    let img = image::open(path).ok()?;
    let img = if img.width().max(img.height()) > IMAGE_MAX_SIDE {
        img.resize(IMAGE_MAX_SIDE, IMAGE_MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = rgba.dimensions();
    Some(Picture { rgba: rgba.into_raw(), size, version: 1 })
}

/// Whether videos cannot play because `ffmpeg` is nowhere to be found
/// (the inspector says so instead of leaving a black surface).
#[must_use]
pub fn ffmpeg_missing() -> bool {
    ffmpeg().is_none()
}

/// The `ffmpeg` program, looked for once: `SOFTLIGHT_FFMPEG` when set,
/// else one placed next to softlight's own program (a portable copy can
/// carry it), else the one on the PATH, else (macOS) where Homebrew and
/// MacPorts put it, since a program started from the Finder or an editor
/// may not have Homebrew's folder on its PATH.
fn ffmpeg() -> Option<&'static Path> {
    static FOUND: std::sync::LazyLock<Option<PathBuf>> = std::sync::LazyLock::new(|| {
        let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        find_ffmpeg(std::env::var_os("SOFTLIGHT_FFMPEG"), beside, std::env::var_os("PATH"))
    });
    FOUND.as_deref()
}

/// The search behind `ffmpeg`, with `SOFTLIGHT_FFMPEG`, softlight's own
/// folder and `PATH` passed in (for tests).
fn find_ffmpeg(chosen: Option<std::ffi::OsString>, beside: Option<PathBuf>, paths: Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(path) = chosen.map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(path);
    }
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    if let Some(path) = beside.map(|dir| dir.join(name)).filter(|p| p.is_file()) {
        return Some(path);
    }
    let on_path = paths.and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(name)).find(|p| p.is_file()));
    let usual: &[&str] = if cfg!(target_os = "macos") { &["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/opt/local/bin/ffmpeg"] } else { &[] };
    on_path.or_else(|| usual.iter().map(PathBuf::from).find(|p| p.is_file()))
}

/// `ffmpeg`'s picture filter: square pixels first (an anamorphic video
/// gets its displayed shape; even width), then the largest size with that
/// shape inside `VIDEO_W` × `VIDEO_H`, with even sides. `ffmpeg` has
/// already turned a video filmed upright, so its pictures are upright.
fn video_filter() -> String {
    format!("scale=trunc(iw*sar/2)*2:ih,setsar=1,scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=decrease:force_divisible_by=2")
}

/// `ffmpeg`'s arguments to play the local file `path`. A show file may
/// hold any text as a video's path, so `ffmpeg` may only open local files
/// (`-protocol_whitelist file`, which also covers what a playlist or a
/// container would open) and the input is named through the `file:`
/// protocol, so a name such as `concat:…` or `-x` stays a file name. A
/// path that looks like an address (`://`) is refused before `ffmpeg`
/// starts, with a short reason in French.
fn ffmpeg_args(path: &Path) -> Result<Vec<OsString>, String> {
    if path.to_string_lossy().contains("://") {
        return Err("pas un fichier de cet ordinateur".to_owned());
    }
    let mut input = OsString::from("file:");
    input.push(path.as_os_str());
    let before = ["-hide_banner", "-loglevel", "error", "-protocol_whitelist", "file", "-re", "-stream_loop", "-1", "-i"];
    let filter = video_filter();
    let after = ["-vf", filter.as_str(), "-f", "image2pipe", "-c:v", "pam", "-pix_fmt", "rgba", "-"];
    let mut args: Vec<OsString> = before.iter().map(OsString::from).collect();
    args.push(input);
    args.extend(after.iter().map(OsString::from));
    Ok(args)
}

/// Starts `ffmpeg` on `path`, looping at the video's own pace (`-re`).
/// It writes PAM pictures (each with its size) read by one thread that
/// keeps the newest; another keeps its first error lines. Both threads
/// end with the process.
fn start_video(path: &Path) -> Result<VideoPlayer, StartError> {
    let program = ffmpeg().ok_or(StartError::NoFfmpeg)?;
    let args = ffmpeg_args(path).map_err(StartError::Failed)?;
    let not_started = |e: std::io::Error| StartError::Failed(format!("ffmpeg n'a pas démarré ({e})"));
    let mut child = without_console(Command::new(program))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(not_started)?;
    let pipes = (child.stdout.take(), child.stderr.take());
    // From here on, dropping `player` ends the process.
    let player = VideoPlayer { child, shared: Arc::new(Mutex::new(Shared::default())), last: None, failure: None };
    let (Some(stdout), Some(stderr)) = pipes else {
        return Err(StartError::Failed("ffmpeg n'a pas démarré".to_owned()));
    };
    let errors = spawn("ffmpeg-erreurs", move || video_stream::first_lines(BufReader::new(stderr))).map_err(not_started)?;
    let shared = Arc::clone(&player.shared);
    spawn("ffmpeg-images", move || read_frames(stdout, &shared, errors)).map_err(not_started)?;
    Ok(player)
}

/// Windows' flag for a console program started without a console window
/// (`CREATE_NO_WINDOW`).
#[cfg(windows)]
const NO_CONSOLE_WINDOW: u32 = 0x0800_0000;

/// `command`, set to run without a console window of its own. On Windows
/// a release build of softlight has no console, so each `ffmpeg` got a new
/// one: a terminal window opened in front of softlight for every video
/// played, and took the keyboard. softlight was then no longer the program
/// in front, which some graphics drivers slow down (NVIDIA's « Fréquence
/// d'images max. en arrière-plan » : 60 pictures per second for all its
/// windows together, so 30, 20, 15 with 1, 2, 3 output windows). Elsewhere
/// nothing to do: a child shares its parent's terminal or has none.
#[cfg(windows)]
fn without_console(mut command: Command) -> Command {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(NO_CONSOLE_WINDOW);
    command
}

/// Outside Windows a child opens no window: `command` as it is.
#[cfg(not(windows))]
fn without_console(command: Command) -> Command {
    command
}

/// Starts a named thread.
fn spawn<T: Send + 'static>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> std::io::Result<JoinHandle<T>> {
    std::thread::Builder::new().name(name.to_owned()).spawn(work)
}

/// A video's reader thread: hands over each picture as it comes, then,
/// when the stream ends, why (from `ffmpeg`'s error lines, once it has
/// exited) or, when the stream is not what was asked for, that.
fn read_frames(stdout: ChildStdout, shared: &Mutex<Shared>, errors: JoinHandle<Vec<String>>) {
    let mut reader = FrameReader::new(BufReader::new(stdout), (VIDEO_W, VIDEO_H));
    let mut had_frames = false;
    let ending = loop {
        match reader.next_frame() {
            Ok((rgba, size)) => {
                had_frames = true;
                // Copied outside the lock, into a recycled buffer.
                let mut buffer = shared.lock().map(|mut slot| slot.take_buffer()).unwrap_or_default();
                buffer.clear();
                buffer.extend_from_slice(rgba);
                if let Ok(mut slot) = shared.lock() {
                    slot.publish(buffer, size);
                }
            }
            Err(ending) => break ending,
        }
    };
    let reason = match ending {
        // `ffmpeg` stopped: its error lines are complete once it has.
        FrameError::Ended => video_stream::failure_reason(had_frames, &errors.join().unwrap_or_default()),
        // It may still be writing: do not wait for it.
        FrameError::Unexpected(reason) => reason.to_owned(),
    };
    if let Ok(mut slot) = shared.lock() {
        slot.state = std::mem::take(&mut slot.state).after_end(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_is_found_where_it_was_put() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let program = dir.path().join(name);
        std::fs::write(&program, b"").unwrap();
        assert_eq!(find_ffmpeg(Some(program.clone().into()), None, None), Some(program.clone()), "chosen by SOFTLIGHT_FFMPEG");
        assert_eq!(find_ffmpeg(None, Some(dir.path().to_path_buf()), None), Some(program.clone()), "next to softlight");
        assert_eq!(find_ffmpeg(None, None, Some(dir.path().as_os_str().to_owned())), Some(program), "on the PATH");
        let empty = tempfile::tempdir().unwrap();
        if !cfg!(target_os = "macos") {
            assert_eq!(find_ffmpeg(None, Some(empty.path().to_path_buf()), Some(empty.path().as_os_str().to_owned())), None);
        }
    }

    /// Assets that already know `path` as a video asked for at `asked`
    /// (without a player: no `ffmpeg` runs in tests).
    fn with_video(path: &Path, asked: f64) -> Assets {
        let mut assets = Assets::default();
        assets.videos.insert(path.to_path_buf(), Playing { player: Err(StartError::NoFfmpeg), asked });
        assets
    }

    #[test]
    fn a_video_that_could_not_start_says_why() {
        let path = Path::new("clip.mp4");
        let mut assets = Assets::default();
        assets.videos.insert(path.to_path_buf(), Playing { player: Err(StartError::Failed("ffmpeg n'a pas démarré".to_owned())), asked: 0.0 });
        assert_eq!(assets.video_error(path), Some("ffmpeg n'a pas démarré"));
        assert!(assets.frame(path, true).is_none());
        assert_eq!(assets.video_error(Path::new("autre.mp4")), None, "a video never asked for");
    }

    #[test]
    fn a_missing_ffmpeg_is_not_called_an_unreadable_video() {
        // The inspector already says ffmpeg is missing.
        let path = Path::new("clip.mp4");
        assert_eq!(with_video(path, 0.0).video_error(path), None);
    }

    #[test]
    fn videos_keep_their_shape_inside_the_decoding_size() {
        let filter = video_filter();
        assert!(filter.contains(&format!("scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=decrease")), "{filter}");
        assert!(filter.starts_with("scale=trunc(iw*sar/2)*2:ih,setsar=1"), "square pixels first: {filter}");
    }

    #[test]
    fn ffmpeg_may_only_open_the_local_file_it_is_given() {
        let args = ffmpeg_args(Path::new("C:\\clips\\boucle.mp4")).unwrap();
        let at = |word: &str| args.iter().position(|a| a == word).unwrap();
        assert_eq!(args[at("-protocol_whitelist") + 1], "file");
        assert!(at("-protocol_whitelist") < at("-i"), "an input option");
        assert_eq!(args[at("-i") + 1], "file:C:\\clips\\boucle.mp4");
        let tricky = ffmpeg_args(Path::new("concat:a.mp4|b.mp4")).unwrap();
        assert!(tricky.iter().any(|a| a == "file:concat:a.mp4|b.mp4"), "read as a file name");
        assert_eq!(args.last().map(OsString::as_os_str), Some(std::ffi::OsStr::new("-")), "pictures still go to the pipe");
    }

    #[test]
    fn an_address_is_refused_before_ffmpeg_starts() {
        for address in ["http://example.com/clip.mp4", "rtmp://host/live", "file://C:/clip.mp4"] {
            assert_eq!(ffmpeg_args(Path::new(address)).unwrap_err(), "pas un fichier de cet ordinateur", "{address}");
        }
    }

    #[test]
    fn a_spent_picture_buffer_is_filled_again() {
        let mut shared = Shared::default();
        let first = shared.take_buffer();
        assert!(first.is_empty());
        shared.publish(vec![1; 16], (2, 2));
        assert_eq!(shared.state, VideoState::Playing);
        // Not taken yet: the reader writes the next picture over it.
        let unread = shared.take_buffer();
        assert_eq!(unread.len(), 16);
        shared.publish(unread, (2, 2));
        // The window thread takes it and gives back the one it showed.
        let (shown, _) = shared.latest.take().unwrap();
        shared.spare = Some(Vec::with_capacity(64));
        assert_eq!(shared.take_buffer().capacity(), 64, "the spare is reused");
        assert_eq!(shown.len(), 16);
    }

    /// One sixtieth of a second: the frames of a window that keeps up.
    const QUICK: f64 = 1.0 / 60.0;

    /// Calls `retire_idle` every `step` seconds from `from` up to `until`.
    fn frames(assets: &mut Assets, from: f64, until: f64, step: f64) {
        let mut now = from;
        while now <= until {
            assets.retire_idle(now);
            now += step;
        }
    }

    #[test]
    fn a_video_nobody_asks_for_is_stopped_after_a_pause() {
        let path = Path::new("clip.mp4");
        let mut assets = with_video(path, 0.0);
        frames(&mut assets, 0.0, IDLE_AFTER - 0.5, QUICK);
        assert!(assets.videos.contains_key(path));
        frames(&mut assets, IDLE_AFTER - 0.5, IDLE_AFTER + 0.5, QUICK);
        assert!(!assets.videos.contains_key(path));
    }

    #[test]
    fn a_video_asked_for_keeps_playing() {
        let path = Path::new("clip.mp4");
        let mut assets = with_video(path, 0.0);
        frames(&mut assets, 0.0, IDLE_AFTER - 0.5, QUICK);
        assert!(assets.frame(path, true).is_none());
        frames(&mut assets, IDLE_AFTER - 0.5, IDLE_AFTER + 0.5, QUICK);
        assert!(assets.videos.contains_key(path));
    }

    #[test]
    fn the_pause_before_a_video_stops_follows_slow_frames() {
        assert!((idle_limit(QUICK) - IDLE_AFTER).abs() < 1e-9, "a quick window: the plain pause");
        assert!((idle_limit(1.0) - 3.0).abs() < 1e-9, "a frame per second: three frames");
        assert!((idle_limit(2.5) - 7.5).abs() < 1e-9);
        assert!((idle_limit(0.0) - IDLE_AFTER).abs() < 1e-9);
        assert!((idle_limit(-4.0) - IDLE_AFTER).abs() < 1e-9, "the clock of another show: the plain pause");
        assert!((idle_limit(f64::NAN) - IDLE_AFTER).abs() < 1e-9);
    }

    #[test]
    fn a_playing_video_survives_frames_more_than_the_pause_apart() {
        // Software drawing on a very slow computer: a frame every 2.5 s,
        // each asking for the video. It must not be stopped and started
        // again at every frame (it would never show a picture).
        let path = Path::new("clip.mp4");
        let mut assets = with_video(path, 0.0);
        for frame in 0..6 {
            assets.retire_idle(f64::from(frame) * 2.5);
            assert!(assets.videos.contains_key(path), "frame {frame}");
            assert!(assets.frame(path, true).is_none());
        }
        // Nobody asks any more: it stops after three such frames.
        assets.retire_idle(15.0);
        assets.retire_idle(17.5);
        assert!(assets.videos.contains_key(path), "asked for two frames ago");
        assets.retire_idle(20.0);
        assert!(!assets.videos.contains_key(path));
    }

    #[test]
    fn a_video_that_cannot_play_is_told_from_one_that_starts() {
        let (broken, absent, starting) = (Path::new("cassé.mp4"), Path::new("sans-ffmpeg.mp4"), Path::new("jamais-demandée.mp4"));
        let mut assets = with_video(absent, 0.0);
        assets.videos.insert(broken.to_path_buf(), Playing { player: Err(StartError::Failed("ffmpeg n'a pas démarré".to_owned())), asked: 0.0 });
        assert!(assets.video_failed(broken));
        assert!(assets.video_failed(absent), "no ffmpeg: no picture will come either");
        assert!(!assets.video_failed(starting), "not asked for yet");
    }

    #[test]
    fn a_failed_video_left_alone_is_forgotten_then_started_again_when_asked() {
        let path = Path::new("cassé.mp4");
        let mut assets = Assets::default();
        assets.videos.insert(path.to_path_buf(), Playing { player: Err(StartError::Failed("illisible".to_owned())), asked: 0.0 });
        // Nobody asks (its thumbnail leaves it alone): forgotten.
        frames(&mut assets, 0.0, IDLE_AFTER + 0.5, QUICK);
        assert!(!assets.videos.contains_key(path));
        assert!(!assets.video_failed(path), "the next request starts it afresh");
    }
}
