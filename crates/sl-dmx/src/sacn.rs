//! sACN (Streaming ACN, ANSI E1.31-2018) DMX data packets.
//!
//! Sending is strict: full 512-slot universes with start code 0, the layer
//! lengths and vectors the standard requires. Receiving checks the ACN
//! identifier, the three vectors, the start code and the universe, so a
//! packet that is not E1.31 DMX data is refused with a reason; it does not
//! check the layer lengths, and takes the slot count from the property
//! count, cut to the bytes received.
//! Nothing here allocates: the output thread can build packets freely.
//!
//! `write_sacn_dmx` is called by the network output thread
//! (`sl_engine::output`) once per sACN route every DMX frame (44 a
//! second), and three more times per route, flagged "terminated", when
//! that thread ends. The window makes the `SacnSource` once each time it
//! opens the network output (`apps/softlight/src/dmx_output.rs`).
//! `parse_sacn_dmx` only serves tests: softlight does not receive sACN yet.

use std::net::Ipv4Addr;

use crate::universe::{DMX_SLOTS, DmxFrame};

/// UDP port of sACN.
pub const SACN_PORT: u16 = 5568;
/// Size of a data packet carrying 512 slots.
pub const SACN_MAX_LEN: usize = DMP_VALUES + 1 + DMX_SLOTS;
/// Bytes of a source name, including the final zero.
pub const SOURCE_NAME_LEN: usize = 64;

/// "ASC-E1.17" followed by three zeros.
const ACN_ID: &[u8; 12] = b"ASC-E1.17\0\0\0";
const PREAMBLE_SIZE: u16 = 0x0010;
const VECTOR_ROOT_E131_DATA: u32 = 0x0000_0004;
const VECTOR_E131_DATA_PACKET: u32 = 0x0000_0002;
const VECTOR_DMP_SET_PROPERTY: u8 = 0x02;
const DMP_ADDRESS_AND_DATA_TYPE: u8 = 0xA1;
/// The top four bits of every layer's length field.
const FLAGS: u16 = 0x7000;
/// Where each layer starts, and where the slot values start.
const ROOT_LAYER: usize = 16;
const FRAMING_LAYER: usize = 38;
const DMP_LAYER: usize = 115;
const DMP_VALUES: usize = 125;
/// Option bits of the framing layer.
const OPTION_PREVIEW: u8 = 0x80;
const OPTION_TERMINATED: u8 = 0x40;
/// Lowest and highest universe numbers.
const MIN_UNIVERSE: u16 = 1;
const MAX_UNIVERSE: u16 = 63_999;
/// Highest priority; 100 is the default.
const MAX_PRIORITY: u8 = 200;

/// An sACN universe number, 1..=63999 (checked by [`SacnUniverse::new`],
/// the only way to build one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SacnUniverse(u16);

/// A universe number or priority out of range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    /// A universe number outside 1..=63999.
    Universe(u16),
    /// A priority above 200.
    Priority(u8),
}

impl std::fmt::Display for RangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Universe(u) => write!(f, "sACN universe {u} is outside 1..=63999"),
            Self::Priority(p) => write!(f, "sACN priority {p} is above 200"),
        }
    }
}

impl std::error::Error for RangeError {}

impl SacnUniverse {
    /// A universe from its number; refused outside 1..=63999.
    pub const fn new(value: u16) -> Result<Self, RangeError> {
        if value < MIN_UNIVERSE || value > MAX_UNIVERSE {
            return Err(RangeError::Universe(value));
        }
        Ok(Self(value))
    }

    /// The universe number, 1..=63999, as written on the wire.
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }

    /// The multicast group receivers of this universe listen to:
    /// 239.255.(high byte).(low byte).
    #[must_use]
    pub const fn multicast_address(self) -> Ipv4Addr {
        let [hi, lo] = self.0.to_be_bytes();
        Ipv4Addr::new(239, 255, hi, lo)
    }
}

/// Who sends: a unique id kept for the whole session, a readable name, and
/// a priority (receivers follow the highest-priority source).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SacnSource {
    /// Component identifier (CID): receivers tell sources apart by it.
    cid: [u8; 16],
    /// UTF-8 name, zero-padded; at most 63 bytes used, so it always ends
    /// with a zero.
    name: [u8; SOURCE_NAME_LEN],
    /// 0..=200, checked by `new`.
    priority: u8,
}

