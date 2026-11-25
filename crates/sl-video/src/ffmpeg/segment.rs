//! One `ffmpeg` process that gives a run of pictures (`plan::Run`), and the
//! thread that reads them. The thread waits when enough pictures are ready
//! (the process then waits too, on its full pipe), so a run is paced by
//! whoever takes its pictures and holds a bounded amount of memory.
//!
//! Started and ended by a decoder's control thread (`decoder`); its
//! pictures are taken by the window's thread, under the decoder's lock and
//! for a few pointers only. Dropping a run ends its process.

use std::collections::VecDeque;
use std::io::BufReader;
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::colors::YuvColors;
use crate::ffmpeg::args::{Form, run_args};
use crate::ffmpeg::pipe::{self, PictureReader, PipeError, Wire};
use crate::ffmpeg::plan::{Run, Seen};
use crate::ffmpeg::program;
use crate::picture::{Picture, Pixels, Pool};

/// Memory for the pictures ready ahead in a run, in bytes.
const READY_BYTES: usize = 96 << 20;
/// Pictures ready ahead in a run, at least and at most.
const READY: (usize, usize) = (3, 12);

/// What is needed to start a run.
#[derive(Debug, Clone, Copy)]
pub struct Order<'a> {
    /// The video file.
    pub path: &'a std::path::Path,
    /// The `ffmpeg` program.
    pub program: &'a std::path::Path,
    /// Size, rate, form of the pictures.
    pub form: Form,
    /// How to read YUV values.
    pub colors: YuvColors,
    /// Every pixel is opaque.
    pub opaque: bool,
    /// Bytes of one picture, about.
    pub picture_bytes: usize,
    /// Where the pictures' buffers come from and go back to.
    pub pool: &'a Arc<Pool>,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// The process stopped without a word.
    Quiet,
    /// It stopped on an error: why, in French.
    Error(String),
}

#[derive(Debug, Default)]
struct State {
    /// Pictures ready, in order.
    ready: VecDeque<(u64, Arc<Picture>)>,
    taken: Option<u64>,
    newest: Option<u64>,
    ending: Option<Ending>,
    stop: bool,
}

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    /// A picture was taken, or the run is dropped.
    room: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A run going on.
#[derive(Debug)]
pub struct Segment {
    id: u64,
    run: Run,
    child: Child,
    shared: Arc<Shared>,
    started: Instant,
}

impl Drop for Segment {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.room.notify_all();
        // Best effort: the process may already have ended.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Segment {
    /// Starts the process of `run`, numbered `id`, and its threads.
    pub fn start(id: u64, run: Run, order: &Order<'_>) -> Result<Self, String> {
        let args = run_args(order.path, &run, order.form)?;
        let not_started = |e: std::io::Error| format!("ffmpeg n'a pas démarré ({e})");
        let mut child = program::command(order.program)
            .args(args)
            .spawn()
            .map_err(not_started)?;
        let pipes = (child.stdout.take(), child.stderr.take());
        // From here on, dropping `segment` ends the process.
        let segment = Self {
            id,
            run,
            child,
            shared: Arc::default(),
            started: Instant::now(),
        };
        let (Some(pictures), Some(messages)) = pipes else {
            return Err("ffmpeg n'a pas démarré".to_owned());
        };
        let errors = spawn("ffmpeg-erreurs", move || pipe::first_lines(BufReader::new(messages)));
        let reading = Reading {
            run,
            reader: PictureReader::new(BufReader::new(pictures), order.form.wire, order.colors),
            wire: order.form.wire,
            opaque: order.opaque,
            room: room(&run, order.picture_bytes),
            pool: Arc::clone(order.pool),
            shared: Arc::clone(&segment.shared),
            errors: errors.map_err(not_started)?,
        };
        spawn("ffmpeg-images", move || reading.run()).map_err(not_started)?;
        Ok(segment)
    }

    /// Its number.
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Where it stands.
    pub fn seen(&self) -> Seen {
        let state = self.shared.lock();
        Seen {
            id: self.id,
            run: self.run,
            taken: state.taken,
            newest: state.newest,
            ended: state.ending.is_some(),
            age: self.started.elapsed().as_secs_f64(),
        }
    }

    /// How it ended, once it has.
    pub fn ending(&self) -> Option<Ending> {
        self.shared.lock().ending.clone()
    }

    /// The last picture at or before `target`. Those passed are let go,
    /// unless the run keeps its pictures.
    pub fn take(&self, target: u64) -> Option<(u64, Arc<Picture>)> {
        let mut state = self.shared.lock();
        if self.run.keep {
            let after = state.ready.partition_point(|(index, _)| *index <= target);
            let found = after.checked_sub(1).and_then(|at| state.ready.get(at).cloned());
            return found;
        }
        let mut last = None;
        while state.ready.front().is_some_and(|(index, _)| *index <= target) {
            last = state.ready.pop_front();
        }
        if let Some((index, _)) = &last {
            state.taken = Some(*index);
            drop(state);
            self.shared.room.notify_all();
        }
        last
    }
}

/// How many pictures a run holds ready before its process waits.
fn room(run: &Run, picture_bytes: usize) -> usize {
    if run.keep {
        // Its memory was counted when the run was chosen.
        return usize::try_from(run.count).unwrap_or(usize::MAX);
    }
    let (least, most) = READY;
    (READY_BYTES / picture_bytes.max(1)).clamp(least, most)
}

/// Starts a named thread.
fn spawn<T: Send + 'static>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> std::io::Result<JoinHandle<T>> {
    std::thread::Builder::new().name(name.to_owned()).spawn(work)
}

