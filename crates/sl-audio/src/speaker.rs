//! The thread « softlight son »: it opens the sound output when something
//! must be heard, starts a track for each sound wanted, tells each where
//! it must be, replaces the ones lost, lets go of the ones no longer
//! wanted, and closes the output after a while of silence.
//!
//! The application only writes what it wants (`Speaker::play`) and reads
//! what is going on (`Speaker::said`); a device that disappears, a file
//! that cannot be read or without sound never reach it otherwise. If it
//! says nothing for `STALE`, everything goes silent.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::mix::{Aim, Desk, Line, Track, mixer};
use crate::track::{Failure, Feed, Part, start};
use crate::{MAX_VOICES, Voice, Wanted, output};

/// Between two looks at what is wanted.
const LOOK_EVERY: Duration = Duration::from_millis(10);
/// … and while nothing is.
const REST: Duration = Duration::from_millis(40);
/// Without news of the application for this long, silence.
const STALE: Duration = Duration::from_millis(1500);
/// The output is closed after this long without a sound.
const IDLE: Duration = Duration::from_secs(8);
/// A device or a file that failed is tried again after this long.
const RETRY: Duration = Duration::from_secs(5);
/// An output that asks for nothing for this long is opened again.
const STUCK: Duration = Duration::from_secs(4);

/// What became of the sound of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSound {
    /// It plays, or is about to.
    Playing,
    /// The file has none.
    None,
    /// A short reason in French.
    Unreadable(String),
}

/// What the thread says of itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Said {
    /// The output open.
    pub device: Option<String>,
    /// Why there is no sound at all, in French.
    pub trouble: Option<String>,
    /// The files wanted.
    pub files: HashMap<PathBuf, FileSound>,
    /// The outputs of this computer, once asked for (`list_devices`).
    pub devices: Vec<String>,
}

#[derive(Debug, Default)]
struct Shared {
    /// What is wanted, and since when.
    wanted: Mutex<Option<(Wanted, Instant)>>,
    said: Mutex<Said>,
    list: AtomicBool,
    stop: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The sound, seen from the application.
#[derive(Debug)]
pub struct Speaker {
    shared: Arc<Shared>,
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Speaker {
    /// Starts the thread, silent. `ffmpeg`: the program that reads sounds;
    /// without it, nothing is ever heard (and `Said::trouble` says so).
    ///
    /// # Errors
    /// The system refused a thread.
    pub fn start(ffmpeg: Option<PathBuf>) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let inside = Arc::clone(&shared);
        std::thread::Builder::new().name("softlight son".to_owned()).spawn(move || Thread::new(ffmpeg, inside).run())?;
        Ok(Self { shared })
    }

    /// What must be heard from now on; the positions are those at `at`.
    pub fn play(&self, wanted: Wanted, at: Instant) {
        *lock(&self.shared.wanted) = Some((wanted, at));
    }

    /// What is going on.
    #[must_use]
    pub fn said(&self) -> Said {
        lock(&self.shared.said).clone()
    }

    /// Asks for the outputs of this computer: `Said::devices`, in a moment.
    pub fn list_devices(&self) {
        self.shared.list.store(true, Ordering::Relaxed);
    }
}

/// A sound going on.
struct Heard {
    part: Part,
    line: Arc<Line>,
    /// Ends its decoding when dropped.
    feed: Feed,
}

impl Heard {
    /// Lets it fade out and go: enough is decoded ahead for that.
    fn leave(self, last: &Voice, at: Instant) {
        self.line.aim(Aim { leaving: true, ..aim(last, at) });
    }
}

/// An output and the sounds on it.
struct Playing {
    output: output::Open,
    desk: Desk,
    heard: HashMap<u64, Heard>,
    /// How often the card had asked, and when that last changed.
    asked: (u64, Instant),
}

struct Thread {
    ffmpeg: Option<PathBuf>,
    shared: Arc<Shared>,
    host: Option<cpal::Host>,
    playing: Option<Playing>,
    /// The output asked for when `playing` was opened.
    device: Option<String>,
    retry_at: Instant,
    /// The last time something was to be heard.
    useful_at: Instant,
    /// Files that gave nothing, and until when they are left alone
    /// (`None`: for as long as they are wanted without a break).
    left_alone: HashMap<PathBuf, (FileSound, Option<Instant>)>,
    /// The voices last wanted, by id, to say where one leaves from.
    last: HashMap<u64, Voice>,
}

fn aim(voice: &Voice, at: Instant) -> Aim {
    let gain = if voice.gain.is_finite() { voice.gain.clamp(0.0, 1.0) } else { 0.0 };
    Aim { position: voice.position, at, gain, leaving: false }
}

fn part_of(voice: &Voice) -> Part {
    Part { path: voice.path.clone(), start: voice.start, end: voice.end, looped: voice.looped }
}

impl Thread {
    fn new(ffmpeg: Option<PathBuf>, shared: Arc<Shared>) -> Self {
        let now = Instant::now();
        Self { ffmpeg, shared, host: None, playing: None, device: None, retry_at: now, useful_at: now, left_alone: HashMap::new(), last: HashMap::new() }
    }