impl SacnSource {
    /// A source. The name is cut (on a character boundary) to fit 63 bytes;
    /// `priority` must be 0..=200 (100 is the standard's default).
    pub fn new(cid: [u8; 16], name: &str, priority: u8) -> Result<Self, RangeError> {
        if priority > MAX_PRIORITY {
            return Err(RangeError::Priority(priority));
        }
        let mut field = [0u8; SOURCE_NAME_LEN];
        let mut end = name.len().min(SOURCE_NAME_LEN - 1);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        field[..end].copy_from_slice(&name.as_bytes()[..end]);
        Ok(Self { cid, name: field, priority })
    }
}

/// Options of one packet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PacketOptions {
    /// For visualisers only: real fixtures ignore it.
    pub preview: bool,
    /// The last packet of a stream: receivers stop using this source now.
    pub terminated: bool,
}

/// Writes a full 512-slot sACN data packet into `buf`, which then holds
/// the whole packet. `sequence` must go up by one (wrapping 255 to 0)
/// from one packet of a universe to the next: receivers drop packets that
/// seem to come late. Does not allocate.
pub fn write_sacn_dmx(
    buf: &mut [u8; SACN_MAX_LEN],
    source: &SacnSource,
    sequence: u8,
    universe: SacnUniverse,
    frame: &DmxFrame,
    options: PacketOptions,
) {
    let total = SACN_MAX_LEN;
    // Root layer.
    buf[0..2].copy_from_slice(&PREAMBLE_SIZE.to_be_bytes());
    buf[2..4].copy_from_slice(&0u16.to_be_bytes());
    buf[4..ROOT_LAYER].copy_from_slice(ACN_ID);
    buf[16..18].copy_from_slice(&flags_and_length(total - ROOT_LAYER));
    buf[18..22].copy_from_slice(&VECTOR_ROOT_E131_DATA.to_be_bytes());
    buf[22..FRAMING_LAYER].copy_from_slice(&source.cid);
    // Framing layer.
    buf[38..40].copy_from_slice(&flags_and_length(total - FRAMING_LAYER));
    buf[40..44].copy_from_slice(&VECTOR_E131_DATA_PACKET.to_be_bytes());
    buf[44..108].copy_from_slice(&source.name);
    buf[108] = source.priority;
    buf[109..111].copy_from_slice(&0u16.to_be_bytes()); // No synchronisation.
    buf[111] = sequence;
    buf[112] = (if options.preview { OPTION_PREVIEW } else { 0 }) | (if options.terminated { OPTION_TERMINATED } else { 0 });
    buf[113..DMP_LAYER].copy_from_slice(&universe.value().to_be_bytes());
    // DMP layer.
    buf[115..117].copy_from_slice(&flags_and_length(total - DMP_LAYER));
    buf[117] = VECTOR_DMP_SET_PROPERTY;
    buf[118] = DMP_ADDRESS_AND_DATA_TYPE;
    buf[119..121].copy_from_slice(&0u16.to_be_bytes()); // First property address.
    buf[121..123].copy_from_slice(&1u16.to_be_bytes()); // Address increment.
    buf[123..DMP_VALUES].copy_from_slice(&property_count(DMX_SLOTS).to_be_bytes());
    buf[DMP_VALUES] = 0; // Start code: dimmer data.
    buf[DMP_VALUES + 1..].copy_from_slice(frame.slots());
}

/// A layer's flags (0x7) and length, as written on the wire.
fn flags_and_length(length: usize) -> [u8; 2] {
    // Lengths of a 638-byte packet fit in 12 bits.
    let length = u16::try_from(length).unwrap_or(0x0FFF) & 0x0FFF;
    (FLAGS | length).to_be_bytes()
}

/// Start code plus slots.
fn property_count(slots: usize) -> u16 {
    u16::try_from(slots + 1).unwrap_or(u16::MAX)
}

/// A decoded sACN data packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SacnDmx {
    /// The sender's component identifier.
    pub cid: [u8; 16],
    /// The sender's priority as received (not checked against 200).
    pub priority: u8,
    /// Sequence number as received, 0..=255.
    pub sequence: u8,
    /// The universe the packet is for.
    pub universe: SacnUniverse,
    /// The preview and stream-terminated flags.
    pub options: PacketOptions,
    /// Slot values; slots not sent read as zero.
    pub frame: DmxFrame,
    /// How many slots the packet carried.
    pub slot_count: usize,
}

