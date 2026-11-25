//! HAP videos, read by softlight itself (`sl-hap`). One thread per video
//! being played reads and unpacks pictures: first the one wanted now, then
//! the few that come next if the playhead goes on as it does (speed, way,
//! loop, all known from the `Want`). Any picture of the file costs the
//! same, so a seek, a loop or the way back of a ping-pong are nothing
//! special.
//!
//! `request` runs on the window's thread and only looks at what is there.
//! The thread ends when the decoder is dropped (which does not wait for
//! it).

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sl_hap::{FrameIndex, HapReader};

use crate::clip::ClipInfo;
use crate::decoder::{Decoder, Failure, OpenError, Status, Want, open_reason};
use crate::picture::{Picture, Pixels, Pool};

/// Pictures made ready ahead of the one shown, one screen refresh apart.
const AHEAD: u32 = 4;
/// A screen refresh, in seconds.
const REFRESH: f64 = 1.0 / 60.0;
/// How long the thread waits for another request before looking again.
const LOOK_AGAIN: Duration = Duration::from_millis(100);
/// Pictures in a row that cannot be read before a video that never showed
/// any is given up.
const HOPELESS: usize = 5;

/// One picture made ready.
#[derive(Debug)]
struct Slot {
    index: usize,
    /// `None` for a picture that cannot be read: the previous one stays.
    picture: Option<Arc<Picture>>,
    /// The last request that wanted it (0: made ready ahead, not wanted
    /// yet). A picture may be shown late, never early.
    wanted: u64,
}

/// What the decoder and its thread share.
#[derive(Debug, Default)]
struct State {
    want: Option<Want>,
    /// Requests so far.
    requests: u64,
    slots: Vec<Slot>,
    /// The picture given last.
    shown: Option<Arc<Picture>>,
    /// Pictures that could not be read, until one could.
    failures: usize,
    failed: Option<String>,
    stop: bool,
}

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    /// Another request came, or the decoder is dropped.
    asked: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A HAP video being played.
#[derive(Debug)]
pub struct HapDecoder {
    clip: ClipInfo,
    index: FrameIndex,
    shared: Arc<Shared>,
}

impl HapDecoder {
    /// Opens `path` and starts its thread. Waits for the disk.
    /// `blocks`: the pictures are handed over as the graphics card takes
    /// them; otherwise as RGBA pixels, unpacked by the processor.
    pub(crate) fn open(path: &Path, blocks: bool) -> Result<Self, OpenError> {
        let reader = reader(path)?;
        let clip = ClipInfo::of_hap(reader.info());
        let index = reader.index().clone();
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            asked: Condvar::new(),
        });
        let mut worker = Worker {
            reader,
            index: index.clone(),
            blocks,
            opaque: !clip.alpha,
            pool: Arc::default(),
            shared: Arc::clone(&shared),
        };
        std::thread::Builder::new()
            .name("softlight vidéo HAP".to_owned())
            .spawn(move || worker.run())
            .map_err(|e| failed(format!("lecture impossible à démarrer ({e})")))?;
        Ok(Self {
            clip,
            index,
            shared,
        })
    }

    /// What `path` is, without playing it. Waits for the disk.
    pub(crate) fn describe(path: &Path) -> Result<ClipInfo, OpenError> {
        Ok(ClipInfo::of_hap(reader(path)?.info()))
    }
}

fn failed(why: String) -> OpenError {
    OpenError::Failed(Failure::Because(why))
}

/// Opens `path` as a HAP file.
fn reader(path: &Path) -> Result<HapReader<BufReader<File>>, OpenError> {
    let file = File::open(path).map_err(|e| failed(open_reason(&e)))?;
    HapReader::new(BufReader::new(file)).map_err(|e| {
        if e.wants_ffmpeg() {
            OpenError::NotMine
        } else {
            failed(e.to_string())
        }
    })
}

impl Decoder for HapDecoder {
    fn request(&mut self, want: &Want) -> Option<Arc<Picture>> {
        let target = frame_at(&self.index, want.time());
        let mut guard = self.shared.lock();
        let state = &mut *guard;
        state.want = Some(*want);
        state.requests += 1;
        let request = state.requests;
        if let Some(slot) = state.slots.iter_mut().find(|s| s.index == target) {
            slot.wanted = request;
        }
        if let Some(picture) = best(&state.slots, target) {
            state.shown = Some(picture);
        }
        let shown = state.shown.clone();
        drop(guard);
        self.shared.asked.notify_one();
        shown
    }

