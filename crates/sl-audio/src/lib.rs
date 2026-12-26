//! softlight's sound, without interface: the soundtracks of videos, and
//! plain sound files, decoded by the `ffmpeg` program, mixed and played on
//! a sound output of the computer.
//!
//! Nothing here decides when or where a sound plays. The application says
//! what must be heard now (`Speaker::play`: files, positions, volumes) as
//! often as it likes, at each tick of the show, and the sound follows:
//! each track is held to its position (`mix`), waits when it is early,
//! skips when it is late, and is started again elsewhere when it is lost.
//! So a sound stays with its picture whatever the sound card's own clock
//! does, and stops by itself when the application says nothing more.
//!
//! - `track`: a file decoded ahead into a bounded queue, looped without a
//!   gap, on a thread of its own;
//! - `mix`: the tracks put together, pure maths called by the sound card's
//!   callback, which never waits nor allocates;
//! - `output`: the sound devices (cpal);
//! - `speaker`: the thread that starts and stops all of it;
//! - `overview`: apart from all this, a file looked at as a whole, for its
//!   length and its waveform.
//!
//! Neither the light nor the pictures ever wait for the sound: `play` and
//! `said` copy a few values under a lock nobody holds for long.

mod mix;
mod output;
mod overview;
mod speaker;
mod track;

use std::path::PathBuf;

pub use overview::{Overview, PEAKS_PER_SECOND, overview};
pub use speaker::{FileSound, Said, Speaker};

/// Most sounds heard at once; the first ones asked for win.
pub const MAX_VOICES: usize = 16;

/// A sound to be heard now.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// Whose sound it is, the same from one call to the next: another
    /// number is another sound, even of the same file.
    pub id: u64,
    /// The file.
    pub path: PathBuf,
    /// The part that plays, in seconds from the start of the file; `end`
    /// is infinite when the length is not known.
    pub start: f64,
    pub end: f64,
    /// Starts again at `start` once at `end`.
    pub looped: bool,
    /// Where it is now, in seconds from the start of the file.
    pub position: f64,
    /// Its volume, 0 to 1.
    pub gain: f32,
}

/// Everything to be heard now, and where.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wanted {
    /// The output, by the name the system gives it; `None`: its default.
    pub device: Option<String>,
    pub voices: Vec<Voice>,
}
