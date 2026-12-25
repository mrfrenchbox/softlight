//! Tests of the players' bookkeeping, with players made up here: no file,
//! no thread, no `ffmpeg`. But the last one, which plays a demonstration
//! video with the real `ffmpeg` (without it, it says so and passes).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use sl_video::{Pixels, Pool, Rate, Reader};

use super::*;

/// A player that says what it was told to.
#[derive(Debug)]
struct Fake {
    status: Status,
    clip: Option<ClipInfo>,
    picture: Option<Arc<Picture>>,
    asked: Arc<Mutex<u32>>,
}

impl Decoder for Fake {
    fn request(&mut self, _: &Want) -> Option<Arc<Picture>> {
        *self.asked.lock().unwrap() += 1;
        self.picture.clone()
    }
    fn status(&self) -> Status {
        self.status.clone()
    }
    fn clip(&self) -> Option<ClipInfo> {
        self.clip.clone()
    }
}

fn picture() -> Arc<Picture> {
    let pool = Arc::new(Pool::default());
    Arc::new(Picture::new((1, 1), Pixels::Rgba { data: vec![0; 4], opaque: true }, &pool))
}

fn clip(frames: u64) -> ClipInfo {
    ClipInfo {
        reader: Reader::Hap,
        codec: "HAP".to_owned(),
        size: (64, 48),
        duration: Some(1.0),
        frames: Some(frames),
        rate: Rate::USUAL,
        missing_frames: 0,
        edit_list_ignored: false,
        alpha: false,
        rgba: false,
    }
}

/// Videos with one made-up player for `stream`, of `path`, asked for at
/// `asked`.
fn with(stream: Stream, path: &str, status: Status, asked: f64) -> Videos {
    let mut videos = Videos::default();
    // A player that failed gives no picture.
    let picture = (!matches!(status, Status::Failed(_))).then(picture);
    let player = Fake { status, clip: Some(clip(25)), picture, asked: Arc::default() };
    videos.playing.insert(stream, Playing::new(Box::new(player), PathBuf::from(path), asked));
    videos
}

const HEAD: Stream = Stream::Head(HeadId::FIRST);

fn want() -> Want {
    Want { head: Playhead::default(), span: Span::OPEN, mode: Mode::Loop, rate: 1.0, limit: (640, 360) }
}

/// One sixtieth of a second: the frames of a window that keeps up.
const QUICK: f64 = 1.0 / 60.0;

/// Calls `retire_idle` every `step` seconds from `from` up to `until`.
fn frames(videos: &mut Videos, from: f64, until: f64, step: f64) {
    let mut now = from;
    while now <= until {
        videos.retire_idle(now);
        now += step;
    }
}

#[test]
fn a_video_nobody_asks_for_is_stopped_after_a_pause() {
    let mut videos = with(HEAD, "clip.mov", Status::Playing, 0.0);
    frames(&mut videos, 0.0, IDLE_AFTER - 0.5, QUICK);
    assert_eq!(videos.players(), 1);
    frames(&mut videos, IDLE_AFTER - 0.5, IDLE_AFTER + 0.5, QUICK);
    assert_eq!(videos.players(), 0);
}

#[test]
fn a_video_asked_for_keeps_playing_and_gives_its_last_picture() {
    let mut videos = with(HEAD, "clip.mov", Status::Playing, 0.0);
    frames(&mut videos, 0.0, IDLE_AFTER - 0.5, QUICK);
    assert!(videos.request(HEAD, Path::new("clip.mov"), &want()).is_some());
    frames(&mut videos, IDLE_AFTER - 0.5, IDLE_AFTER + 0.5, QUICK);
    assert_eq!(videos.players(), 1);
}

#[test]
fn the_pause_before_a_video_stops_follows_slow_frames() {
    assert!((idle_limit(QUICK) - IDLE_AFTER).abs() < 1e-9, "a quick window: the plain pause");
    assert!((idle_limit(1.0) - 3.0).abs() < 1e-9, "a frame per second: three frames");
    assert!((idle_limit(2.5) - 7.5).abs() < 1e-9);
    assert!((idle_limit(0.0) - IDLE_AFTER).abs() < 1e-9);
    assert!((idle_limit(-4.0) - IDLE_AFTER).abs() < 1e-9, "the clock of another show");
    assert!((idle_limit(f64::NAN) - IDLE_AFTER).abs() < 1e-9);
}

