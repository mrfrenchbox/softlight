//! DMX4ALL boxes (NanoDMX USB and USB-DMX STAGE-PROFI MK3 on a USB CDC
//! port, STAGE-PROFI MK2 on an FTDI chip): a command protocol on a serial
//! port, from DMX4ALL's public command list, OLA `StageProfiWidget.cpp` and
//! QLC+ `nanodmx.cpp`. The box keeps the 512 slots and makes the DMX signal
//! itself; the computer writes the slots that changed:
//! - block write: `0xFF, first slot (from 0) low, high, count, slots…`,
//!   answered by 'G'. At most 255 slots, and never across a 256-slot page
//!   ("don't write data to different universes in one command"; the high
//!   byte is the page): a page's last slot cannot be reached by a block;
//! - fast write: `0xE2, slot low byte, value` for slots 1-256 and
//!   `0xE3, …` for 257-512, used for those last slots (no answer listed).
//!
//! Opening asks "C?" and waits for 'G' (OLA waits up to 1 s): the NanoDMX's
//! USB numbers are also those of an Atmel sample board. The whole universe
//! is written once after that, since what the box holds at power-up is
//! not documented. Reads wait in short steps until their deadline, writes
//! get the usual `serial::WRITE_TIMEOUT` (serialport sets both with one
//! call, so each wait for 'G' sets the short step and puts it back).
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window: opening waits up to 1 s for the box's answer, an update up
//! to 100 ms per block for its 'G'.

use std::io::Write as _;
use std::ops::Range;
use std::time::{Duration, Instant};

use serialport::SerialPort;
use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::driver::{Driver, UsbError};
use crate::family::Family;
use crate::{BoxId, serial};

/// DMX4ALL's documented line: 38400 baud, 8N1.
const LINE: serial::Line = serial::Line { baud: 38_400, two_stop_bits: false };
/// The box's answer to a command it accepted.
const OK: u8 = b'G';
/// "Write DMX-OUT block".
const WRITE_BLOCK: u8 = 0xFF;
/// "Fast mode" writes of one slot, for slots 1-256 and 257-512.
const FAST_LOW: u8 = 0xE2;
const FAST_HIGH: u8 = 0xE3;
/// Slots in a page (the block command's high byte).
const PAGE: usize = 256;
const HELLO_WITHIN: Duration = Duration::from_secs(1);
const ANSWER_WITHIN: Duration = Duration::from_millis(100);
/// One read while waiting for 'G': its deadline is kept within a step.
const READ_STEP: Duration = Duration::from_millis(20);
const PERIOD: Duration = Duration::from_millis(25);
const FULL_EVERY: Duration = Duration::from_secs(2);

/// One command of an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Block write of these slots (indices from 0), inside one page.
    Block(Range<usize>),
    /// Fast write of one slot: the last of its page.
    Fast(usize),
}

/// The commands writing the slots `span` (indices from 0), into `out`
/// (emptied first, reused from update to update).
pub fn plan(span: Range<usize>, out: &mut Vec<Command>) {
    out.clear();
    let mut start = span.start;
    while start < span.end.min(DMX_SLOTS) {
        let page_end = (start / PAGE + 1) * PAGE;
        let end = span.end.min(page_end);
        // A block may not reach a page's last slot (it would end on the next page).
        let block_end = end.min(page_end - 1);
        if start < block_end {
            out.push(Command::Block(start..block_end));
        }
        if end == page_end {
            out.push(Command::Fast(page_end - 1));
        }
        start = end;
    }
}

/// The bytes of one command, written into `out` (emptied first).
pub fn bytes(command: &Command, slots: &[u8; DMX_SLOTS], out: &mut Vec<u8>) {
    out.clear();
    match command {
        Command::Block(range) => {
            let [low, high] = u16::try_from(range.start).unwrap_or(0).to_le_bytes();
            out.extend_from_slice(&[WRITE_BLOCK, low, high, u8::try_from(range.len()).unwrap_or(u8::MAX)]);
            out.extend_from_slice(&slots[range.clone()]);
        }
        Command::Fast(slot) => {
            let code = if *slot < PAGE { FAST_LOW } else { FAST_HIGH };
            out.extend_from_slice(&[code, u8::try_from(slot % PAGE).unwrap_or(u8::MAX), slots[*slot]]);
        }
    }
}

pub struct Dmx4All {
    port: Box<dyn SerialPort>,
    sent: Option<[u8; DMX_SLOTS]>,
    full_at: Instant,
    commands: Vec<Command>,
    buffer: Vec<u8>,
}

