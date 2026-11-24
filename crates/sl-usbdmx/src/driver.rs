//! What every USB DMX driver offers the engine, and why a box can fail.
//!
//! The engine (`sl-engine`, `usb_output.rs`) runs one thread per box and
//! calls [`Driver::send`] for each output at the pace [`Driver::period`]
//! asks for (after [`Driver::begin_frame`]), then [`Driver::finish`] once
//! when it lets the box go. A driver builds each
//! message into buffers made once (no allocation per frame; the one
//! exception is inside nusb, which copies each control request of a uDMX),
//! and reports trouble as a [`UsbError`] instead of panicking: the engine
//! then closes the box and opens it again a moment later, which is how an
//! unplugged box resumes by itself when it is plugged back. Every call is
//! made on that box's thread, never from the window, so a driver may wait
//! for its box (each module says how long).

use std::time::Duration;

use sl_dmx::DmxFrame;

/// Why a box cannot be opened or written to. The texts are shown to the
/// user as they are (French), next to the box's name, so they say what
/// happened and what to do without naming the box again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsbError {
    /// Not plugged in, or not found under its serial number.
    Absent,
    /// Plugged in, but the system gives softlight no access: a driver to
    /// install, or another program holding the box. The text says which.
    NoAccess(String),
    /// Opening the box, listing the devices, or talking to the box failed:
    /// the text says which, as a whole phrase ("ne répond plus : …",
    /// "COM5 ne s'ouvre pas : …", "liste des ports série impossible : …").
    Io(String),
    /// Recognised, but softlight does not drive it (licence lock, protocol
    /// not known yet). Never retried as if it could work.
    Unsupported(String),
}

impl std::fmt::Display for UsbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Absent => write!(f, "débranché"),
            Self::NoAccess(why) => write!(f, "accès refusé : {why}"),
            Self::Io(why) => write!(f, "{why}"),
            Self::Unsupported(why) => write!(f, "non pris en charge : {why}"),
        }
    }
}

impl std::error::Error for UsbError {}

impl From<std::io::Error> for UsbError {
    /// A read or write on an open box that failed.
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => Self::Absent,
            std::io::ErrorKind::PermissionDenied => Self::NoAccess(format!("{e} (un autre logiciel l'utilise peut-être)")),
            _ => Self::Io(format!("ne répond plus : {e}")),
        }
    }
}

/// An opened box, ready to send.
pub trait Driver: Send + std::fmt::Debug {
    /// Sends `frame` (channels 1..=512) to output `port` of the box (0: the
    /// first). Called up to 44 times a second: builds its message in the
    /// driver's own buffers, without allocating (see the module doc for the
    /// uDMX's exception).
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError>;

    /// How often the box wants a frame. Boxes that repeat the last frame by
    /// themselves still get one at this pace, so a change shows at once.
    fn period(&self) -> Duration;

    /// How many DMX outputs the box drives.
    fn ports(&self) -> u8 {
        1
    }

    /// Called before each frame's [`Driver::send`]s with the outputs that
    /// frame writes (bit n: output n), for a box whose messages depend on
    /// how many universes it carries (the ultraDMX Pro switches from one
    /// universe on every output to one per output before its first write).
    fn begin_frame(&mut self, outputs: u8) {
        let _ = outputs;
    }

    /// Called once before the box's thread ends, after the last frame (the
    /// light-cut one), on a stop request. A box that applies a frame only
    /// when the next one begins (Velleman) is given that beginning here.
    fn finish(&mut self) -> Result<(), UsbError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_name_what_happened_without_naming_the_box_again() {
        assert_eq!(UsbError::Absent.to_string(), "débranché");
        assert_eq!(UsbError::Io("COM5 ne s'ouvre pas : accès refusé".to_owned()).to_string(), "COM5 ne s'ouvre pas : accès refusé", "an opening that failed is not a box that stopped answering");
        let write = UsbError::from(std::io::Error::new(std::io::ErrorKind::TimedOut, "délai dépassé"));
        assert_eq!(write.to_string(), "ne répond plus : délai dépassé");
    }
}