    fn status(&self) -> Status {
        let state = self.shared.lock();
        match &state.failed {
            Some(reason) => Status::Failed(Failure::Because(reason.clone())),
            None if state.shown.is_some() => Status::Playing,
            None => Status::Starting,
        }
    }

    fn clip(&self) -> Option<ClipInfo> {
        Some(self.clip.clone())
    }
}

impl Drop for HapDecoder {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.asked.notify_one();
    }
}

/// The frame on screen at `time` seconds.
fn frame_at(index: &FrameIndex, time: f64) -> usize {
    let time = if time.is_finite() { time.max(0.0) } else { 0.0 };
    index.frame_at(Duration::try_from_secs_f64(time).unwrap_or(Duration::MAX))
}

/// The slot wanted last, if any was.
fn last_wanted(slots: &[Slot]) -> Option<&Slot> {
    slots.iter().filter(|s| s.wanted > 0).max_by_key(|s| s.wanted)
}

/// The picture to show for frame `target`: itself, else the last one
/// wanted (reading is late). `None`: keep the one shown. A picture made
/// ready ahead of its time is never shown early.
fn best(slots: &[Slot], target: usize) -> Option<Arc<Picture>> {
    let exact = slots.iter().find(|s| s.index == target);
    exact.or_else(|| last_wanted(slots))?.picture.clone()
}

/// The frames to have ready for `want`, the one wanted now first.
fn upcoming(index: &FrameIndex, want: &Want) -> Vec<usize> {
    let mut frames = vec![frame_at(index, want.time())];
    if want.is_still() {
        return frames;
    }
    for refresh in 1..=AHEAD {
        let frame = frame_at(index, want.after(f64::from(refresh) * REFRESH));
        if !frames.contains(&frame) {
            frames.push(frame);
        }
    }
    frames
}

/// The thread's own side: the file, and what it needs to make pictures.
struct Worker {
    reader: HapReader<BufReader<File>>,
    index: FrameIndex,
    blocks: bool,
    opaque: bool,
    pool: Arc<Pool>,
    shared: Arc<Shared>,
}

impl Worker {
    /// Reads pictures until the decoder is dropped, or the video is given
    /// up.
    fn run(&mut self) {
        while let Some((frame, wanted)) = self.next_frame() {
            let picture = self.read(frame);
            let mut state = self.shared.lock();
            match &picture {
                Ok(_) => state.failures = 0,
                Err(reason) => {
                    state.failures += 1;
                    let hopeless = HOPELESS.min(self.index.len());
                    if state.shown.is_none() && state.failures >= hopeless {
                        state.failed = Some(reason.clone());
                        return;
                    }
                }
            }
            state.slots.push(Slot {
                index: frame,
                picture: picture.ok(),
                wanted,
            });
        }
    }

    /// Waits until a frame is missing: which, and the request that wants
    /// it (0: made ready ahead). `None` once the decoder is dropped. Slots
    /// no longer useful are let go, but the last one wanted: shown until a
    /// better one comes.
    fn next_frame(&self) -> Option<(usize, u64)> {
        let mut state = self.shared.lock();
        loop {
            if state.stop {
                return None;
            }
            if let Some(want) = state.want {
                let frames = upcoming(&self.index, &want);
                let latest = last_wanted(&state.slots).map(|s| s.wanted);
                state
                    .slots
                    .retain(|s| frames.contains(&s.index) || Some(s.wanted) == latest);
                let missing = frames
                    .iter()
                    .position(|f| state.slots.iter().all(|s| s.index != *f));
                if let Some(rank) = missing {
                    let wanted = if rank == 0 { state.requests } else { 0 };
                    return frames.get(rank).map(|frame| (*frame, wanted));
                }
            }
            state = match self.shared.asked.wait_timeout(state, LOOK_AGAIN) {
                Ok((state, _)) => state,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
    }

    /// Reads one frame and makes a picture of it.
    fn read(&mut self, frame: usize) -> Result<Arc<Picture>, String> {
        let mut unpacked = self.pool.take_frame();
        if let Err(error) = self.reader.read_frame_into(frame, &mut unpacked) {
            self.pool.give_frame(unpacked);
            return Err(error.to_string());
        }
        let size = (unpacked.width(), unpacked.height());
        let pixels = if self.blocks {
            Pixels::Blocks(unpacked)
        } else {
            let mut data = self.pool.take_bytes();
            unpacked.to_rgba_into(&mut data);
            self.pool.give_frame(unpacked);
            Pixels::Rgba {
                data,
                opaque: self.opaque,
            }
        };
        Ok(Arc::new(Picture::new(size, pixels, &self.pool)))
    }
}

#[cfg(test)]
mod tests;
