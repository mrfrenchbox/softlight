//! The cameras and capture cards being read (`sl_video::LiveReader`), and
//! the sources of other programs (`sl_share::ShareReader`), kept alike. A
//! device can only be read once at a time: one reader is shared by every
//! surface, the preview and the thumbnails, whatever the number of library
//! entries that name it.
//!
//! A camera is opened when a surface or the preview asks for its picture,
//! and ahead of the show while « Vidéo » is on (`keep_ready`): it takes a
//! second or so to start, which would show at a change of scene. A
//! thumbnail never opens one (`seen`): looking at the library must not
//! light up every camera of the room. One nobody asked for lately is closed
//! (`retire_idle`): its light goes out, another program can have it.
//!
//! A camera cut during the show, or missing at its start, is said once in
//! the status bar (`news`), and so is its return.
//!
//! All on the window's thread, inside `Layers::update` and the frame; no
//! call waits (a reader has threads of its own).

use std::path::Path;
use std::sync::Arc;

use sl_share::{ShareReader, Way};
use sl_video::{LiveReader, LiveStatus, Picture, WantedDevice};

use crate::camera::{CameraInput, WhenCut, kind, trouble};
use crate::media::Media;

/// Seconds a camera is read once nobody asks for its pictures: more than a
/// video, because it is long to start again.
const IDLE_AFTER: f64 = 10.0;
/// Cameras read ahead of the show, at most: each takes its share of the USB
/// bus and of the processor.
const READY: usize = 4;
/// Seconds a size nobody asks for any more holds a device before another
/// size is given to it.
const SIZE_HELD: f64 = 0.5;

/// What reads a device: a `LiveReader`, an `ShareReader`, or a made-up one in
/// tests.
pub trait Reads: std::fmt::Debug + Send {
    fn latest(&self) -> Option<Arc<Picture>>;
    fn status(&self) -> LiveStatus;
    fn rate(&self) -> f32;
}

impl Reads for LiveReader {
    fn latest(&self) -> Option<Arc<Picture>> {
        Self::latest(self)
    }
    fn status(&self) -> LiveStatus {
        Self::status(self)
    }
    fn rate(&self) -> f32 {
        Self::rate(self)
    }
}

impl Reads for ShareReader {
    fn latest(&self) -> Option<Arc<Picture>> {
        Self::latest(self)
    }
    fn status(&self) -> LiveStatus {
        Self::status(self)
    }
    fn rate(&self) -> f32 {
        Self::rate(self)
    }
}

/// How a device is opened: by the reader of its way, or a made-up one in
/// tests.
#[derive(Debug, Clone, Copy)]
struct Opener(fn(&WantedDevice) -> Box<dyn Reads>);

impl Default for Opener {
    fn default() -> Self {
        Self(|wanted| match Way::of(wanted.way) {
            None => Box::new(LiveReader::open(wanted.clone(), super::ffmpeg().map(Path::to_path_buf))),
            Some(way) => Box::new(ShareReader::open(way, wanted.name.clone())),
        })
    }
}

/// What a camera gives a picture this frame.
#[derive(Debug, Clone)]
pub enum Given {
    /// Its newest picture, or its last one once it is cut.
    Picture(Arc<Picture>),
    /// It starts: what was there stays.
    Waiting,
    /// It has nothing to show.
    Nothing,
}

/// How a camera being read is doing, for the inspector.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraState {
    pub status: LiveStatus,
    /// Pictures per second.
    pub rate: f32,
    /// The size of its pictures, once one came.
    pub size: Option<(u32, u32)>,
}

/// A device being read.
#[derive(Debug)]
struct Reading {
    reader: Box<dyn Reads>,
    /// What it was opened for.
    wanted: Arc<WantedDevice>,
    /// When it was last asked for, in seconds…
    asked: f64,
    /// … and when it was at the size it was opened at.
    asked_so: f64,
    /// It gave pictures.
    played: bool,
    /// It was said to be in trouble (`news`), and not back yet.
    told: bool,
}

/// Every camera being read. Owned by `Assets`.
#[derive(Debug, Default)]
pub struct Cameras {
    /// A handful at most: looked through at each request.
    reading: Vec<Reading>,
    /// This frame's time, in seconds, stamped on the cameras asked for.
    now: f64,
    /// What there is to say, and whether it is bad.
    news: Vec<(String, bool)>,
    opener: Opener,
}

