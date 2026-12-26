//! Tests of the cameras' bookkeeping, with readers made up here: no camera,
//! no thread, no `ffmpeg`.

use std::collections::HashMap;
use std::sync::Mutex;

use sl_video::{LiveDevice, Pixels, Pool};

use super::*;

/// How the made-up devices of this thread's test are doing, by name, and
/// how many times each was opened.
#[derive(Debug, Default)]
struct Room {
    devices: HashMap<String, (LiveStatus, Option<Arc<Picture>>)>,
    opened: Vec<(String, Option<(u32, u32)>)>,
    open_now: usize,
}

thread_local! {
    static ROOM: Arc<Mutex<Room>> = Arc::default();
}

fn room<R>(use_it: impl FnOnce(&mut Room) -> R) -> R {
    ROOM.with(|room| use_it(&mut room.lock().unwrap()))
}

/// A reader of a made-up device.
#[derive(Debug)]
struct Fake {
    name: String,
    room: Arc<Mutex<Room>>,
}

impl Reads for Fake {
    fn latest(&self) -> Option<Arc<Picture>> {
        self.room.lock().unwrap().devices.get(&self.name).and_then(|(_, picture)| picture.clone())
    }
    fn status(&self) -> LiveStatus {
        self.room.lock().unwrap().devices.get(&self.name).map_or(LiveStatus::Absent, |(status, _)| status.clone())
    }
    fn rate(&self) -> f32 {
        30.0
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.room.lock().unwrap().open_now -= 1;
    }
}

/// Cameras whose devices are those of `set`.
pub fn made_up() -> Cameras {
    let open = |wanted: &WantedDevice| -> Box<dyn Reads> {
        room(|r| {
            r.opened.push((wanted.name.clone(), wanted.size));
            r.open_now += 1;
        });
        Box::new(Fake { name: wanted.name.clone(), room: ROOM.with(Arc::clone) })
    };
    Cameras { opener: Opener(open), ..Cameras::default() }
}

/// Says how the made-up device `name` is doing from now on.
pub fn set(name: &str, status: LiveStatus, picture: Option<Arc<Picture>>) {
    room(|r| r.devices.insert(name.to_owned(), (status, picture)));
}

/// A picture of one colour, `size` pixels.
pub fn plain(size: (u32, u32), rgb: [u8; 3]) -> Arc<Picture> {
    let pool = Arc::new(Pool::default());
    let data = [rgb[0], rgb[1], rgb[2], 255].repeat((size.0 * size.1) as usize);
    Arc::new(Picture::new(size, Pixels::Rgba { data, opaque: true }, &pool))
}

pub fn camera(name: &str) -> CameraInput {
    CameraInput::of(&LiveDevice::made_up(name, ""))
}

fn picture(given: &Given) -> Option<u64> {
    match given {
        Given::Picture(picture) => Some(picture.serial()),
        Given::Waiting | Given::Nothing => None,
    }
}

#[test]
fn a_camera_is_read_once_for_everything_that_shows_it() {
    let mut cameras = made_up();
    let red = plain((2, 2), [255, 0, 0]);
    set("Webcam", LiveStatus::Starting, None);
    assert!(matches!(cameras.request(&camera("Webcam")), Given::Waiting));
    set("Webcam", LiveStatus::Playing, Some(Arc::clone(&red)));
    assert_eq!([(); 3].map(|()| picture(&cameras.request(&camera("Webcam")))), [Some(red.serial()); 3]);
    assert_eq!((room(|r| r.opened.len()), cameras.count()), (1, 1));
}

#[test]
fn a_thumbnail_never_turns_a_camera_on() {
    let mut cameras = made_up();
    set("Webcam", LiveStatus::Playing, Some(plain((2, 2), [9, 9, 9])));
    let input = camera("Webcam");
    assert!(cameras.seen(&input.device).is_none());
    assert_eq!((room(|r| r.opened.len()), cameras.state(&input.device)), (0, None));
    cameras.request(&input);
    assert!(cameras.seen(&input.device).is_some(), "read for something else");
    assert_eq!(cameras.state(&input.device), Some(CameraState { status: LiveStatus::Playing, rate: 30.0, size: Some((2, 2)) }));
}

