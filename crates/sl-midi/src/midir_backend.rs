//! The computer's MIDI ports, through `midir` (WinMM on Windows,
//! CoreMIDI on a Mac, ALSA on Linux). Every listing makes a new `midir` client, so a
//! device plugged in since is seen on both systems. Active sensing is
//! ignored; the clock is kept (the tempo can follow it).
//!
//! Used by the scanning thread of `hub.rs` (listing and opening) and its
//! output thread (sending); see `spikes/midi-io` for the first trials.

use midir::{Ignore, MidiIO, MidiInput, MidiInputConnection, MidiInputPort, MidiOutput, MidiOutputConnection, MidiOutputPort};

use crate::backend::{Backend, InputPort, OutputPort, Port, Sink};
use crate::ports::{CLIENT, is_our_own, without_number};

/// The system's ports, as last listed.
#[derive(Default)]
pub struct MidirBackend {
    inputs: Vec<MidiInputPort>,
    outputs: Vec<MidiOutputPort>,
}

impl std::fmt::Debug for MidirBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MidirBackend").field("inputs", &self.inputs.len()).field("outputs", &self.outputs.len()).finish()
    }
}

impl MidirBackend {
    /// A backend that has listed nothing yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

fn refused(what: &str, why: impl std::fmt::Display) -> String {
    format!("{what} : {why}")
}

/// A port's name as softlight knows it; `None` for one that vanished, or
/// that softlight itself opened (Linux lists those, `ports.rs`).
fn name_of<IO: MidiIO>(io: &IO, port: &IO::Port) -> Option<String> {
    let name = io.port_name(port).ok()?;
    if !cfg!(target_os = "linux") {
        return Some(name);
    }
    (!is_our_own(&name)).then(|| without_number(&name).to_owned())
}

/// `io`'s ports, described (`id` gives what the system knows one by),
/// with the ports themselves.
fn listed<IO: MidiIO>(io: &IO, id: impl Fn(&IO::Port) -> String) -> (Vec<Port>, Vec<IO::Port>) {
    io.ports()
        .into_iter()
        .filter_map(|port| {
            let name = name_of(io, &port)?;
            Some((Port { name, id: id(&port) }, port))
        })
        .unzip()
}

impl Backend for MidirBackend {
    fn inputs(&mut self) -> Result<Vec<Port>, String> {
        let mut midi = MidiInput::new(CLIENT).map_err(|e| refused("entrées MIDI inaccessibles", e))?;
        midi.ignore(Ignore::ActiveSense);
        let (described, ports) = listed(&midi, MidiInputPort::id);
        self.inputs = ports;
        Ok(described)
    }

    fn outputs(&mut self) -> Result<Vec<Port>, String> {
        let midi = MidiOutput::new(CLIENT).map_err(|e| refused("sorties MIDI inaccessibles", e))?;
        let (described, ports) = listed(&midi, MidiOutputPort::id);
        self.outputs = ports;
        Ok(described)
    }

    fn open_input(&mut self, index: usize, name: &str, sink: Sink) -> Result<Box<dyn InputPort>, String> {
        let port = self.inputs.get(index).ok_or_else(|| refused("entrée", "absente"))?;
        let mut midi = MidiInput::new(CLIENT).map_err(|e| refused("entrée", e))?;
        midi.ignore(Ignore::ActiveSense);
        if name_of(&midi, port).as_deref() != Some(name) {
            return Err(refused("entrée", "liste des ports changée"));
        }
        let connection = midi.connect(port, "softlight-in", on_bytes, sink).map_err(|e| refused("entrée non ouverte (peut-être prise par un autre logiciel)", e))?;
        Ok(Box::new(OpenInput { _connection: connection }))
    }

    fn open_output(&mut self, index: usize, name: &str) -> Result<Box<dyn OutputPort>, String> {
        let port = self.outputs.get(index).ok_or_else(|| refused("sortie", "absente"))?;
        let midi = MidiOutput::new(CLIENT).map_err(|e| refused("sortie", e))?;
        if name_of(&midi, port).as_deref() != Some(name) {
            return Err(refused("sortie", "liste des ports changée"));
        }
        let connection = midi.connect(port, "softlight-out").map_err(|e| refused("sortie non ouverte (peut-être prise par un autre logiciel)", e))?;
        Ok(Box::new(OpenOutput { connection }))
    }
}

/// midir's callback, on the system's MIDI thread.
fn on_bytes(at_us: u64, bytes: &[u8], sink: &mut Sink) {
    sink(at_us, bytes);
}

struct OpenInput {
    /// Kept open by being kept.
    _connection: MidiInputConnection<Sink>,
}

impl std::fmt::Debug for OpenInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenInput").finish_non_exhaustive()
    }
}

impl InputPort for OpenInput {}

struct OpenOutput {
    connection: MidiOutputConnection,
}

impl std::fmt::Debug for OpenOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenOutput").finish_non_exhaustive()
    }
}

impl OutputPort for OpenOutput {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.connection.send(bytes).map_err(|e| e.to_string())
    }
}