/// The thread that reads a run's pictures.
struct Reading<R> {
    run: Run,
    reader: PictureReader<R>,
    wire: Wire,
    opaque: bool,
    room: usize,
    pool: Arc<Pool>,
    shared: Arc<Shared>,
    errors: JoinHandle<Vec<String>>,
}

impl<R: std::io::BufRead> Reading<R> {
    /// Reads until the stream ends or the run is dropped.
    fn run(mut self) {
        let mut given = 0u64;
        let ending = loop {
            match self.read() {
                Ok(picture) => {
                    let index = self.run.from + given * self.run.stride;
                    given += 1;
                    if !self.hand_over(index, picture) {
                        return;
                    }
                }
                Err(PipeError::Unexpected(reason)) => break Ending::Error(reason.to_owned()),
                Err(PipeError::Ended) => break self.ended(given > 0),
            }
        };
        self.shared.lock().ending = Some(ending);
    }

    /// The process stopped: its error lines are complete once it has.
    fn ended(&mut self, had_pictures: bool) -> Ending {
        let errors = std::mem::replace(&mut self.errors, std::thread::spawn(Vec::new));
        let errors = errors.join().unwrap_or_default();
        if errors.is_empty() {
            Ending::Quiet
        } else {
            Ending::Error(pipe::failure_reason(had_pictures, &errors))
        }
    }

    fn read(&mut self) -> Result<Picture, PipeError> {
        let mut data = self.pool.take_bytes();
        let size = self.reader.next_into(&mut data)?;
        let pixels = match self.wire {
            Wire::Yuv => Pixels::Yuv420 {
                data,
                colors: self.reader.colors(),
            },
            Wire::Rgba => Pixels::Rgba {
                data,
                opaque: self.opaque,
            },
        };
        Ok(Picture::new(size, pixels, &self.pool))
    }

    /// Puts a picture with those ready, once there is room; `false` when
    /// the run was dropped.
    fn hand_over(&self, index: u64, picture: Picture) -> bool {
        let mut state = self.shared.lock();
        while state.ready.len() >= self.room && !state.stop {
            state = self
                .shared
                .room
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.ready.push_back((index, Arc::new(picture)));
        state.newest = Some(index);
        !state.stop
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use super::*;

    /// A YUV4MPEG2 stream of `count` 2 × 2 pictures.
    fn stream(count: usize) -> Cursor<Vec<u8>> {
        let mut bytes = b"YUV4MPEG2 W2 H2 F25:1 C420\n".to_vec();
        for value in 0..count {
            bytes.extend(b"FRAME\n");
            bytes.extend([u8::try_from(value).unwrap(); 6]);
        }
        Cursor::new(bytes)
    }

    fn reading(run: Run, room: usize, count: usize, errors: &'static [&'static str]) -> Reading<Cursor<Vec<u8>>> {
        Reading {
            run,
            reader: PictureReader::new(stream(count), Wire::Yuv, YuvColors::default()),
            wire: Wire::Yuv,
            opaque: true,
            room,
            pool: Arc::default(),
            shared: Arc::default(),
            errors: std::thread::spawn(move || errors.iter().map(|e| (*e).to_owned()).collect()),
        }
    }

    const FLOW: Run = Run {
        from: 100,
        count: 50,
        stride: 2,
        keep: false,
    };

    #[test]
    fn pictures_are_numbered_from_the_run_s_first_by_its_stride() {
        let reading = reading(FLOW, 50, 5, &[]);
        let shared = Arc::clone(&reading.shared);
        reading.run();
        let state = shared.lock();
        let numbers: Vec<u64> = state.ready.iter().map(|(index, _)| *index).collect();
        assert_eq!(numbers, [100, 102, 104, 106, 108]);
        assert_eq!((state.newest, &state.ending), (Some(108), &Some(Ending::Quiet)));
    }

    #[test]
    fn a_run_waits_when_enough_pictures_are_ready() {
        let reading = reading(FLOW, 3, 8, &[]);
        let shared = Arc::clone(&reading.shared);
        let thread = std::thread::spawn(move || reading.run());
        let until = |enough: &dyn Fn(&State) -> bool| {
            let give_up = Instant::now() + Duration::from_secs(20);
            while !enough(&shared.lock()) {
                assert!(Instant::now() < give_up);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        until(&|s| s.ready.len() == 3);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(shared.lock().newest, Some(104), "waits");
        shared.lock().ready.clear();
        shared.room.notify_all();
        until(&|s| s.newest == Some(110));
        shared.lock().stop = true;
        shared.room.notify_all();
        thread.join().unwrap();
        assert_eq!(shared.lock().ending, None, "dropped, not ended");
    }

    #[test]
    fn an_error_of_ffmpeg_is_given_in_french() {
        let broken = reading(FLOW, 3, 0, &["[mov @ 00] moov atom not found"]);
        let shared = Arc::clone(&broken.shared);
        broken.run();
        let ending = shared.lock().ending.clone();
        assert_eq!(ending, Some(Ending::Error("fichier incomplet ou abîmé".to_owned())));
    }

    #[test]
    fn heavy_pictures_are_held_in_small_numbers() {
        let uhd = 3840 * 2160 * 3 / 2;
        assert_eq!(room(&FLOW, uhd), 8);
        assert_eq!(room(&FLOW, uhd * 4), 3, "8K");
        assert_eq!(room(&FLOW, 1000), 12);
        assert_eq!(room(&Run { keep: true, ..FLOW }, uhd), 50, "counted when chosen");
    }
}
