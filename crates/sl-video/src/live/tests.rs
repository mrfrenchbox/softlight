//! A reader against the real `ffmpeg`, on a made-up camera: a moving test
//! pattern it draws itself. No device of this computer is opened.
//!
//! Without `ffmpeg` these tests say so and pass; with
//! `SOFTLIGHT_REQUIRE_FFMPEG` set (to anything but `0`), they fail instead.

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;

/// Longest wait for anything.
const PATIENCE: Duration = Duration::from_secs(20);
/// As the Mac: a way that asks for a size, then two others.
const WAYS: System = System::Mac;

/// A camera that can be unplugged. It gives `seconds` of pictures each
/// time it is opened, and refuses all the ways of opening it but one.
#[derive(Debug, Clone)]
struct Made {
    there: Arc<AtomicBool>,
    opened: Arc<AtomicUsize>,
    works: usize,
    seconds: u32,
}

impl Made {
    fn new(works: usize, seconds: u32) -> Self {
        Self { there: Arc::new(AtomicBool::new(true)), opened: Arc::default(), works, seconds }
    }
}

impl Reach for Made {
    fn devices(&self, _: &Path) -> Vec<Device> {
        let list = vec![Device { way: Way::Plugged, name: "Mire".to_owned(), place: String::new(), opened_by: String::new() }];
        if self.there.load(Ordering::SeqCst) { list } else { Vec::new() }
    }

    fn attempts(&self) -> &'static [Attempt] {
        WAYS.attempts()
    }

    fn input(&self, _: &Device, attempt: Attempt, size: Option<(u32, u32)>) -> Vec<OsString> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        let (w, h) = size.unwrap_or((64, 48));
        let input = if attempt == self.attempts()[self.works] { format!("testsrc2=size={w}x{h}:rate=50:duration={}", self.seconds) } else { "refusé".to_owned() };
        let mut args = system::beginning();
        args.extend(["-re", "-f", "lavfi", "-i", &input].map(OsString::from));
        args
    }
}

fn ffmpeg() -> Option<PathBuf> {
    let found = program::find_ffmpeg(std::env::var_os("SOFTLIGHT_FFMPEG"), None, std::env::var_os("PATH"));
    if found.is_none() {
        let required = std::env::var_os("SOFTLIGHT_REQUIRE_FFMPEG").is_some_and(|v| v != "0");
        assert!(!required, "pas de ffmpeg, alors que SOFTLIGHT_REQUIRE_FFMPEG demande ces tests");
        eprintln!("live : pas de ffmpeg, test sauté");
    }
    found
}

fn wanted(size: Option<(u32, u32)>) -> Wanted {
    Wanted { way: Way::Plugged, name: "Mire".to_owned(), place: String::new(), size }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let give_up = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < give_up, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_camera_gives_its_newest_picture_opened_the_first_way_it_accepts() {
    let Some(program) = ffmpeg() else { return };
    let camera = Made::new(1, 60);
    let reader = LiveReader::open_with(wanted(Some((128, 72))), program, camera.clone());
    until("a picture", || reader.latest().is_some());
    assert_eq!(reader.status(), LiveStatus::Playing);
    assert_eq!(camera.opened.load(Ordering::SeqCst), 2, "refused once, then opened");
    let first = reader.latest().unwrap();
    assert_eq!(first.size(), (128, 72));
    assert!(matches!(first.pixels(), Pixels::Yuv420 { colors, .. } if *colors == COLORS));
    until("another one", || reader.latest().unwrap().serial() > first.serial() + 5);
    until("a pace", || (40.0..60.0).contains(&reader.rate()));
}

#[test]
fn unplugged_it_keeps_its_last_picture_and_goes_on_when_it_is_back() {
    let Some(program) = ffmpeg() else { return };
    let camera = Made::new(0, 1);
    let reader = LiveReader::open_with(wanted(None), program, camera.clone());
    until("a picture", || reader.latest().is_some());
    camera.there.store(false, Ordering::SeqCst);
    until("its absence", || reader.status() == LiveStatus::Absent);
    let last = reader.latest().expect("the last picture stays");
    assert!(reader.rate().abs() < f32::EPSILON);
    camera.there.store(true, Ordering::SeqCst);
    until("its return", || reader.status() == LiveStatus::Playing);
    assert!(reader.latest().unwrap().serial() > last.serial());
}

#[test]
fn a_camera_that_refuses_everything_says_why_and_is_tried_again() {
    let Some(program) = ffmpeg() else { return };
    let mut camera = Made::new(0, 1);
    camera.works = 9;
    let reader = LiveReader::open_with(wanted(None), program, RefusesAll(camera.clone()));
    until("a reason", || matches!(reader.status(), LiveStatus::Failed(_)));
    assert!(reader.latest().is_none());
    let tried = camera.opened.load(Ordering::SeqCst);
    until("another try", || camera.opened.load(Ordering::SeqCst) > tried);
}

/// A camera that is there and opens in no way.
struct RefusesAll(Made);

impl Reach for RefusesAll {
    fn devices(&self, ffmpeg: &Path) -> Vec<Device> {
        self.0.devices(ffmpeg)
    }

    fn attempts(&self) -> &'static [Attempt] {
        self.0.attempts()
    }

    fn input(&self, _: &Device, _: Attempt, _: Option<(u32, u32)>) -> Vec<OsString> {
        self.0.opened.fetch_add(1, Ordering::SeqCst);
        ["-f", "lavfi", "-i", "refusé"].map(OsString::from).to_vec()
    }
}

#[test]
fn dropped_it_leaves_no_process_nor_thread_behind() {
    let Some(program) = ffmpeg() else { return };
    let reader = LiveReader::open_with(wanted(None), program, Made::new(0, 60));
    until("a picture", || reader.latest().is_some());
    let left = Arc::downgrade(&reader.shared);
    drop(reader);
    // Both threads hold it, and the first one waits for its process.
    until("the threads to end", || left.strong_count() == 0);
}

#[test]
fn a_silent_process_is_ended() {
    let shared = Arc::clone(&LiveReader::still(LiveStatus::Starting).shared);
    // The reader above was dropped at once: undo what that did.
    shared.lock().stop = false;
    let Ok(child) = std::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" }).args(if cfg!(windows) { &["-n", "60", "127.0.0.1"][..] } else { &["60"] }).stdout(std::process::Stdio::null()).spawn() else { return };
    {
        let mut state = shared.lock();
        state.child = Some(child);
        state.due = Instant::now() + Duration::from_millis(100);
    }
    let watched = Arc::clone(&shared);
    let watching = std::thread::spawn(move || watched.watch());
    until("its end", || shared.lock().child.as_mut().unwrap().try_wait().unwrap().is_some());
    shared.lock().stop = true;
    shared.stopped.notify_all();
    watching.join().unwrap();
}

#[test]
fn without_ffmpeg_it_says_so_and_nothing_starts() {
    if System::here().is_none() {
        return;
    }
    let reader = LiveReader::open(wanted(None), None);
    assert_eq!(reader.status(), LiveStatus::NoFfmpeg);
    assert!(reader.latest().is_none() && devices(None).is_empty());
}

#[test]
fn pictures_are_counted_by_the_second() {
    let mut count = Count::default();
    let start = Instant::now();
    for picture in 0..=60 {
        count.add(start + Duration::from_millis(40) * picture);
    }
    assert!((count.rate - 25.0).abs() < 0.1, "{}", count.rate);
}