impl std::fmt::Debug for Dmx4All {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Dmx4All")
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let path = serial::find(id, Family::Dmx4All)?.port(id)?;
    let mut port = serial::open(&path, LINE)?;
    port.write_all(b"C?").map_err(UsbError::from)?;
    if !answered(port.as_mut(), HELLO_WITHIN)? {
        return Err(UsbError::Io(format!("{path} ne répond pas comme un DMX4ALL (pas de réponse à « C? »)")));
    }
    Ok(Box::new(Dmx4All { port, sent: None, full_at: Instant::now(), commands: Vec::with_capacity(4), buffer: Vec::with_capacity(4 + PAGE) }))
}

/// Waits for the box's 'G', reading in short steps until `within` has
/// passed, then gives writes their usual time limit back.
fn answered(port: &mut dyn SerialPort, within: Duration) -> Result<bool, UsbError> {
    let timeout = |e: serialport::Error| UsbError::Io(format!("ne répond plus : {e}"));
    port.set_timeout(READ_STEP).map_err(timeout)?;
    let until = Instant::now() + within;
    let mut byte = [0_u8; 1];
    let mut ok = false;
    while !ok && Instant::now() < until {
        match port.read(&mut byte) {
            Ok(1) => ok = byte[0] == OK,
            Ok(_) => {}
            // A read that times out is the normal wait; any other error
            // (the box unplugged) ends it at once instead of spinning.
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break,
        }
    }
    port.set_timeout(serial::WRITE_TIMEOUT).map_err(timeout)?;
    Ok(ok)
}

impl Dmx4All {
    /// Writes `span` of `slots`: blocks wait for their 'G'; fast writes
    /// have no answer listed, so any 'G' they bring is cleared before the
    /// next block.
    fn write(&mut self, span: Range<usize>, slots: &[u8; DMX_SLOTS]) -> Result<(), UsbError> {
        plan(span, &mut self.commands);
        for command in &self.commands {
            bytes(command, slots, &mut self.buffer);
            if matches!(command, Command::Block(_)) {
                self.port.clear(serialport::ClearBuffer::Input).map_err(|e| UsbError::Io(format!("ne répond plus : {e}")))?;
            }
            self.port.write_all(&self.buffer).map_err(UsbError::from)?;
            if matches!(command, Command::Block(_)) && !answered(self.port.as_mut(), ANSWER_WITHIN)? {
                return Err(UsbError::Io("ne répond plus : envoi non confirmé".to_owned()));
            }
        }
        Ok(())
    }
}

impl Driver for Dmx4All {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        let slots = frame.slots();
        let span = match &self.sent {
            Some(before) if self.full_at.elapsed() < FULL_EVERY => crate::udmx::changed_span(before, slots),
            _ => {
                self.full_at = Instant::now();
                Some(0..DMX_SLOTS)
            }
        };
        let Some(span) = span else { return Ok(()) };
        match self.write(span, slots) {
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

    fn planned(span: Range<usize>) -> Vec<Command> {
        let mut out = Vec::new();
        plan(span, &mut out);
        out
    }

    #[test]
    fn a_block_command_matches_the_makers_example() {
        // Channels 10 to 15 = 100, 120, 140, 150, 255, 10.
        let mut slots = [0_u8; DMX_SLOTS];
        slots[9..15].copy_from_slice(&[100, 120, 140, 150, 255, 10]);
        let mut out = Vec::new();
        bytes(&Command::Block(9..15), &slots, &mut out);
        assert_eq!(out, [0xFF, 0x09, 0x00, 0x06, 0x64, 0x78, 0x8C, 0x96, 0xFF, 0x0A]);
    }

    #[test]
    fn a_universe_never_crosses_a_page_in_one_block() {
        assert_eq!(planned(0..DMX_SLOTS), vec![Command::Block(0..255), Command::Fast(255), Command::Block(256..511), Command::Fast(511)]);
        assert_eq!(planned(9..15), vec![Command::Block(9..15)]);
        assert_eq!(planned(250..260), vec![Command::Block(250..255), Command::Fast(255), Command::Block(256..260)]);
        assert_eq!(planned(255..256), vec![Command::Fast(255)]);
    }

    #[test]
    fn fast_writes_use_the_page_of_the_slot() {
        let mut slots = [0_u8; DMX_SLOTS];
        slots[255] = 7;
        slots[511] = 9;
        let mut out = Vec::new();
        bytes(&Command::Fast(255), &slots, &mut out);
        assert_eq!(out, [0xE2, 0xFF, 7], "channel 256");
        bytes(&Command::Fast(511), &slots, &mut out);
        assert_eq!(out, [0xE3, 0xFF, 9], "channel 512");
    }
}
