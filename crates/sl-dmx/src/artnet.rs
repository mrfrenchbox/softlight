//! Art-Net 4 packet encoding and decoding.
//!
//! Reference: "Art-Net 4 Protocol Release V1.4", Artistic Licence.
//! Art-Net™ Designed by and Copyright Artistic Licence.
//!
//! Sending is strict (always 512 slots, protocol version 14). Receiving is
//! tolerant where real equipment deviates harmlessly from the specification
//! (odd slot counts) and strict where accepting would change meaning
//! (a Net byte above 127, a protocol version below 14).
//!
//! `write_art_dmx` is called by the network output thread
//! (`sl_engine::output::send_frame`) once per Art-Net route, every DMX
//! frame (44 a second), into a buffer made once. `parse_art_dmx` only
//! serves tests and the `dmx-timing` spike: softlight does not receive
//! Art-Net DMX yet. `PortAddress` is how routes name an Art-Net universe
//! (`sl_engine::Target`, stored by `sl-store`, edited in the window's
//! Interfaces view).

use crate::universe::{DMX_SLOT_COUNT, DMX_SLOTS, DmxFrame};

/// UDP port used by Art-Net for both source and destination.
pub const ARTNET_PORT: u16 = 6454;

/// Packet identifier at the start of every Art-Net packet.
const ID: &[u8; 8] = b"Art-Net\0";
/// OpCode of an ArtDmx packet (little-endian on the wire).
const OP_DMX: u16 = 0x5000;
/// OpCode of an ArtTimeCode packet.
const OP_TIME_CODE: u16 = 0x9700;
/// Size of an ArtTimeCode packet.
const TIME_CODE_LEN: usize = 19;
/// Art-Net protocol revision carried in every packet; receivers accept this or higher.
const PROTOCOL_VERSION: u16 = 14;
/// Size of the ArtDmx header before the slot data.
const ART_DMX_HEADER_LEN: usize = 18;

/// Size of a full ArtDmx packet carrying 512 slots.
pub const ART_DMX_MAX_LEN: usize = ART_DMX_HEADER_LEN + DMX_SLOTS;

/// Highest valid 15-bit Art-Net Port-Address.
const MAX_PORT_ADDRESS: u16 = 0x7FFF;
/// Highest valid Net value (7 bits).
const MAX_NET: u8 = 0x7F;
/// Highest valid Sub-Net or Universe value (4 bits).
const MAX_NIBBLE: u8 = 0x0F;

/// A 15-bit Art-Net Port-Address: Net (7 bits), Sub-Net (4), Universe (4).
///
/// Port-Address 0 is deprecated by Art-Net 4 but still the factory default
/// of many nodes, so it is accepted. The value is always 0..=32767: every
/// way to build one checks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortAddress(u16);

/// A Port-Address, Net, Sub-Net or Universe value was out of range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressError {
    /// Port-Address above 32767.
    PortAddress(u16),
    /// Net above 127.
    Net(u8),
    /// Sub-Net above 15.
    SubNet(u8),
    /// Universe above 15.
    Universe(u8),
}

impl std::fmt::Display for AddressError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PortAddress(v) => write!(f, "Art-Net Port-Address {v} is above 32767"),
            Self::Net(v) => write!(f, "Art-Net Net {v} is above 127"),
            Self::SubNet(v) => write!(f, "Art-Net Sub-Net {v} is above 15"),
            Self::Universe(v) => write!(f, "Art-Net Universe {v} is above 15"),
        }
    }
}

impl std::error::Error for AddressError {}

impl PortAddress {
    /// Builds a Port-Address from its 15-bit value (0..=32767).
    pub const fn new(value: u16) -> Result<Self, AddressError> {
        if value > MAX_PORT_ADDRESS {
            return Err(AddressError::PortAddress(value));
        }
        Ok(Self(value))
    }

