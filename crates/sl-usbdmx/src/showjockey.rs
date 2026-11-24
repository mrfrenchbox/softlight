//! ShowJockey SJ-DMX-U1 ("USB TO DMX512"): bulk OUT packets, from OLA
//! `ShowJockeyDMXU1.cpp` and the SJ-DMX library. Each packet starts with
//! the index of its first slot (counted from 0, low byte first), followed
//! by as many slots as the endpoint's packet size leaves (62 with 64-byte
//! packets). The endpoint is read from the device, as OLA does. Whether the
//! box repeats the last frame is not documented: frames are streamed.
//!
//! Raw USB (`raw_usb.rs`): WinUSB from Zadig on Windows, nothing on macOS.
//! Its numbers are STMicroelectronics' (0483:57FE): only a device named as
//! a ShowJockey is opened (`raw_usb::find_in`).
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window: a frame is 9 transfers of at most `TIMEOUT` each.

use std::time::Duration;

use sl_dmx::DmxFrame;

use crate::driver::{Driver, UsbError};
use crate::family::Family;
use crate::raw_usb::OutPipe;
use crate::{BoxId, raw_usb};

const TIMEOUT: Duration = Duration::from_millis(250);
const PERIOD: Duration = Duration::from_millis(25);

/// The packets of one frame for an endpoint of `packet_size` bytes, each
/// written to `send` (one buffer, reused).
pub fn packets(frame: &DmxFrame, packet_size: usize, buffer: &mut Vec<u8>, mut send: impl FnMut(&[u8]) -> Result<(), UsbError>) -> Result<(), UsbError> {
    let per_packet = packet_size.saturating_sub(2).max(1);
    for (n, chunk) in frame.slots().chunks(per_packet).enumerate() {
        let first = u16::try_from(n * per_packet).unwrap_or(u16::MAX);
        buffer.clear();
        buffer.extend_from_slice(&first.to_le_bytes());
        buffer.extend_from_slice(chunk);
        send(buffer)?;
    }
    Ok(())
}

pub struct ShowJockey {
    pipe: OutPipe,
    _interface: nusb::Interface,
    packet_size: usize,
    buffer: Vec<u8>,
}

impl std::fmt::Debug for ShowJockey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShowJockey").field("packet_size", &self.packet_size).finish_non_exhaustive()
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let device = raw_usb::open(id, Family::ShowJockey)?;
    let (number, address, packet_size) = raw_usb::bulk_out(&device).ok_or_else(|| UsbError::Io("ne s'ouvre pas : aucune sortie USB".to_owned()))?;
    let interface = raw_usb::claim(&device, number)?;
    let largest = packet_size.max(2);
    let pipe = OutPipe::bulk(&interface, address, largest)?;
    Ok(Box::new(ShowJockey { pipe, _interface: interface, packet_size, buffer: Vec::with_capacity(largest) }))
}

impl Driver for ShowJockey {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        let pipe = &mut self.pipe;
        packets(frame, self.packet_size, &mut self.buffer, |packet| pipe.send(packet, TIMEOUT))
    }

    fn period(&self) -> Duration {
        PERIOD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_cut_into_packets_that_say_where_they_start() {
        let frame = DmxFrame::from_leading_slots(&[255, 128, 0]).unwrap();
        let mut sent = Vec::new();
        packets(&frame, 64, &mut Vec::new(), |p| {
            sent.push(p.to_vec());
            Ok(())
        })
        .unwrap();
        assert_eq!(sent.len(), 9);
        assert_eq!(sent[0][..5], [0x00, 0x00, 0xFF, 0x80, 0x00]);
        assert_eq!(sent[0].len(), 64);
        assert_eq!(sent[1][..2], [0x3E, 0x00], "slot 63 is index 62");
        assert_eq!(sent[8][..2], [0xF0, 0x01], "the last packet starts at index 496");
        assert_eq!(sent[8].len(), 2 + 16);
    }
}