#[test]
fn a_playing_video_survives_frames_more_than_the_pause_apart() {
    let mut videos = with(HEAD, "clip.mov", Status::Playing, 0.0);
    for frame in 0..6 {
        videos.retire_idle(f64::from(frame) * 2.5);
        assert_eq!(videos.players(), 1, "frame {frame}");
        videos.request(HEAD, Path::new("clip.mov"), &want());
    }
    videos.retire_idle(15.0);
    videos.retire_idle(17.5);
    assert_eq!(videos.players(), 1, "asked for two frames ago");
    videos.retire_idle(20.0);
    assert_eq!(videos.players(), 0);
}

#[test]
fn a_video_that_cannot_play_says_why_unless_ffmpeg_is_missing() {
    let broken = with(HEAD, "cassé.mp4", Status::Failed(Failure::Because("fichier introuvable".to_owned())), 0.0);
    assert!(broken.failed(Path::new("cassé.mp4")));
    assert_eq!(broken.error(Path::new("cassé.mp4")).as_deref(), Some("fichier introuvable"));
    let missing = with(HEAD, "clip.mp4", Status::Failed(Failure::NoFfmpeg), 0.0);
    assert!(missing.failed(Path::new("clip.mp4")));
    assert_eq!(missing.error(Path::new("clip.mp4")), None, "the inspector already says ffmpeg is missing");
    let starting = with(HEAD, "clip.mp4", Status::Starting, 0.0);
    assert!(!starting.failed(Path::new("clip.mp4")));
    assert!(!starting.failed(Path::new("jamais-demandée.mp4")));
}

#[test]
fn a_thumbnail_takes_a_picture_a_player_already_gave() {
    let mut videos = with(HEAD, "clip.mov", Status::Playing, 0.0);
    assert!(videos.request(HEAD, Path::new("clip.mov"), &want()).is_some());
    assert!(videos.thumbnail(Path::new("clip.mov")).is_some());
    assert_eq!(videos.playing.len(), 1, "no player of its own");
}

#[test]
fn only_the_picture_under_the_pointer_moves_and_on_one_core() {
    fn opens(_: PathBuf, options: Options) -> Box<dyn Decoder> {
        assert!(options.one_core && !options.card);
        Box::new(Fake { status: Status::Playing, clip: Some(clip(25)), picture: Some(picture()), asked: Arc::default() })
    }
    let mut videos = with(HEAD, "un.mov", Status::Playing, 0.0);
    videos.opener = Opener(opens);
    assert!(videos.hovered(Path::new("un.mov"), 0.0).is_some());
    assert_eq!(videos.players(), 2, "the show's own player is left alone");
    assert!(videos.hovered(Path::new("deux.mov"), 0.0).is_some());
    assert!(!videos.playing.contains_key(&Stream::Hovered("un.mov".into())));
    videos.only_hovered(None);
    assert!(videos.playing.keys().eq([&HEAD]));
}

#[test]
fn the_graphics_card_only_decodes_what_the_show_plays_and_can_be_turned_off() {
    fn on_the_card(_: PathBuf, options: Options) -> Box<dyn Decoder> {
        let status = if options.card { Status::Playing } else { Status::Starting };
        Box::new(Fake { status, clip: Some(clip(25)), picture: options.card.then(picture), asked: Arc::default() })
    }
    let mut videos = Videos { opener: Opener(on_the_card), ..Videos::default() };
    let status = |videos: &Videos, stream: &Stream| videos.playing.get(stream).map(|p| p.player.status());
    assert!(videos.request(HEAD, Path::new("clip.mp4"), &want()).is_some());
    assert_eq!(status(&videos, &HEAD), Some(Status::Playing), "on the card unless told otherwise");
    let _ = videos.thumbnail(Path::new("autre.mp4"));
    assert_eq!(status(&videos, &Stream::Thumbnail("autre.mp4".into())), Some(Status::Starting));
    videos.set_card(false);
    assert_eq!(status(&videos, &HEAD), Some(Status::Starting), "opened again without the card");
    assert!(videos.request(HEAD, Path::new("clip.mp4"), &want()).is_some(), "its last picture stays meanwhile");
    videos.set_card(true);
    assert_eq!(status(&videos, &HEAD), Some(Status::Playing));
}

