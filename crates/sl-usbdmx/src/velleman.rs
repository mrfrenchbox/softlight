//! Velleman K8062 and VM116 (the same board, built): a low-speed HID box
//! taking 8-byte packets, about one every 10 ms, from OLA
//! `VellemanK8062.cpp` and k8062forlinux. The computer must keep streaming
//! frames (no source says the box repeats one by itself). Runs of zero
//! slots are skipped, so a mostly dark universe takes a few packets.
//!
//! Packet types (first byte):
//! - 0x04 start of frame: [4, zeros + 1, 6 slots]. The count includes the
//!   start code, which the box sends itself (always 0).
//! - 0x05 skip then data: [5, zeros, 6 slots].
//! - 0x02 data: [2, 7 slots].
//! - 0x03 one slot: [3, slot, 0…], for the end of the universe.
//!
//! A zero run is at most 100 slots and must leave 6 slots after it.
//!
//! The box applies a frame only when the next frame's start packet arrives
//! (OLA `VellemanK8062.cpp`: "The widget only actually sends a frame once
//! the next frame begins"), so the last frame, the light-cut one, is
//! followed by its own start packet again when the box is let go
//! ([`Driver::finish`]).
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window. A frame is one write per packet, each waiting for the box
//! (about 10 ms): a full universe of 75 packets takes about 0.75 s.

use std::time::Duration;

use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::BoxId;
use crate::driver::{Driver, UsbError};
use crate::hid::Hid;

/// Bytes in one packet.
pub const PACKET: usize = 8;
/// Longest zero run in one packet (OLA, k8062forlinux).
const MAX_ZEROS: usize = 100;
/// Slots after a zero run in START and SKIP packets.
const AFTER_ZEROS: usize = 6;
/// The box takes a packet about every 10 ms: frames follow each other.
const PERIOD: Duration = Duration::from_millis(5);

const START: u8 = 0x04;
const SKIP: u8 = 0x05;
const DATA: u8 = 0x02;
const SINGLE: u8 = 0x03;

/// Zero slots from `at`, as many as one packet may skip there.
fn zeros_at(slots: &[u8; DMX_SLOTS], at: usize) -> usize {
    let run = slots[at..].iter().take_while(|v| **v == 0).count();
    run.min(MAX_ZEROS).min(DMX_SLOTS - at - AFTER_ZEROS)
}

/// One packet: its type, the count byte when `count` is given (start and
/// skip packets), then as many of `slots` as fit.
fn packet(kind: u8, count: Option<u8>, slots: &[u8]) -> [u8; PACKET] {
    let mut p = [0_u8; PACKET];
    p[0] = kind;
    let body = match count {
        Some(n) => {
            p[1] = n;
            &mut p[2..]
        }
        None => &mut p[1..],
    };
    let n = body.len().min(slots.len());
    body[..n].copy_from_slice(&slots[..n]);
    p
}

/// The packets of one frame, written into `out` (emptied first; reused
/// from frame to frame, so no allocation once it has grown).
pub fn packets(frame: &DmxFrame, out: &mut Vec<[u8; PACKET]>) {
    out.clear();
    let slots = frame.slots();
    let zeros = zeros_at(slots, 0);
    let count = |n: usize| u8::try_from(n).unwrap_or(u8::MAX);
    out.push(packet(START, Some(count(zeros + 1)), &slots[zeros..zeros + AFTER_ZEROS]));
    let mut at = zeros + AFTER_ZEROS;
    while at < DMX_SLOTS {
        let left = DMX_SLOTS - at;
        if left > AFTER_ZEROS {
            let zeros = zeros_at(slots, at);
            if zeros > 0 {
                out.push(packet(SKIP, Some(count(zeros)), &slots[at + zeros..at + zeros + AFTER_ZEROS]));
                at += zeros + AFTER_ZEROS;
            } else {
                out.push(packet(DATA, None, &slots[at..at + 7]));
                at += 7;
            }
        } else {
            out.push(packet(SINGLE, None, &slots[at..=at]));
            at += 1;
        }
    }
}