    /// Builds a Port-Address from Net (0..=127), Sub-Net (0..=15) and Universe (0..=15).
    pub const fn from_parts(net: u8, sub_net: u8, universe: u8) -> Result<Self, AddressError> {
        if net > MAX_NET {
            return Err(AddressError::Net(net));
        }
        if sub_net > MAX_NIBBLE {
            return Err(AddressError::SubNet(sub_net));
        }
        if universe > MAX_NIBBLE {
            return Err(AddressError::Universe(universe));
        }
        // Widening casts (u8 to u16) are lossless; `From` is not usable in a const fn.
        let value = ((net as u16) << 8) | ((sub_net as u16) << 4) | universe as u16;
        Ok(Self(value))
    }

    /// Builds a Port-Address from the two wire bytes. The Net byte is
    /// already known to be at most 127, so the result is always valid.
    const fn from_wire(sub_uni: u8, net: u8) -> Self {
        Self(((net & MAX_NET) as u16) << 8 | sub_uni as u16)
    }

    /// The 15-bit value.
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }

    /// Net part (bits 14-8).
    #[must_use]
    pub const fn net(self) -> u8 {
        // At most 0x7F after the shift, so the cast cannot truncate.
        (self.0 >> 8) as u8
    }

    /// Sub-Net part (bits 7-4).
    #[must_use]
    pub const fn sub_net(self) -> u8 {
        self.sub_uni() >> 4
    }

    /// Universe part (bits 3-0).
    #[must_use]
    pub const fn universe(self) -> u8 {
        self.sub_uni() & MAX_NIBBLE
    }

    /// Low byte on the wire: Sub-Net (bits 7-4) and Universe (bits 3-0).
    #[must_use]
    pub const fn sub_uni(self) -> u8 {
        // Masked to 8 bits, so the cast cannot truncate.
        (self.0 & 0xFF) as u8
    }
}

/// ArtDmx sequence number. Runs 1..=255 and wraps back to 1: the value 0
/// would tell receivers to disable re-ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sequence(u8);

impl Sequence {
    /// The first sequence number of a stream.
    pub const FIRST: Self = Self(1);

    /// The next number, wrapping from 255 to 1.
    #[must_use]
    pub const fn next(self) -> Self {
        if self.0 == u8::MAX {
            Self::FIRST
        } else {
            Self(self.0 + 1)
        }
    }

    /// A sequence from a stored value; 0 (not used when sending) becomes 1.
    #[must_use]
    pub const fn from_value(value: u8) -> Self {
        if value == 0 { Self::FIRST } else { Self(value) }
    }

    /// The value written on the wire.
    #[must_use]
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl Default for Sequence {
    fn default() -> Self {
        Self::FIRST
    }
}

/// Writes a full 512-slot ArtDmx packet into `buf`, which then holds the
/// whole packet.
///
/// Always sends all 512 slots: several receivers drop shorter packets.
/// Does not allocate, so it is safe to call from the output thread.
pub fn write_art_dmx(
    buf: &mut [u8; ART_DMX_MAX_LEN],
    sequence: Sequence,
    port: PortAddress,
    frame: &DmxFrame,
) {
    let [op_lo, op_hi] = OP_DMX.to_le_bytes();
    let [ver_hi, ver_lo] = PROTOCOL_VERSION.to_be_bytes();
    let [len_hi, len_lo] = DMX_SLOT_COUNT.to_be_bytes();

    buf[..8].copy_from_slice(ID);
    buf[8] = op_lo;
    buf[9] = op_hi;
    buf[10] = ver_hi;
    buf[11] = ver_lo;
    buf[12] = sequence.value();
    buf[13] = 0; // Physical: informative only.
    buf[14] = port.sub_uni();
    buf[15] = port.net();
    buf[16] = len_hi;
    buf[17] = len_lo;
    buf[ART_DMX_HEADER_LEN..].copy_from_slice(frame.slots());
}

/// A decoded ArtDmx packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtDmx {
    /// Sequence number as received (0 means re-ordering is disabled).
    pub sequence: u8,
    /// Destination Port-Address.
    pub port: PortAddress,
    /// Slot values. Slots beyond `slot_count` were not sent and read as zero:
    /// use [`ArtDmx::received_slots`] when merging sources.
    pub frame: DmxFrame,
    /// Number of slots actually carried by the packet (1..=512).
    pub slot_count: u16,
}