#[test]
fn a_camera_nobody_asks_for_is_closed_after_a_while() {
    let mut cameras = made_up();
    set("Webcam", LiveStatus::Playing, None);
    cameras.retire_idle(100.0);
    cameras.request(&camera("Webcam"));
    cameras.retire_idle(100.0 + IDLE_AFTER - 0.1);
    assert_eq!(cameras.count(), 1);
    cameras.retire_idle(100.0 + IDLE_AFTER);
    assert_eq!((cameras.count(), room(|r| r.open_now)), (0, 0), "its light goes out");
}

#[test]
fn a_cut_camera_leaves_its_last_picture_or_nothing_as_chosen() {
    let mut cameras = made_up();
    let last = plain((2, 2), [0, 255, 0]);
    let keeps = camera("Webcam");
    let shows_nothing = CameraInput { when_cut: WhenCut::Nothing, ..keeps.clone() };
    for (status, nothing) in [(LiveStatus::Playing, false), (LiveStatus::Absent, true), (LiveStatus::Failed("occupée".into()), true)] {
        set("Webcam", status, Some(Arc::clone(&last)));
        assert_eq!(picture(&cameras.request(&keeps)), Some(last.serial()));
        assert_eq!(matches!(cameras.request(&shows_nothing), Given::Nothing), nothing);
    }
    set("Webcam", LiveStatus::Absent, None);
    assert!(matches!(cameras.request(&keeps), Given::Nothing), "it never gave one");
}

#[test]
fn a_new_size_opens_the_device_again_once_the_old_one_is_let_go() {
    let mut cameras = made_up();
    set("Webcam", LiveStatus::Playing, None);
    let small = camera("Webcam");
    let large = CameraInput { device: Arc::new(WantedDevice { size: Some((1920, 1080)), ..small.device.as_ref().clone() }), ..small.clone() };
    cameras.retire_idle(1.0);
    cameras.request(&small);
    // Two entries of the same camera: the first one's size stays.
    for tenth in 1..20 {
        cameras.retire_idle(1.0 + f64::from(tenth) / 10.0);
        cameras.request(&large);
        cameras.request(&small);
    }
    assert_eq!(room(|r| r.opened.clone()), [("Webcam".to_owned(), None)]);
    for tenth in 20..40 {
        cameras.retire_idle(1.0 + f64::from(tenth) / 10.0);
        cameras.request(&large);
        assert_eq!(room(|r| r.open_now), 1);
    }
    assert_eq!(room(|r| r.opened.clone()), [("Webcam".to_owned(), None), ("Webcam".to_owned(), Some((1920, 1080)))]);
}

#[test]
fn a_cut_and_a_return_are_said_once_each() {
    let mut cameras = made_up();
    let mut frame = |status: LiveStatus, now: f64| {
        set("Webcam", status, None);
        cameras.retire_idle(now);
        cameras.request(&camera("Webcam"));
        cameras.news()
    };
    assert_eq!(frame(LiveStatus::Starting, 1.0), []);
    assert_eq!(frame(LiveStatus::Playing, 1.1), []);
    let said = frame(LiveStatus::Absent, 1.2);
    assert_eq!(said, [("Caméra « Webcam » : coupée, pas branchée sur cet ordinateur".to_owned(), true)]);
    assert_eq!(frame(LiveStatus::Absent, 1.3), []);
    assert_eq!(frame(LiveStatus::Starting, 1.4), []);
    assert_eq!(frame(LiveStatus::Playing, 1.5), [("Caméra « Webcam » : ses images arrivent".to_owned(), false)]);
    assert_eq!(frame(LiveStatus::Playing, 1.6), []);
}

#[test]
fn a_camera_missing_from_the_start_is_said_too() {
    let mut cameras = made_up();
    cameras.keep_ready(&[crate::camera::media_of("Scène", camera("Inconnue"))]);
    cameras.retire_idle(0.1);
    assert_eq!(cameras.news(), [("Caméra « Inconnue » : pas branchée sur cet ordinateur".to_owned(), true)]);
}

#[test]
fn only_so_many_cameras_are_kept_ready() {
    let mut cameras = made_up();
    let library: Vec<Media> = ["a", "b", "c", "d", "e", "f"].map(|name| crate::camera::media_of(name, camera(name))).into();
    cameras.keep_ready(&library);
    assert_eq!(cameras.count(), READY);
}