    fn run(mut self) {
        while !self.shared.stop.load(Ordering::Relaxed) {
            if self.shared.list.swap(false, Ordering::Relaxed) {
                let names = output::names(self.host.get_or_insert_with(cpal::default_host));
                lock(&self.shared.said).devices = names;
            }
            let now = Instant::now();
            let (wanted, at) = lock(&self.shared.wanted).clone().unwrap_or_else(|| (Wanted::default(), now));
            let voices = if now.saturating_duration_since(at) > STALE { &[][..] } else { &wanted.voices[..wanted.voices.len().min(MAX_VOICES)] };
            self.look(&wanted.device, voices, at, now);
            std::thread::sleep(if self.playing.is_some() { LOOK_EVERY } else { REST });
        }
    }

    /// One look: the output, then each sound.
    fn look(&mut self, device: &Option<String>, voices: &[Voice], at: Instant, now: Instant) {
        self.left_alone.retain(|path, (_, until)| voices.iter().any(|v| v.path == *path) && until.is_none_or(|until| now < until));
        if !voices.is_empty() {
            self.useful_at = now;
        }
        let trouble = self.keep_output(device, now);
        let Some(playing) = &mut self.playing else {
            self.say(voices, trouble);
            return;
        };
        playing.desk.sweep();
        let mut going = std::mem::take(&mut playing.heard);
        for voice in voices {
            let part = part_of(voice);
            // Its own track if it still can reach its place…
            if let Some(heard) = going.remove(&voice.id) {
                if let Some(failure) = heard.feed.failure() {
                    let left = match failure {
                        Failure::NoSound => (FileSound::None, None),
                        Failure::Because(why) => (FileSound::Unreadable(why), Some(now + RETRY)),
                    };
                    self.left_alone.insert(voice.path.clone(), left);
                } else if heard.part == part && !heard.line.is_lost() {
                    heard.line.aim(aim(voice, at));
                    playing.heard.insert(voice.id, heard);
                    continue;
                }
                heard.leave(self.last.get(&voice.id).unwrap_or(voice), at);
            }
            // … else a new one, from where it is now.
            if self.left_alone.contains_key(&voice.path) {
                continue;
            }
            let Some(ffmpeg) = &self.ffmpeg else { continue };
            match begin(ffmpeg, voice, part, (at, now), playing) {
                Ok(heard) => {
                    playing.heard.insert(voice.id, heard);
                }
                Err(why) => {
                    self.left_alone.insert(voice.path.clone(), (FileSound::Unreadable(why), Some(now + RETRY)));
                }
            }
        }
        for (id, heard) in going {
            if let Some(voice) = self.last.get(&id) {
                heard.leave(voice, at);
            }
        }
        self.last = voices.iter().map(|v| (v.id, v.clone())).collect();
        self.say(voices, trouble);
    }

    /// Opens, changes or closes the output; says what is wrong with it.
    fn keep_output(&mut self, device: &Option<String>, now: Instant) -> Option<String> {
        if self.ffmpeg.is_none() {
            return Some("ffmpeg est introuvable : pas de son".to_owned());
        }
        if self.device != *device {
            self.device.clone_from(device);
            self.playing = None;
            self.retry_at = now;
        }
        let mut trouble = None;
        if let Some(playing) = &mut self.playing {
            let calls = playing.output.calls();
            if calls != playing.asked.0 {
                playing.asked = (calls, now);
            }
            let stuck = now.saturating_duration_since(playing.asked.1) > STUCK;
            trouble = playing.output.broken().or_else(|| stuck.then(|| "la sortie son ne répond plus".to_owned()));
            if trouble.is_some() || now.saturating_duration_since(self.useful_at) > IDLE {
                self.playing = None;
                self.retry_at = now + if trouble.is_some() { RETRY } else { Duration::ZERO };
            }
        }
        let wanted = now.saturating_duration_since(self.useful_at) < LOOK_EVERY;
        if self.playing.is_none() && wanted && now >= self.retry_at {
            let (mixer, desk) = mixer();
            match output::open(self.host.get_or_insert_with(cpal::default_host), device.as_deref(), mixer) {
                Ok(output) => {
                    let asked = (output.calls(), Instant::now());
                    self.playing = Some(Playing { output, desk, heard: HashMap::new(), asked });
                }
                Err(why) => {
                    self.retry_at = Instant::now() + RETRY;
                    trouble = Some(why);
                }
            }
        }
        // Kept while it waits to try again.
        if self.playing.is_none() && wanted && trouble.is_none() { lock(&self.shared.said).trouble.clone() } else { trouble }
    }