#[test]
fn what_players_learn_is_handed_over_once() {
    let mut videos = with(HEAD, "clip.mov", Status::Playing, 0.0);
    videos.retire_idle(1.0);
    let learnt = videos.learnt();
    assert_eq!(learnt.len(), 1);
    assert_eq!(learnt[0].0, Path::new("clip.mov"));
    videos.retire_idle(2.0);
    assert!(videos.learnt().is_empty(), "nothing new");
    let Some(playing) = videos.playing.get_mut(&HEAD) else { panic!() };
    playing.player = Box::new(Fake { status: Status::Playing, clip: Some(clip(24)), picture: None, asked: Arc::default() });
    playing.asked = 2.0;
    videos.retire_idle(2.1);
    assert!(videos.learnt().is_empty(), "looked at twice a second");
    videos.retire_idle(2.6);
    assert_eq!(videos.learnt().first().and_then(|(_, c)| c.frames), Some(24), "its real end");
}

#[test]
fn every_video_of_the_library_is_looked_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("absente.mov");
    let mut library = vec![crate::media::from_file(&path).unwrap(), crate::media::from_file(Path::new("logo.png")).unwrap()];
    let mut videos = Videos::default();
    videos.learn_library(&library);
    assert_eq!(videos.probed.len(), 1, "the video only");
    library.push(crate::media::from_file(&path).unwrap());
    videos.learn_library(&library);
    assert_eq!(videos.probed.len(), 1, "once per file");
}

thread_local! {
    /// Players made by `opens_failing` on this test's thread.
    static OPENED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn not_found() -> Status {
    Status::Failed(Failure::Because("fichier introuvable".to_owned()))
}

/// Opens a player that fails at once, and counts it.
fn opens_failing(_: PathBuf, _: Options) -> Box<dyn Decoder> {
    OPENED.with(|opened| opened.set(opened.get() + 1));
    Box::new(Fake { status: not_found(), clip: None, picture: None, asked: Arc::default() })
}

/// Opens a player that plays: the file is there now.
fn opens_playing(_: PathBuf, _: Options) -> Box<dyn Decoder> {
    Box::new(Fake { status: Status::Playing, clip: None, picture: Some(picture()), asked: Arc::default() })
}

const LATE: &str = "clé-usb.mov";

/// Asks for `HEAD`, a video of `LATE`, every frame from `from` up to
/// `until`; the pictures given.
fn play(videos: &mut Videos, from: f64, until: f64) -> Vec<Option<Arc<Picture>>> {
    let mut given = Vec::new();
    let mut now = from;
    while now <= until {
        videos.retire_idle(now);
        given.push(videos.request(HEAD, Path::new(LATE), &want()));
        now += QUICK;
    }
    given
}

/// Videos whose `HEAD` failed when opened at 0 s, opened again by `opener`.
fn failed_with(status: Status, opener: fn(PathBuf, Options) -> Box<dyn Decoder>) -> Videos {
    let mut videos = with(HEAD, LATE, status, 0.0);
    videos.opener = Opener(opener);
    OPENED.with(|opened| opened.set(0));
    videos
}

#[test]
fn a_video_that_could_not_play_is_tried_again_and_starts_by_itself() {
    let mut videos = failed_with(not_found(), opens_playing);
    assert!(play(&mut videos, 0.0, RETRY_EVERY - 0.1).iter().all(Option::is_none));
    assert!(videos.failed(Path::new(LATE)), "asked for all along: still failed");
    let after = play(&mut videos, RETRY_EVERY, RETRY_EVERY + 0.1);
    assert!(after.iter().all(Option::is_some), "the drive was plugged in meanwhile");
    assert!(!videos.failed(Path::new(LATE)));
}

#[test]
fn a_video_that_keeps_failing_is_tried_once_every_few_seconds() {
    let mut videos = failed_with(not_found(), opens_failing);
    play(&mut videos, 0.0, 4.0 * RETRY_EVERY - 0.1);
    assert_eq!(OPENED.with(std::cell::Cell::get), 3, "at 5, 10 and 15 s, not at every frame");
    assert_eq!(videos.error(Path::new(LATE)).as_deref(), Some("fichier introuvable"));
}

#[test]
fn while_it_is_tried_again_a_video_still_says_why_it_failed() {
    let starting: fn(PathBuf, Options) -> Box<dyn Decoder> = |_, _| Box::new(Fake { status: Status::Starting, clip: None, picture: None, asked: Arc::default() });
    let mut videos = failed_with(not_found(), starting);
    play(&mut videos, 0.0, RETRY_EVERY + 0.1);
    assert_eq!(videos.error(Path::new(LATE)).as_deref(), Some("fichier introuvable"), "no blink in the inspector");
    assert!(videos.failed(Path::new(LATE)));
}

#[test]
fn without_ffmpeg_a_video_is_not_tried_again() {
    let mut videos = failed_with(Status::Failed(Failure::NoFfmpeg), opens_failing);
    play(&mut videos, 0.0, 3.0 * RETRY_EVERY);
    assert_eq!(OPENED.with(std::cell::Cell::get), 0, "ffmpeg is looked for once, at start");
}

/// Opens a player still looking at its file.
fn opens_starting(_: PathBuf, _: Options) -> Box<dyn Decoder> {
    Box::new(Fake { status: Status::Starting, clip: None, picture: None, asked: Arc::default() })
}

#[test]
fn a_playhead_that_starts_takes_the_player_made_ready_at_its_in_point() {
    let ready = ready_at(Path::new("clip.mov"), &want());
    let mut videos = with(ready.clone(), "clip.mov", Status::Playing, 0.0);
    videos.opener = Opener(opens_starting);
    videos.retire_idle(QUICK);
    assert!(videos.request(HEAD, Path::new("clip.mov"), &want()).is_some(), "its pictures at once");
    assert_eq!(videos.players(), 1, "no other player opened");
    assert!(videos.playing.contains_key(&HEAD) && !videos.playing.contains_key(&ready));
}

#[test]
fn a_player_made_ready_for_another_in_point_is_left_to_it() {
    let at_two_seconds = Want { span: Span::of(Some(10.0), 0.2, 1.0), ..want() };
    let ready = ready_at(Path::new("clip.mov"), &at_two_seconds);
    let mut videos = with(ready.clone(), "clip.mov", Status::Playing, 0.0);
    videos.opener = Opener(opens_starting);
    videos.retire_idle(QUICK);
    assert!(videos.request(HEAD, Path::new("clip.mov"), &want()).is_none(), "a player of its own, starting");
    assert_eq!(videos.players(), 2);
    assert!(videos.playing.contains_key(&ready));
    // A thumbnail never takes it either.
    assert!(videos.request(Stream::Thumbnail("clip.mov".into()), Path::new("clip.mov"), &at_two_seconds).is_none());
    assert!(videos.playing.contains_key(&ready));
}

#[test]
fn a_player_made_ready_is_kept_while_the_next_scene_asks_for_it_then_let_go() {
    let mut videos = Videos { opener: Opener(opens_playing), ..Videos::default() };
    let mut now = 0.0;
    while now < 3.0 * IDLE_AFTER {
        videos.retire_idle(now);
        videos.make_ready(Path::new("clip.mov"), &want());
        now += QUICK;
    }
    assert_eq!(videos.players(), 1, "one player, opened once");
    frames(&mut videos, now, now + IDLE_AFTER + 0.5, QUICK);
    assert_eq!(videos.players(), 0, "another next scene: let go like any other");
}

/// A demonstration video, for the test with the real `ffmpeg`; `None`,
/// said, without either.
fn demonstration() -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo").join("Cellules.mp4");
    if crate::assets::ffmpeg_missing() || !path.exists() {
        eprintln!("assets::videos : pas d'ffmpeg ou pas de vidéo de démonstration, test sauté");
        return None;
    }
    Some(path)
}

