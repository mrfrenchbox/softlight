//! Where MIDI ports come from: the system's (`midir_backend.rs`, WinMM
//! on Windows and CoreMIDI on a Mac), or fakes in tests.
//!
//! Called by the scanning thread of `hub.rs`, about every two seconds,
//! and by its output thread for every message sent.

/// What an input port calls for each buffer it receives: a timestamp in
/// microseconds (from an unspecified start, only for comparing) and the
/// bytes. Called on the system's MIDI thread: it must never block.
pub type Sink = Box<dyn FnMut(u64, &[u8]) + Send>;

/// An open input port; closed when dropped.
pub trait InputPort: Send + std::fmt::Debug {}

/// An open output port; closed when dropped.
pub trait OutputPort: Send + std::fmt::Debug {
    /// Sends one message, or says why it could not (the device is gone).
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
}

/// A port as the system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    /// Its name; two controllers of the same model share it.
    pub name: String,
    /// What the system knows it by: two ports never share it, and the
    /// same device plugged elsewhere has another one.
    pub id: String,
}

/// The MIDI ports of a computer. Errors are in French, for the
/// Interfaces view.
pub trait Backend: Send {
    /// The input ports now, in the system's order.
    fn inputs(&mut self) -> Result<Vec<Port>, String>;

    /// The output ports now, in the system's order.
    fn outputs(&mut self) -> Result<Vec<Port>, String>;

    /// Opens input number `index` of the last `inputs` listing, which was
    /// called `name`; `sink` receives what it sends.
    fn open_input(&mut self, index: usize, name: &str, sink: Sink) -> Result<Box<dyn InputPort>, String>;

    /// Opens output number `index` of the last `outputs` listing, which
    /// was called `name`.
    fn open_output(&mut self, index: usize, name: &str) -> Result<Box<dyn OutputPort>, String>;
}
