//! Sunlite USBDMX2 and SIUDI-DMX OUT: the old Sunlite / Digital Art System
//! boxes, with maker number 0x0962 (Nicolaudie's later boxes use 0x6244
//! and a licence check: `family.rs`). Output only.
//!
//! Protocol (OLA `plugins/usbdmx/Sunlite.cpp`, read on 26 November 2026):
//! one bulk transfer of a fixed 832-byte packet to endpoint 1 OUT per
//! update, the whole universe every time. The packet is 26 chunks of 32
//! bytes. Each chunk carries 20 channels (the last one 12) in groups of 4,
//! between fixed bytes: 0x80 and the chunk's first channel / 2; before
//! each group a marker, 0x84, or 0x04 before the chunk's last group; after
//! each group the next group's first channel / 2 (0x00 after the last
//! group of a full chunk). OLA gives a transfer 50 ms ("50ms is ok") and
//! sends one packet per DMX update it gets; softlight streams it at the
//! usual 40 updates a second, as the later SIUDI boxes require (they fall
//! back to an error state after about 400 ms without traffic, OLA pull
//! request 1887).
//!
//! The USBDMX2 shows itself as 0962:2000 until its software loads its
//! firmware, then as 0962:2001. softlight cannot load that firmware: a box
//! still at 0x2000 is listed with that note and never opened. The
//! SIUDI-DMX OUT (0962:1000, bcdDevice 0x0260, no serial number) is driven
//! with the same packets: same family and the same 32-byte packet size on
//! its endpoint 0x01. Its protocol is not published; the packets were a
//! guess until 26 November 2026, when a real box drove a Varytec Hero Spot
//! 90 and two Eurolite pixel tubes with them (no firmware to load, about
//! 26 ms per universe). `sl-test usb-sonde` describes it without sending
//! anything.
//!
//! Raw USB (`raw_usb.rs`): WinUSB from Zadig on Windows, nothing on macOS.
//! Called on the box's own thread (sl-engine `usb_output.rs`), every 25 ms,
//! never from the window: an update is one transfer of at most `TIMEOUT`
//! (twice that when the box stalled it once).

use std::time::Duration;

use nusb::MaybeFuture;
use nusb::descriptors::TransferType;
use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::driver::{Driver, UsbError};
use crate::family::Family;
use crate::raw_usb::OutPipe;
use crate::{BoxId, raw_usb};

/// The maker number of these boxes (Digital Art System, Sunlite).
pub const VENDOR: u16 = 0x0962;
/// SIUDI-DMX OUT: driven with the USBDMX2 packets (tried on a real box).
pub const SIUDI_DMX_OUT: u16 = 0x1000;
/// USBDMX2 before its firmware is loaded.
pub const USBDMX2_EMPTY: u16 = 0x2000;
/// USBDMX2 with its firmware loaded.
pub const USBDMX2: u16 = 0x2001;

/// One update: 26 chunks of 32 bytes (OLA `SUNLITE_PACKET_SIZE`).
pub const PACKET_SIZE: usize = 0x340;
const CHUNK_SIZE: usize = 32;
const CHANNELS_PER_CHUNK: usize = 20;
const CHANNELS_PER_GROUP: usize = 4;
/// A group's 4 channels and the 2 bytes before the next group.
const GROUP_STRIDE: usize = 6;
/// Where a chunk's first channel sits (after 0x80, address, marker).
const FIRST_CHANNEL_OFFSET: usize = 3;
/// OLA's endpoint 1, as an OUT address.
const PREFERRED_ENDPOINT: u8 = 0x01;
/// The direction bit of an endpoint address (set: IN, towards the computer).
const IN_BIT: u8 = 0x80;
/// OLA gives a transfer 50 ms; doubled as margin for a busy bus, since a
/// transfer that runs out closes the box until it is opened again.
const TIMEOUT: Duration = Duration::from_millis(100);
/// The usual pace of USB boxes in softlight (40 updates a second).
const PERIOD: Duration = Duration::from_millis(25);

/// Why a USBDMX2 still at 0x2000 is not driven, shown as it is.
pub const NO_FIRMWARE: &str = "ce boîtier attend son micrologiciel, que son logiciel d'origine lui envoie à chaque branchement : softlight ne sait pas encore le charger";

/// The packet's fixed bytes (OLA `InitPacket`), every channel at 0.
pub const HEADER: [u8; PACKET_SIZE] = header();