    fn say(&self, voices: &[Voice], trouble: Option<String>) {
        let files = voices.iter().map(|v| (v.path.clone(), self.left_alone.get(&v.path).map_or(FileSound::Playing, |(sound, _)| sound.clone()))).collect();
        let mut said = lock(&self.shared.said);
        said.device = self.playing.as_ref().map(|p| p.output.device.clone());
        said.trouble = trouble;
        said.files = files;
    }
}

/// Starts the sound of `voice` where it is `now` (its place was read
/// `at`), and hands it to the mixer.
fn begin(ffmpeg: &Path, voice: &Voice, part: Part, (at, now): (Instant, Instant), playing: &mut Playing) -> Result<Heard, String> {
    let from = place_now(voice, now.saturating_duration_since(at).as_secs_f64());
    let (feed, samples, course) = start(ffmpeg, &part, from, playing.output.rate).map_err(|e| format!("décodage impossible à démarrer ({e})"))?;
    let aim = aim(voice, at);
    let line = Line::new(aim);
    if !playing.desk.add(Track::new(samples, course, Arc::clone(&line), aim)) {
        return Err("trop de sons à la fois".to_owned());
    }
    Ok(Heard { part, line, feed })
}

/// Where a voice is `since` seconds after its position was read.
fn place_now(voice: &Voice, since: f64) -> f64 {
    let place = voice.position + since;
    let length = voice.end - voice.start;
    if voice.looped && length.is_finite() && length > 0.0 { voice.start + (place - voice.start).rem_euclid(length) } else { place.min(voice.end) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(position: f64, looped: bool) -> Voice {
        Voice { id: 1, path: "a.mp4".into(), start: 1.0, end: 3.0, looped, position, gain: 1.0 }
    }

    #[test]
    fn a_track_starts_where_the_picture_got_to_meanwhile() {
        assert!((place_now(&voice(2.5, true), 0.75) - 1.25).abs() < 1e-9, "round the loop");
        assert!((place_now(&voice(2.5, false), 0.75) - 3.0).abs() < 1e-9, "at the end");
        let open = Voice { end: f64::INFINITY, ..voice(2.5, true) };
        assert!((place_now(&open, 0.75) - 3.25).abs() < 1e-9);
    }

    #[test]
    fn without_ffmpeg_the_thread_says_so_opens_nothing_and_ends() {
        let speaker = Speaker::start(None).unwrap();
        let give_up = Instant::now() + Duration::from_secs(5);
        while speaker.said().trouble.is_none() && Instant::now() < give_up {
            speaker.play(Wanted { device: None, voices: vec![voice(1.0, true)] }, Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
        let said = speaker.said();
        assert_eq!((said.trouble.as_deref(), said.device), (Some("ffmpeg est introuvable : pas de son"), None));
        let shared = Arc::downgrade(&speaker.shared);
        drop(speaker);
        while shared.strong_count() > 0 {
            assert!(Instant::now() < give_up, "the thread goes on");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// By hand (`--ignored`): opens the computer's real output and plays a
    /// file that holds only silence. Nothing is heard.
    #[test]
    #[ignore = "opens the computer's sound output"]
    fn the_computer_s_output_plays_a_silent_file() {
        let ffmpeg = sl_video::find_ffmpeg(None, None, std::env::var_os("PATH")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("silence.wav");
        assert!(std::process::Command::new(&ffmpeg).args(["-loglevel", "error", "-f", "lavfi", "-i", "anullsrc", "-t", "3"]).arg(&path).status().unwrap().success());
        let speaker = Speaker::start(Some(ffmpeg)).unwrap();
        speaker.list_devices();
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(4) {
            let voice = Voice { id: 1, path: path.clone(), start: 0.0, end: 3.0, looped: true, position: began.elapsed().as_secs_f64() % 3.0, gain: 1.0 };
            speaker.play(Wanted { device: None, voices: vec![voice] }, Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
        let said = speaker.said();
        eprintln!("{said:?}");
        assert!(said.device.is_some() && said.trouble.is_none() && !said.devices.is_empty());
        assert_eq!(said.files.get(&path), Some(&FileSound::Playing));
    }
}
