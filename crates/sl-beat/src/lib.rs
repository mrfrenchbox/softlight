//! softlight's tempo from the sound: the sound the computer plays itself
//! (« Son du PC ») or a line or microphone input (« Entrée son »).
//!
//! - `detector`: the onset curve of a sound and the tempo it repeats (pure);
//! - `ears`: when that tempo is sure enough to give the show (pure);
//! - `listener`: the background thread, « softlight tempo », that opens the
//!   sound device chosen (cpal), feeds the ears and sends what they hear
//!   into a bounded queue the application drains at each tick;
//! - `timecode`: another thread, for the sound of a timecode (LTC) on an
//!   input;
//! - `capture`: the sound of a device, for both threads.
//!
//! No interface here and nothing the light waits for: the thread never
//! touches the show, and a device that stops or disappears only says so.

mod capture;
pub mod detector;
pub mod ears;
pub mod listener;
pub mod timecode;

pub use listener::{Beat, Listener, Message};

/// Where the tempo comes from: a choice of this computer (its devices),
/// kept in its preferences, not in the show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// Typed or tapped: nothing is listened to.
    #[default]
    Manual,
    /// The sound this computer plays (an output device, captured).
    Computer,
    /// A line or microphone input.
    Input,
}

/// The source and its device, by name; `None`: the system's default one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choice {
    pub source: Source,
    pub device: Option<String>,
}

/// How the sound is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hearing {
    /// Nothing (or almost) comes in.
    Silence,
    /// Sound, but no rhythm that repeats.
    NoRhythm,
    /// A tempo, not sure enough yet to be given.
    Searching(f32),
    /// The tempo given to the show.
    Steady(f32),
}

/// Why nothing is heard from the source chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// This computer cannot capture its own sound (on Linux: no PulseAudio
    /// or PipeWire server; on a Mac before macOS 14.6, or the permission
    /// « Enregistrement audio du système » refused). Detail from the system.
    NoComputerSound(String),
    /// The device chosen is not there (unplugged): looked for again.
    Missing(String),
    /// The device would not open, or stopped: tried again. Detail from the
    /// system.
    Failed(String),
}

/// What the listening thread is doing.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Nothing listened to (« Manuel »).
    Off,
    /// The device chosen, by name, and how it is heard.
    Listening { device: String, hearing: Hearing },
    /// Nothing heard, and why; tried again every few seconds.
    Trouble(Problem),
}

/// The devices this computer offers for each source, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Devices {
    /// Outputs whose sound can be captured (on Linux, their « Monitor of … »).
    pub computer: Vec<String>,
    /// Line and microphone inputs.
    pub inputs: Vec<String>,
}