/// OLA's `InitPacket`, chunk by chunk. `half` is the chunk's first
/// channel / 2 (0, 10… 250), counted beside `start` so no cast is needed;
/// the last chunk stops after its third group, before `half + 6` would
/// pass 255.
const fn header() -> [u8; PACKET_SIZE] {
    let mut packet = [0; PACKET_SIZE];
    let mut start = 0;
    let mut half: u8 = 0;
    while start < PACKET_SIZE {
        packet[start] = 0x80;
        packet[start + 1] = half;
        packet[start + 2] = 0x84;
        packet[start + 7] = half + 2;
        packet[start + 8] = 0x84;
        packet[start + 13] = half + 4;
        if start + CHUNK_SIZE < PACKET_SIZE {
            packet[start + 14] = 0x84;
            packet[start + 19] = half + 6;
            packet[start + 20] = 0x84;
            packet[start + 25] = half + 8;
            packet[start + 26] = 0x04;
            packet[start + 31] = 0x00;
        } else {
            // The last chunk is short (channels 500 to 511).
            packet[start + 14] = 0x04;
        }
        start += CHUNK_SIZE;
        half = half.wrapping_add(10);
    }
    packet
}

/// Where channel `channel` (counted from 0) goes in the packet (OLA
/// `UpdatePacket`): channel 0 at byte 3, 19 at 30, 20 at 35, 511 at 818.
#[must_use]
pub const fn channel_index(channel: usize) -> usize {
    let chunk = channel / CHANNELS_PER_CHUNK;
    let group = (channel / CHANNELS_PER_GROUP) % (CHANNELS_PER_CHUNK / CHANNELS_PER_GROUP);
    chunk * CHUNK_SIZE + group * GROUP_STRIDE + FIRST_CHANNEL_OFFSET + channel % CHANNELS_PER_GROUP
}

/// Writes the 512 channels of `slots` into `packet`, leaving its fixed
/// bytes as they are. No allocation.
pub fn fill(packet: &mut [u8; PACKET_SIZE], slots: &[u8; DMX_SLOTS]) {
    for (channel, level) in slots.iter().enumerate() {
        // Always inside the packet (channel 511 is byte 818, tested).
        if let Some(byte) = packet.get_mut(channel_index(channel)) {
            *byte = *level;
        }
    }
}

/// Whether box `id` is a USBDMX2 still waiting for its firmware.
#[must_use]
pub fn needs_firmware(id: &BoxId) -> bool {
    (id.vendor, id.product) == (VENDOR, USBDMX2_EMPTY)
}

/// One endpoint as the device describes it, flattened so the choice of
/// endpoint is tested without a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointSpot {
    pub interface: u8,
    pub alt_setting: u8,
    pub address: u8,
    pub transfer: TransferType,
    pub max_packet: usize,
}

/// The endpoint to send on: a bulk OUT endpoint that takes data (packet
/// size above 0), address 0x01 if there is one, else the first.
#[must_use]
pub fn pick_out_endpoint(endpoints: &[EndpointSpot]) -> Option<EndpointSpot> {
    let usable = || endpoints.iter().filter(|e| e.transfer == TransferType::Bulk && e.address & IN_BIT == 0 && e.max_packet > 0);
    usable().find(|e| e.address == PREFERRED_ENDPOINT).or_else(|| usable().next()).copied()
}

/// Every endpoint of the device's active configuration, every alternate
/// setting included (read once, at open).
fn endpoints(device: &nusb::Device) -> Vec<EndpointSpot> {
    let Ok(config) = device.active_configuration() else { return Vec::new() };
    config
        .interface_alt_settings()
        .flat_map(|setting| {
            let (interface, alt_setting) = (setting.interface_number(), setting.alternate_setting());
            setting.endpoints().map(move |e| EndpointSpot { interface, alt_setting, address: e.address(), transfer: e.transfer_type(), max_packet: e.max_packet_size() }).collect::<Vec<_>>()
        })
        .collect()
}

pub struct Sunlite {
    pipe: OutPipe,
    _interface: nusb::Interface,
    /// The packet, fixed bytes written once, channels at each update.
    packet: [u8; PACKET_SIZE],
}