/// The packet that makes the box apply the last frame sent (`sent`: that
/// frame's packets): its own start packet again. It also begins a frame
/// the box never applies, the same look, so nothing changes after it.
/// `None` before any frame.
#[must_use]
pub fn closing_packet(sent: &[[u8; PACKET]]) -> Option<[u8; PACKET]> {
    sent.first().copied()
}

pub struct Velleman {
    hid: Hid,
    packets: Vec<[u8; PACKET]>,
    report: [u8; PACKET + 1],
}

impl std::fmt::Debug for Velleman {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Velleman")
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    Ok(Box::new(Velleman { hid: Hid::open(id)?, packets: Vec::with_capacity(80), report: [0; PACKET + 1] }))
}

impl Driver for Velleman {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        packets(frame, &mut self.packets);
        for p in &self.packets {
            // Report id 0, then the packet.
            self.report[1..].copy_from_slice(p);
            self.hid.write(&self.report)?;
        }
        Ok(())
    }

    fn period(&self) -> Duration {
        PERIOD
    }

    fn finish(&mut self) -> Result<(), UsbError> {
        let Some(start) = closing_packet(&self.packets) else { return Ok(()) };
        self.report[1..].copy_from_slice(&start);
        self.hid.write(&self.report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_frame_is_applied_by_its_own_start_packet_sent_again() {
        let mut sent = Vec::new();
        assert_eq!(closing_packet(&sent), None, "no frame sent: nothing to apply");
        let dark = DmxFrame::from_leading_slots(&[0, 0, 0, 90]).unwrap(); // light cut, a pan kept
        packets(&dark, &mut sent);
        assert_eq!(closing_packet(&sent), Some([0x04, 0x04, 90, 0, 0, 0, 0, 0]), "3 zeros plus the start code, then the slots");
    }

    #[test]
    fn a_mostly_dark_universe_takes_six_packets() {
        // Slots 1..3 = 255, 128, 0, the rest 0 (worked example from OLA).
        let frame = DmxFrame::from_leading_slots(&[255, 128, 0]).unwrap();
        let mut out = Vec::new();
        packets(&frame, &mut out);
        assert_eq!(
            out,
            vec![
                [0x04, 0x01, 0xFF, 0x80, 0, 0, 0, 0],
                [0x05, 0x64, 0, 0, 0, 0, 0, 0],
                [0x05, 0x64, 0, 0, 0, 0, 0, 0],
                [0x05, 0x64, 0, 0, 0, 0, 0, 0],
                [0x05, 0x64, 0, 0, 0, 0, 0, 0],
                [0x05, 0x4C, 0, 0, 0, 0, 0, 0],
            ]
        );
    }

    #[test]
    fn a_full_universe_ends_with_single_slots() {
        let frame = DmxFrame::from_leading_slots(&[7; DMX_SLOTS]).unwrap();
        let mut out = Vec::new();
        packets(&frame, &mut out);
        assert_eq!(out.len(), 75, "1 start, 72 data, 2 single");
        assert_eq!(out[0], [0x04, 0x01, 7, 7, 7, 7, 7, 7]);
        assert_eq!(out[1], [0x02, 7, 7, 7, 7, 7, 7, 7]);
        assert_eq!(out[74], [0x03, 7, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn leading_zeros_are_counted_with_the_start_code() {
        let mut slots = [0_u8; DMX_SLOTS];
        slots[10] = 50; // slot 11
        let frame = DmxFrame::from_leading_slots(&slots).unwrap();
        let mut out = Vec::new();
        packets(&frame, &mut out);
        assert_eq!(out[0], [0x04, 11, 50, 0, 0, 0, 0, 0], "10 zeros, plus the start code");
    }
}