/// Whether two wishes are for the same device, whatever its size.
fn same_device(a: &WantedDevice, b: &WantedDevice) -> bool {
    a.way == b.way && a.name == b.name && a.place == b.place
}

impl Cameras {
    /// What `input` gives now, for a surface or the preview: opened the
    /// first time, its first picture comes a second or so later.
    pub fn request(&mut self, input: &CameraInput) -> Given {
        let reader = self.asked_for(&input.device);
        match (reader.latest(), reader.status()) {
            (Some(picture), status) if status == LiveStatus::Playing || input.when_cut == WhenCut::LastPicture => Given::Picture(picture),
            (None, LiveStatus::Starting | LiveStatus::Playing) => Given::Waiting,
            _ => Given::Nothing,
        }
    }

    /// The reader of `device`, opened if nothing reads it, and stamped.
    fn asked_for(&mut self, device: &Arc<WantedDevice>) -> &dyn Reads {
        let now = self.now;
        let place = self.reading.iter().position(|r| same_device(&r.wanted, device)).unwrap_or_else(|| {
            let reader = (self.opener.0)(device);
            self.reading.push(Reading { reader, wanted: Arc::clone(device), asked: now, asked_so: now, played: false, told: false });
            self.reading.len() - 1
        });
        let reading = &mut self.reading[place];
        reading.asked = now;
        if reading.wanted.size == device.size {
            reading.asked_so = now;
        } else if now - reading.asked_so >= SIZE_HELD || now < reading.asked_so {
            // The size was changed. The one before is let go of first: two
            // readers cannot hold the device.
            reading.reader = Box::new(Closed);
            reading.reader = (self.opener.0)(device);
            (reading.wanted, reading.asked_so) = (Arc::clone(device), now);
        }
        reading.reader.as_ref()
    }

    /// The last picture of `device` if it is being read, for a thumbnail:
    /// never opens it.
    #[must_use]
    pub fn seen(&self, device: &WantedDevice) -> Option<Arc<Picture>> {
        self.reading.iter().find(|r| same_device(&r.wanted, device))?.reader.latest()
    }

    /// How `device` is doing, if it is being read.
    #[must_use]
    pub fn state(&self, device: &WantedDevice) -> Option<CameraState> {
        let reader = &self.reading.iter().find(|r| same_device(&r.wanted, device))?.reader;
        Some(CameraState { status: reader.status(), rate: reader.rate(), size: reader.latest().map(|picture| picture.size()) })
    }

    /// Reads the library's first cameras ahead, while pictures go out: a
    /// scene that shows one has its picture at once.
    pub fn keep_ready(&mut self, library: &[Media]) {
        for input in library.iter().filter_map(Media::camera).take(READY) {
            self.asked_for(&input.device);
        }
    }

    /// Notes this frame's time, notes what there is to say of the cameras
    /// being read, and closes those nobody asked for lately. Call once per
    /// frame, before asking for any picture.
    pub fn retire_idle(&mut self, now: f64) {
        self.now = now;
        self.reading.retain(|reading| now - reading.asked < IDLE_AFTER);
        for reading in &mut self.reading {
            self.news.extend(reading.look());
        }
    }

    /// What there is to say since the last call: each line, and whether it
    /// is bad news.
    pub fn news(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.news)
    }

    /// Cameras being read now, for the Performances window.
    #[must_use]
    pub fn count(&self) -> usize {
        self.reading.len()
    }
}

impl Reading {
    /// Notes how the device is doing, and says it the first time it is in
    /// trouble, then once it is back.
    fn look(&mut self) -> Option<(String, bool)> {
        let status = self.reader.status();
        let (name, kind) = (&self.wanted.name, kind(self.wanted.way));
        if status == LiveStatus::Playing {
            self.played = true;
            return std::mem::take(&mut self.told).then(|| (format!("{kind} « {name} » : ses images arrivent"), false));
        }
        let why = trouble(&status, self.wanted.way).filter(|_| !self.told)?;
        self.told = true;
        let cut = if self.played { "coupée, " } else { "" };
        Some((format!("{kind} « {name} » : {cut}{why}"), true))
    }
}

/// Stands for a reader that was let go of, until the next one is there.
#[derive(Debug)]
struct Closed;

impl Reads for Closed {
    fn latest(&self) -> Option<Arc<Picture>> {
        None
    }
    fn status(&self) -> LiveStatus {
        LiveStatus::Starting
    }
    fn rate(&self) -> f32 {
        0.0
    }
}

#[cfg(test)]
pub mod tests;