impl std::fmt::Debug for Sunlite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sunlite")
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    if needs_firmware(id) {
        return Err(UsbError::Unsupported(NO_FIRMWARE.to_owned()));
    }
    let device = raw_usb::open(id, Family::Sunlite)?;
    let spot = pick_out_endpoint(&endpoints(&device)).ok_or_else(|| UsbError::Unsupported("il n'a pas de sortie USB « bulk » : il ne parle pas ce protocole".to_owned()))?;
    let interface = raw_usb::claim(&device, spot.interface)?;
    if interface.get_alt_setting() != spot.alt_setting {
        interface.set_alt_setting(spot.alt_setting).wait().map_err(|e| UsbError::Io(format!("ne s'ouvre pas : réglage USB {} refusé ({e})", spot.alt_setting)))?;
    }
    let pipe = OutPipe::bulk(&interface, spot.address, PACKET_SIZE)?;
    Ok(Box::new(Sunlite { pipe, _interface: interface, packet: HEADER }))
}

impl Driver for Sunlite {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        if port != 0 {
            return Ok(());
        }
        fill(&mut self.packet, frame.slots());
        self.pipe.send(&self.packet, TIMEOUT)
    }

    fn period(&self) -> Duration {
        PERIOD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Offsets of the fixed bytes in a full chunk and in the last one.
    const FULL_CHUNK_FIXED: [usize; 12] = [0, 1, 2, 7, 8, 13, 14, 19, 20, 25, 26, 31];
    const LAST_CHUNK_FIXED: [usize; 7] = [0, 1, 2, 7, 8, 13, 14];
    const CHUNKS: usize = 26;

    /// Channel k at level k + 1 (wrapping), so every byte says which
    /// channel it holds.
    fn numbered_slots() -> [u8; DMX_SLOTS] {
        std::array::from_fn(|k| u8::try_from((k + 1) % 256).unwrap())
    }

    fn filled() -> [u8; PACKET_SIZE] {
        let mut packet = HEADER;
        fill(&mut packet, &numbered_slots());
        packet
    }

    #[test]
    fn the_first_chunk_is_byte_exact() {
        let packet = filled();
        #[rustfmt::skip]
        let expected: [u8; 32] = [
            0x80, 0x00,
            0x84, 1, 2, 3, 4, 0x02,
            0x84, 5, 6, 7, 8, 0x04,
            0x84, 9, 10, 11, 12, 0x06,
            0x84, 13, 14, 15, 16, 0x08,
            0x04, 17, 18, 19, 20, 0x00,
        ];
        assert_eq!(packet[..32], expected);
    }

    #[test]
    fn the_last_chunk_is_short_and_byte_exact() {
        let packet = filled();
        // Channels 500 to 511 (0-based) at levels 501 to 512, wrapped.
        let level = |k: usize| u8::try_from((k + 1) % 256).unwrap();
        #[rustfmt::skip]
        let expected: [u8; 32] = [
            0x80, 250,
            0x84, level(500), level(501), level(502), level(503), 252,
            0x84, level(504), level(505), level(506), level(507), 254,
            0x04, level(508), level(509), level(510), level(511),
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(packet[800..], expected);
    }

    #[test]
    fn every_chunk_has_its_fixed_bytes() {
        for chunk in 0..CHUNKS - 1 {
            let i = chunk * CHUNK_SIZE;
            let half = u8::try_from(chunk * 10).unwrap();
            let fixed: Vec<u8> = FULL_CHUNK_FIXED.iter().map(|&o| HEADER[i + o]).collect();
            assert_eq!(fixed, [0x80, half, 0x84, half + 2, 0x84, half + 4, 0x84, half + 6, 0x84, half + 8, 0x04, 0x00], "chunk {chunk}");
        }
        let fixed: Vec<u8> = LAST_CHUNK_FIXED.iter().map(|&o| HEADER[800 + o]).collect();
        assert_eq!(fixed, [0x80, 250, 0x84, 252, 0x84, 254, 0x04]);
        assert!(HEADER[819..].iter().all(|&b| b == 0), "nothing after channel 511");
    }

    #[test]
    fn channels_go_where_ola_puts_them() {
        assert_eq!(channel_index(0), 3);
        assert_eq!(channel_index(3), 6);
        assert_eq!(channel_index(4), 9);
        assert_eq!(channel_index(19), 30);
        assert_eq!(channel_index(20), 35);
        assert_eq!(channel_index(500), 803);
        assert_eq!(channel_index(511), 818);
    }

    #[test]
    fn every_channel_has_its_own_byte_and_never_a_fixed_one() {
        let fixed = |index: usize| {
            let (chunk, offset) = (index / CHUNK_SIZE, index % CHUNK_SIZE);
            if chunk == CHUNKS - 1 { LAST_CHUNK_FIXED.contains(&offset) } else { FULL_CHUNK_FIXED.contains(&offset) }
        };
        let unused = |index: usize| index > 818;
        let mut channel = [false; PACKET_SIZE];
        for k in 0..DMX_SLOTS {
            let index = channel_index(k);
            assert!(index < PACKET_SIZE && !fixed(index) && !unused(index), "channel {k} at byte {index}");
            assert!(!channel[index], "two channels at byte {index}");
            channel[index] = true;
        }
        // Each byte is one thing: 512 channels, 25 × 12 + 7 fixed bytes,
        // and the 13 bytes after channel 511.
        for (i, holds_channel) in channel.iter().enumerate() {
            assert_eq!(u8::from(*holds_channel) + u8::from(fixed(i)) + u8::from(unused(i)), 1, "byte {i}");
        }
        assert_eq!((0..PACKET_SIZE).filter(|&i| fixed(i)).count(), 25 * 12 + 7);
        assert_eq!((0..PACKET_SIZE).filter(|&i| unused(i)).count(), 13);
    }

    #[test]
    fn filling_writes_all_512_channels_and_keeps_the_fixed_bytes() {
        let packet = filled();
        let slots = numbered_slots();
        for (k, level) in slots.iter().enumerate() {
            assert_eq!(packet[channel_index(k)], *level, "channel {k}");
        }
        let mut cleared = packet;
        fill(&mut cleared, &[0; DMX_SLOTS]);
        assert_eq!(cleared, HEADER, "a dark frame is the bare header");
    }

    #[test]
    fn a_usbdmx2_without_firmware_is_never_opened() {
        let id = |product| BoxId { vendor: VENDOR, product, serial: String::new() };
        assert!(needs_firmware(&id(USBDMX2_EMPTY)));
        assert!(!needs_firmware(&id(USBDMX2)));
        assert!(!needs_firmware(&id(SIUDI_DMX_OUT)));
        assert!(!needs_firmware(&BoxId { vendor: 0x16C0, product: USBDMX2_EMPTY, serial: String::new() }), "another maker's 0x2000");
        assert!(matches!(open(&id(USBDMX2_EMPTY)), Err(UsbError::Unsupported(_))), "refused before any USB access");
    }

    fn spot(interface: u8, alt_setting: u8, address: u8, transfer: TransferType, max_packet: usize) -> EndpointSpot {
        EndpointSpot { interface, alt_setting, address, transfer, max_packet }
    }

    #[test]
    fn the_siudi_dmx_out_sends_on_its_endpoint_0x01() {
        // As read on the real box (26 November 2026): interface 0, alt 0,
        // 0x01 bulk OUT and 0x81 bulk IN, 32-byte packets.
        let siudi = [spot(0, 0, 0x01, TransferType::Bulk, 32), spot(0, 0, 0x81, TransferType::Bulk, 32)];
        assert_eq!(pick_out_endpoint(&siudi), Some(siudi[0]));
    }

    #[test]
    fn endpoint_0x01_is_preferred_and_unusable_endpoints_are_passed_over() {
        let other_first = [spot(0, 0, 0x02, TransferType::Bulk, 64), spot(0, 0, 0x01, TransferType::Bulk, 64)];
        assert_eq!(pick_out_endpoint(&other_first).map(|e| e.address), Some(0x01));
        let only_other = [spot(0, 0, 0x81, TransferType::Bulk, 64), spot(0, 0, 0x02, TransferType::Bulk, 64)];
        assert_eq!(pick_out_endpoint(&only_other).map(|e| e.address), Some(0x02), "the first bulk OUT one");
        let zero_bandwidth = [spot(0, 0, 0x01, TransferType::Bulk, 0), spot(0, 1, 0x01, TransferType::Bulk, 64)];
        assert_eq!(pick_out_endpoint(&zero_bandwidth), Some(zero_bandwidth[1]), "the alternate setting where it takes data");
        let interrupt = [spot(0, 0, 0x01, TransferType::Interrupt, 64)];
        assert_eq!(pick_out_endpoint(&interrupt), None);
        assert_eq!(pick_out_endpoint(&[]), None);
    }
}