/// Why a received packet was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// Shorter than the layers plus the start code (126 bytes).
    TooShort,
    /// Does not carry the ACN packet identifier.
    NotAcn,
    /// An ACN packet, but not E1.31 data (another vector: a universe
    /// discovery packet, for example).
    NotDmxData,
    /// A start code other than 0 (for example text or RDM): not levels.
    StartCode(u8),
    /// A universe number outside 1..=63999.
    Universe(u16),
    /// More than 512 slots.
    TooManySlots(usize),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort => write!(f, "sACN packet too short"),
            Self::NotAcn => write!(f, "not an ACN packet"),
            Self::NotDmxData => write!(f, "not an E1.31 DMX data packet"),
            Self::StartCode(c) => write!(f, "sACN start code {c:#04x} is not dimmer data"),
            Self::Universe(u) => write!(f, "sACN universe {u} is outside 1..=63999"),
            Self::TooManySlots(n) => write!(f, "sACN packet carries {n} slots, more than 512"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Reads an sACN data packet. Never panics, whatever the input: the
/// length is checked before any field is read.
pub fn parse_sacn_dmx(packet: &[u8]) -> Result<SacnDmx, ParseError> {
    if packet.len() < DMP_VALUES + 1 {
        return Err(ParseError::TooShort);
    }
    if &packet[4..ROOT_LAYER] != ACN_ID {
        return Err(ParseError::NotAcn);
    }
    let u32_at = |i: usize| u32::from_be_bytes([packet[i], packet[i + 1], packet[i + 2], packet[i + 3]]);
    let u16_at = |i: usize| u16::from_be_bytes([packet[i], packet[i + 1]]);
    if u32_at(18) != VECTOR_ROOT_E131_DATA || u32_at(40) != VECTOR_E131_DATA_PACKET || packet[117] != VECTOR_DMP_SET_PROPERTY {
        return Err(ParseError::NotDmxData);
    }
    if packet[DMP_VALUES] != 0 {
        return Err(ParseError::StartCode(packet[DMP_VALUES]));
    }
    let universe = SacnUniverse::new(u16_at(113)).map_err(|_| ParseError::Universe(u16_at(113)))?;
    let declared = usize::from(u16_at(123)).saturating_sub(1);
    let slot_count = declared.min(packet.len() - DMP_VALUES - 1);
    if slot_count > DMX_SLOTS {
        return Err(ParseError::TooManySlots(slot_count));
    }
    let slots = &packet[DMP_VALUES + 1..DMP_VALUES + 1 + slot_count];
    let frame = DmxFrame::from_leading_slots(slots).map_err(|_| ParseError::TooManySlots(slot_count))?;
    let mut cid = [0u8; 16];
    cid.copy_from_slice(&packet[22..FRAMING_LAYER]);
    let options = PacketOptions { preview: packet[112] & OPTION_PREVIEW != 0, terminated: packet[112] & OPTION_TERMINATED != 0 };
    Ok(SacnDmx { cid, priority: packet[108], sequence: packet[111], universe, options, frame, slot_count })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> SacnSource {
        SacnSource::new([7; 16], "softlight", 100).unwrap()
    }

    fn frame() -> DmxFrame {
        let mut frame = DmxFrame::default();
        frame.set(1, 255).unwrap();
        frame.set(512, 42).unwrap();
        frame
    }

    fn packet() -> [u8; SACN_MAX_LEN] {
        let mut buf = [0u8; SACN_MAX_LEN];
        write_sacn_dmx(&mut buf, &source(), 9, SacnUniverse::new(3).unwrap(), &frame(), PacketOptions::default());
        buf
    }

    #[test]
    fn a_full_packet_is_638_bytes() {
        assert_eq!(SACN_MAX_LEN, 638);
    }

    #[test]
    fn the_layers_carry_the_lengths_and_vectors_of_the_standard() {
        let p = packet();
        assert_eq!(&p[0..4], &[0x00, 0x10, 0x00, 0x00]);
        assert_eq!(&p[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(&p[16..18], &[0x72, 0x6E], "root: 0x7000 | 622");
        assert_eq!(&p[38..40], &[0x72, 0x58], "framing: 0x7000 | 600");
        assert_eq!(&p[115..117], &[0x72, 0x0B], "DMP: 0x7000 | 523");
        assert_eq!(&p[18..22], &[0, 0, 0, 4]);
        assert_eq!(&p[40..44], &[0, 0, 0, 2]);
        assert_eq!(p[117], 0x02);
        assert_eq!(p[118], 0xA1);
        assert_eq!(&p[123..125], &[0x02, 0x01], "513 values: start code + 512 slots");
    }

    #[test]
    fn source_universe_and_slots_are_where_receivers_read_them() {
        let p = packet();
        assert_eq!(&p[44..53], b"softlight");
        assert_eq!(p[53], 0);
        assert_eq!(p[108], 100);
        assert_eq!(p[111], 9);
        assert_eq!(&p[113..115], &[0, 3]);
        assert_eq!(p[125], 0, "start code");
        assert_eq!(p[126], 255, "slot 1");
        assert_eq!(p[637], 42, "slot 512");
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let parsed = parse_sacn_dmx(&packet()).unwrap();
        assert_eq!(parsed.universe.value(), 3);
        assert_eq!(parsed.sequence, 9);
        assert_eq!(parsed.slot_count, 512);
        assert_eq!(parsed.frame, frame());
        assert_eq!(parsed.cid, [7; 16]);
        assert!(!parsed.options.preview && !parsed.options.terminated);
    }

    #[test]
    fn the_stream_end_and_preview_flags_are_set() {
        let mut buf = [0u8; SACN_MAX_LEN];
        let options = PacketOptions { preview: true, terminated: true };
        write_sacn_dmx(&mut buf, &source(), 0, SacnUniverse::new(1).unwrap(), &DmxFrame::default(), options);
        assert_eq!(buf[112], 0xC0);
        assert_eq!(parse_sacn_dmx(&buf).unwrap().options, options);
    }

    #[test]
    fn universes_and_priorities_are_checked() {
        assert_eq!(SacnUniverse::new(0), Err(RangeError::Universe(0)));
        assert_eq!(SacnUniverse::new(64_000), Err(RangeError::Universe(64_000)));
        assert!(SacnUniverse::new(63_999).is_ok());
        assert_eq!(SacnSource::new([0; 16], "x", 201), Err(RangeError::Priority(201)));
    }

    #[test]
    fn each_universe_has_its_multicast_group() {
        assert_eq!(SacnUniverse::new(1).unwrap().multicast_address(), Ipv4Addr::new(239, 255, 0, 1));
        assert_eq!(SacnUniverse::new(300).unwrap().multicast_address(), Ipv4Addr::new(239, 255, 1, 44));
    }

    #[test]
    fn a_long_name_is_cut_on_a_character_boundary() {
        let name = "é".repeat(40); // 80 bytes
        let source = SacnSource::new([0; 16], &name, 100).unwrap();
        let used = source.name.iter().position(|b| *b == 0).unwrap();
        assert!(used <= 63);
        assert!(std::str::from_utf8(&source.name[..used]).is_ok());
    }

    #[test]
    fn other_packets_are_refused_with_a_reason() {
        assert_eq!(parse_sacn_dmx(&[0; 10]), Err(ParseError::TooShort));
        let mut p = packet();
        p[4] = b'X';
        assert_eq!(parse_sacn_dmx(&p), Err(ParseError::NotAcn));
        let mut p = packet();
        p[125] = 0xCC;
        assert_eq!(parse_sacn_dmx(&p), Err(ParseError::StartCode(0xCC)));
        let mut p = packet();
        p[43] = 9;
        assert_eq!(parse_sacn_dmx(&p), Err(ParseError::NotDmxData));
    }

    #[test]
    fn a_short_packet_reads_its_slots_and_zeros_the_rest() {
        let mut p = packet().to_vec();
        p.truncate(DMP_VALUES + 1 + 4);
        p[123..125].copy_from_slice(&5u16.to_be_bytes());
        let parsed = parse_sacn_dmx(&p).unwrap();
        assert_eq!(parsed.slot_count, 4);
        assert_eq!(parsed.frame.get(1), Ok(255));
        assert_eq!(parsed.frame.get(512), Ok(0));
    }
}