impl ArtDmx {
    /// Only the slots this packet carried, channel 1 first.
    #[must_use]
    pub fn received_slots(&self) -> &[u8] {
        let count = usize::from(self.slot_count).min(DMX_SLOTS);
        &self.frame.slots()[..count]
    }
}

/// Why a datagram could not be read as ArtDmx.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// Shorter than an ArtDmx header.
    TooShort(usize),
    /// Does not start with "Art-Net\0".
    NotArtNet,
    /// An Art-Net packet, but not ArtDmx (carries the OpCode).
    OtherOpCode(u16),
    /// Protocol version below 14.
    OldProtocol(u16),
    /// Net byte above 127.
    InvalidNet(u8),
    /// Declared slot count is 0 or above 512.
    InvalidLength(u16),
    /// Declared slot count (`declared`) exceeds the slot bytes received
    /// after the header (`received`).
    Truncated { declared: u16, received: usize },
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort(n) => write!(f, "packet of {n} bytes is too short for ArtDmx"),
            Self::NotArtNet => write!(f, "packet is not Art-Net"),
            Self::OtherOpCode(op) => write!(f, "Art-Net OpCode 0x{op:04X} is not ArtDmx"),
            Self::OldProtocol(v) => write!(f, "Art-Net protocol version {v} is below 14"),
            Self::InvalidNet(n) => write!(f, "Art-Net Net {n} is above 127"),
            Self::InvalidLength(n) => write!(f, "ArtDmx length {n} is not in 1..=512"),
            Self::Truncated { declared, received } => write!(
                f,
                "ArtDmx declares {declared} slots but only {received} were received"
            ),
        }
    }
}

impl std::error::Error for ParseError {}

/// Decodes an ArtDmx datagram, validating every field. Never panics,
/// whatever the input.
pub fn parse_art_dmx(packet: &[u8]) -> Result<ArtDmx, ParseError> {
    let header = packet
        .get(..ART_DMX_HEADER_LEN)
        .ok_or(ParseError::TooShort(packet.len()))?;
    if &header[..8] != ID {
        return Err(ParseError::NotArtNet);
    }
    let op_code = u16::from_le_bytes([header[8], header[9]]);
    if op_code != OP_DMX {
        return Err(ParseError::OtherOpCode(op_code));
    }
    let version = u16::from_be_bytes([header[10], header[11]]);
    if version < PROTOCOL_VERSION {
        return Err(ParseError::OldProtocol(version));
    }
    let net = header[15];
    if net > MAX_NET {
        return Err(ParseError::InvalidNet(net));
    }
    let slot_count = u16::from_be_bytes([header[16], header[17]]);
    // The specification asks for an even count; odd counts from real
    // equipment are accepted so that their universe is not silently lost.
    if !(1..=DMX_SLOT_COUNT).contains(&slot_count) {
        return Err(ParseError::InvalidLength(slot_count));
    }
    let data = &packet[ART_DMX_HEADER_LEN..];
    let slots = data
        .get(..usize::from(slot_count))
        .ok_or(ParseError::Truncated {
            declared: slot_count,
            received: data.len(),
        })?;
    // At most 512 values, checked above.
    let frame =
        DmxFrame::from_leading_slots(slots).map_err(|_| ParseError::InvalidLength(slot_count))?;
    Ok(ArtDmx {
        sequence: header[12],
        port: PortAddress::from_wire(header[14], net),
        frame,
        slot_count,
    })
}

/// The time an ArtTimeCode packet carries, as it is on the wire: nothing
/// says it is a time that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeCode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    /// 0: film (24 frames a second), 1: EBU (25), 2: drop-frame (29.97),
    /// 3: SMPTE (30).
    pub kind: u8,
}

