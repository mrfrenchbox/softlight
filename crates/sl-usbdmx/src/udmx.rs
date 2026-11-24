//! Anyma uDMX, its many copies, and the AVLdiy D512: one vendor control
//! request per update (bmRequestType 0x40, request 2 "SetChannelRange",
//! value = how many slots, index = the first one, counted from 0, data =
//! the slots), from OLA `AnymauDMX.cpp` and the uDMX firmware. The box
//! keeps its own copy of the 512 slots and repeats it on the DMX line, so
//! only what changed is sent: a slow USB link (a full universe takes about
//! 67 ms) then still follows a fader at once. A stalled request is sent
//! once more (`raw_usb::vendor_out`); a request that fails makes the next
//! update send the whole universe.
//!
//! Raw USB (`raw_usb.rs`): WinUSB from Zadig on Windows, nothing on macOS.
//! Its numbers are shared (obdev's 16C0:05DC, Atmel's 03EB:8888): only a
//! device named as a uDMX or a D512 is opened (`raw_usb::find_in`).
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window: an update waits at most `TIMEOUT`, twice after a stall.

use std::ops::Range;
use std::time::{Duration, Instant};

use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::driver::{Driver, UsbError};
use crate::family::Family;
use crate::{BoxId, raw_usb};

/// uDMX "cmd_SetChannelRange".
const SET_CHANNEL_RANGE: u8 = 0x02;
/// OLA and QLC+ give a transfer 500 ms.
const TIMEOUT: Duration = Duration::from_millis(500);
/// Changes are looked for every 25 ms.
const PERIOD: Duration = Duration::from_millis(25);
/// Everything is sent again this often, in case a transfer went astray.
const FULL_EVERY: Duration = Duration::from_secs(2);

/// The smallest run of slots covering every difference, if any.
#[must_use]
pub fn changed_span(before: &[u8; DMX_SLOTS], now: &[u8; DMX_SLOTS]) -> Option<Range<usize>> {
    let first = before.iter().zip(now).position(|(a, b)| a != b)?;
    let last = before.iter().zip(now).rposition(|(a, b)| a != b)?;
    Some(first..last + 1)
}

pub struct Udmx {
    interface: nusb::Interface,
    /// What the box holds, as far as softlight knows (`None`: unknown).
    sent: Option<[u8; DMX_SLOTS]>,
    full_at: Instant,
}

impl std::fmt::Debug for Udmx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Udmx")
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let device = raw_usb::open(id, Family::Udmx)?;
    let interface = raw_usb::claim(&device, 0)?;
    Ok(Box::new(Udmx { interface, sent: None, full_at: Instant::now() }))
}

impl Driver for Udmx {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        let slots = frame.slots();
        let span = match &self.sent {
            Some(before) if self.full_at.elapsed() < FULL_EVERY => changed_span(before, slots),
            _ => {
                self.full_at = Instant::now();
                Some(0..DMX_SLOTS)
            }
        };
        let Some(span) = span else { return Ok(()) };
        // Both fit: at most 512 slots, starting below 512.
        let (count, first) = (u16::try_from(span.len()).unwrap_or(u16::MAX), u16::try_from(span.start).unwrap_or(0));
        match raw_usb::vendor_out(&self.interface, SET_CHANNEL_RANGE, count, first, &slots[span], TIMEOUT) {
            Ok(()) => {
                self.sent = Some(*slots);
                Ok(())
            }
            Err(e) => {
                self.sent = None;
                Err(e)
            }
        }
    }

    fn period(&self) -> Duration {
        PERIOD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_slots_that_changed_are_sent() {
        let before = [0_u8; DMX_SLOTS];
        let mut now = before;
        assert_eq!(changed_span(&before, &now), None, "nothing to send");
        now[9] = 255;
        assert_eq!(changed_span(&before, &now), Some(9..10), "one fader: slot 10 alone");
        now[2] = 1;
        now[300] = 7;
        assert_eq!(changed_span(&before, &now), Some(2..301));
    }
}
