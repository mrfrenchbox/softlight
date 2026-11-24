//! Nodle U1 and R4S, FX5 USB DMX, Digital Enlightenment USB-DMX: HID boxes
//! with the same protocol (OLA `DMXCProjectsNodleU1.cpp`, QLC+ HID plugin,
//! the FX5 library). Reports are 33 bytes, without report id:
//! - set mode: [0x10, mode, 0…]; mode 2 = "PC to DMX out";
//! - DMX block n (0..15): [n, 32 slots] = slots n·32+1 … n·32+32.
//!
//! The box keeps the 512 slots and makes the DMX signal itself, so after a
//! first full write only the blocks that changed are sent.
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window: an update is one HID write per changed block (16 at most),
//! each waiting for the box.

use std::time::{Duration, Instant};

use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::BoxId;
use crate::driver::{Driver, UsbError};
use crate::hid::Hid;

/// Report size, without the report id.
const REPORT: usize = 33;
/// Slots per block.
const BLOCK: usize = 32;
/// Blocks in a universe.
const BLOCKS: usize = DMX_SLOTS / BLOCK;
/// "Set mode" report.
const SET_MODE: u8 = 0x10;
/// Mode 2: what the computer sends goes to the DMX output.
const PC_TO_DMX: u8 = 2;
/// Changes are looked for every 20 ms (the FX5 library: every 10 ms).
const PERIOD: Duration = Duration::from_millis(20);
/// Every block is sent again this often, in case one went astray.
const FULL_EVERY: Duration = Duration::from_secs(2);

/// The blocks that differ between what the box holds and `now` (every
/// block when what it holds is unknown).
pub fn changed_blocks<'a>(before: Option<&'a [u8; DMX_SLOTS]>, now: &'a [u8; DMX_SLOTS]) -> impl Iterator<Item = usize> + 'a {
    (0..BLOCKS).filter(move |b| before.is_none_or(|old| old[b * BLOCK..(b + 1) * BLOCK] != now[b * BLOCK..(b + 1) * BLOCK]))
}

pub struct Nodle {
    hid: Hid,
    sent: Option<[u8; DMX_SLOTS]>,
    full_at: Instant,
    /// Report id 0, then the 33 report bytes.
    report: [u8; REPORT + 1],
}

impl std::fmt::Debug for Nodle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Nodle")
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let hid = Hid::open(id)?;
    let mut report = [0_u8; REPORT + 1];
    report[1] = SET_MODE;
    report[2] = PC_TO_DMX;
    hid.write(&report)?;
    Ok(Box::new(Nodle { hid, sent: None, full_at: Instant::now(), report: [0; REPORT + 1] }))
}

impl Driver for Nodle {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        let slots = frame.slots();
        if self.full_at.elapsed() >= FULL_EVERY {
            self.sent = None;
        }
        let full = self.sent.is_none();
        let mut failed = None;
        for block in changed_blocks(self.sent.as_ref(), slots) {
            self.report[1] = u8::try_from(block).unwrap_or(0);
            self.report[2..].copy_from_slice(&slots[block * BLOCK..(block + 1) * BLOCK]);
            if let Err(e) = self.hid.write(&self.report) {
                failed = Some(e);
                break;
            }
        }
        if let Some(e) = failed {
            self.sent = None;
            return Err(e);
        }
        if full {
            self.full_at = Instant::now();
        }
        self.sent = Some(*slots);
        Ok(())
    }

    fn period(&self) -> Duration {
        PERIOD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_write_sends_every_block_then_only_changes() {
        let mut now = [0_u8; DMX_SLOTS];
        assert_eq!(changed_blocks(None, &now).count(), 16);
        let before = now;
        now[0] = 255; // block 0
        now[511] = 1; // block 15
        assert_eq!(changed_blocks(Some(&before), &now).collect::<Vec<_>>(), vec![0, 15]);
        assert_eq!(changed_blocks(Some(&now), &now).count(), 0);
    }
}