/// The time in `packet`, if it is an ArtTimeCode. Read by the node search
/// for every datagram that reaches the Art-Net port.
#[must_use]
pub fn parse_time_code(packet: &[u8]) -> Option<TimeCode> {
    let packet = packet.get(..TIME_CODE_LEN)?;
    if &packet[..8] != ID || u16::from_le_bytes([packet[8], packet[9]]) != OP_TIME_CODE {
        return None;
    }
    let [frames, seconds, minutes, hours, kind] = *packet[14..].as_array::<5>()?;
    Some(TimeCode { hours, minutes, seconds, frames, kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet_with(frame: &DmxFrame, port: PortAddress) -> [u8; ART_DMX_MAX_LEN] {
        let mut buf = [0u8; ART_DMX_MAX_LEN];
        write_art_dmx(&mut buf, Sequence::FIRST, port, frame);
        buf
    }

    fn header(slot_count: u16) -> Vec<u8> {
        let mut packet = Vec::from(&ID[..]);
        packet.extend_from_slice(&[0x00, 0x50, 0, 14, 0, 0, 0x00, 0x00]);
        packet.extend_from_slice(&slot_count.to_be_bytes());
        packet
    }

    #[test]
    fn port_address_is_built_from_net_subnet_universe() {
        let port = PortAddress::from_parts(1, 2, 3).unwrap();
        assert_eq!(port.value(), 0x0123);
        assert_eq!(port.net(), 1);
        assert_eq!(port.sub_net(), 2);
        assert_eq!(port.universe(), 3);
        assert_eq!(port.sub_uni(), 0x23);
    }

    #[test]
    fn every_port_address_round_trips_through_its_parts() {
        for value in [0u16, 1, 15, 16, 255, 256, 0x1234, 0x7FFF] {
            let port = PortAddress::new(value).unwrap();
            let rebuilt = PortAddress::from_parts(port.net(), port.sub_net(), port.universe());
            assert_eq!(rebuilt, Ok(port));
        }
    }

    #[test]
    fn out_of_range_addresses_are_rejected() {
        assert_eq!(
            PortAddress::new(0x8000),
            Err(AddressError::PortAddress(0x8000))
        );
        assert_eq!(
            PortAddress::from_parts(128, 0, 0),
            Err(AddressError::Net(128))
        );
        assert_eq!(
            PortAddress::from_parts(0, 16, 0),
            Err(AddressError::SubNet(16))
        );
        assert_eq!(
            PortAddress::from_parts(0, 0, 16),
            Err(AddressError::Universe(16))
        );
        assert!(PortAddress::new(0x7FFF).is_ok());
    }

    #[test]
    fn sequence_runs_from_one_and_never_sends_zero() {
        assert_eq!(Sequence::default().value(), 1);
        let mut seq = Sequence::FIRST;
        for _ in 0..1000 {
            seq = seq.next();
            assert_ne!(seq.value(), 0);
        }
        assert_eq!(Sequence(255).next(), Sequence::FIRST);
    }

    #[test]
    fn art_dmx_header_matches_the_specification() {
        let port = PortAddress::from_parts(2, 5, 9).unwrap();
        let frame = DmxFrame::blackout()
            .with(1, 0xAA)
            .unwrap()
            .with(512, 0x55)
            .unwrap();
        let mut buf = [0u8; ART_DMX_MAX_LEN];

        write_art_dmx(&mut buf, Sequence(42), port, &frame);

        assert_eq!(&buf[..8], b"Art-Net\0");
        assert_eq!(buf[8..10], [0x00, 0x50], "OpCode 0x5000 little-endian");
        assert_eq!(buf[10..12], [0, 14], "protocol version 14 big-endian");
        assert_eq!(buf[12], 42, "sequence");
        assert_eq!(buf[14], 0x59, "SubUni = sub-net 5, universe 9");
        assert_eq!(buf[15], 2, "Net");
        assert_eq!(buf[16..18], [0x02, 0x00], "length 512 big-endian");
        assert_eq!(buf[18], 0xAA);
        assert_eq!(buf[529], 0x55);
    }

    #[test]
    fn encoded_packet_decodes_to_the_same_values() {
        for value in [0u16, 300, 0x7FFF] {
            let port = PortAddress::new(value).unwrap();
            let frame = DmxFrame::blackout().with(17, 128).unwrap();
            let decoded = parse_art_dmx(&packet_with(&frame, port)).unwrap();
            assert_eq!(decoded.sequence, 1);
            assert_eq!(decoded.port, port);
            assert_eq!(decoded.frame, frame);
            assert_eq!(decoded.slot_count, 512);
        }
    }

    #[test]
    fn short_and_odd_packets_from_other_senders_are_accepted() {
        for count in [1u16, 2, 4, 511] {
            let mut packet = header(count);
            packet.extend((1..=count).map(|v| u8::try_from(v % 256).unwrap()));
            let decoded = parse_art_dmx(&packet).unwrap();
            assert_eq!(decoded.slot_count, count);
            assert_eq!(decoded.received_slots().len(), usize::from(count));
            assert_eq!(decoded.frame.get(count + 1), Ok(0));
        }
    }

    #[test]
    fn trailing_bytes_and_sequence_zero_are_accepted() {
        let mut packet = header(2);
        packet.extend_from_slice(&[9, 8, 7, 6]);
        let decoded = parse_art_dmx(&packet).unwrap();
        assert_eq!(decoded.received_slots(), &[9, 8]);
        assert_eq!(decoded.sequence, 0);
    }

    #[test]
    fn malformed_packets_are_rejected_with_a_reason() {
        let good = packet_with(&DmxFrame::blackout(), PortAddress::new(0).unwrap());
        assert_eq!(parse_art_dmx(&good[..17]), Err(ParseError::TooShort(17)));
        assert_eq!(
            parse_art_dmx(&good[..18]),
            Err(ParseError::Truncated {
                declared: 512,
                received: 0
            })
        );
        assert_eq!(
            parse_art_dmx(&good[..529]),
            Err(ParseError::Truncated {
                declared: 512,
                received: 511
            })
        );
        assert!(parse_art_dmx(&good[..530]).is_ok());

        let mut not_artnet = good;
        not_artnet[..8].copy_from_slice(b"Nope-Net");
        assert_eq!(parse_art_dmx(&not_artnet), Err(ParseError::NotArtNet));

        let mut poll = good;
        poll[8..10].copy_from_slice(&[0x00, 0x20]);
        assert_eq!(parse_art_dmx(&poll), Err(ParseError::OtherOpCode(0x2000)));

        let mut old = good;
        old[10..12].copy_from_slice(&[0, 13]);
        assert_eq!(parse_art_dmx(&old), Err(ParseError::OldProtocol(13)));

        let mut high_net = good;
        high_net[15] = 0x80;
        assert_eq!(parse_art_dmx(&high_net), Err(ParseError::InvalidNet(0x80)));

        for bad in [0u16, 513, 514, 0xFFFF] {
            let mut packet = good;
            packet[16..18].copy_from_slice(&bad.to_be_bytes());
            assert_eq!(parse_art_dmx(&packet), Err(ParseError::InvalidLength(bad)));
        }
    }

    #[test]
    fn errors_explain_themselves() {
        assert_eq!(
            ParseError::Truncated {
                declared: 512,
                received: 3
            }
            .to_string(),
            "ArtDmx declares 512 slots but only 3 were received"
        );
        assert_eq!(
            AddressError::Net(200).to_string(),
            "Art-Net Net 200 is above 127"
        );
    }

    #[test]
    fn a_time_code_packet_is_read_and_nothing_else_is() {
        let packet = [b"Art-Net\0".as_slice(), &[0x00, 0x97, 0, 14, 0, 0, 24, 59, 30, 21, 1]].concat();
        assert_eq!(parse_time_code(&packet), Some(TimeCode { hours: 21, minutes: 30, seconds: 59, frames: 24, kind: 1 }));
        assert_eq!(parse_time_code(&packet[..18]), None);
        assert_eq!(parse_time_code(&packet_with(&DmxFrame::blackout(), PortAddress::new(5).unwrap())), None);
    }

    #[test]
    fn random_and_truncated_input_never_panics() {
        let good = packet_with(&DmxFrame::blackout(), PortAddress::new(5).unwrap());
        let mut state: u32 = 0x1234_5678;
        for len in 0..=good.len() {
            let _ = parse_art_dmx(&good[..len]);
        }
        for _ in 0..5000 {
            let mut packet = good;
            for _ in 0..4 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let index = usize::try_from(state >> 8).unwrap() % packet.len();
                packet[index] = state.to_le_bytes()[3];
            }
            let len = usize::try_from(state).unwrap() % (packet.len() + 1);
            let _ = parse_art_dmx(&packet[..len]);
        }
    }
}