#[test]
fn a_video_made_ready_shows_its_pictures_the_moment_its_playhead_starts() {
    let Some(path) = demonstration() else { return };
    let start = want();
    // Without: a player just opened has nothing yet.
    let mut cold = Videos::default();
    cold.retire_idle(0.0);
    assert!(cold.request(HEAD, &path, &start).is_none());
    // The next scene's video, made ready frame after frame until its first
    // picture is decoded.
    let mut videos = Videos::default();
    let began = Instant::now();
    let mut now = 0.0;
    let first = loop {
        videos.retire_idle(now);
        videos.make_ready(&path, &start);
        if let Some(first) = videos.playing.get(&ready_at(&path, &start)).and_then(|p| p.last.clone()) {
            break first;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "pas d'image en 20 s");
        std::thread::sleep(Duration::from_millis(10));
        now += 0.01;
    };
    // A moment later the scene comes: its playhead starts there, then
    // moves on, a frame after the other.
    std::thread::sleep(Duration::from_millis(300));
    videos.retire_idle(now + 0.3);
    let at_once = videos.request(HEAD, &path, &start);
    assert!(at_once.is_some_and(|p| p.serial() == first.serial()), "the first picture, at once");
    videos.retire_idle(now + 0.3 + QUICK);
    let on = Want { head: Playhead { time: 0.1, backwards: false }, ..start };
    let next = videos.request(HEAD, &path, &on);
    assert!(next.is_some_and(|p| p.serial() != first.serial()), "the pictures that follow, from the same player");
    assert_eq!(videos.players(), 1);
}
