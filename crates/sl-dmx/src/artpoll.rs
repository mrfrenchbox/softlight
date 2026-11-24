//! Finding Art-Net nodes on the network: an ArtPoll asks every node to
//! answer, each ArtPollReply describes one node (address, names, ports).
//!
//! Reference: "Art-Net 4 Protocol Release V1.4", Artistic Licence.
//!
//! Used by the node search (`apps/softlight/src/discovery.rs`), on its own
//! thread: one ArtPoll is written each time its socket opens and sent
//! every 3 seconds, and every datagram that reaches port 6454 goes
//! through `parse_art_poll_reply`, so that reader must refuse anything
//! else quickly and never panic. `sl-test decouvrir` does the same once.
//! Reading a reply allocates (names, list of outputs): fine off the
//! output thread.

use std::net::Ipv4Addr;

use crate::artnet::PortAddress;

/// Size of an ArtPoll packet.
pub const ART_POLL_LEN: usize = 14;
/// Bytes of an ArtPollReply this reader needs (the rest is optional).
const REPLY_MIN_LEN: usize = 194;

const ID: &[u8; 8] = b"Art-Net\0";
const OP_POLL: u16 = 0x2000;
const OP_POLL_REPLY: u16 = 0x2100;
const PROTOCOL_VERSION: u16 = 14;
/// Ask nodes to send a reply whenever their state changes too.
const FLAG_REPLY_ON_CHANGE: u8 = 0x02;
/// Most ports one reply describes.
const PORTS_PER_REPLY: usize = 4;
/// Port type bit: the port sends DMX out of the node.
const PORT_OUTPUTS_DMX: u8 = 0x80;

/// Writes an ArtPoll asking every node to answer.
pub fn write_art_poll(buf: &mut [u8; ART_POLL_LEN]) {
    buf[..8].copy_from_slice(ID);
    buf[8..10].copy_from_slice(&OP_POLL.to_le_bytes());
    buf[10..12].copy_from_slice(&PROTOCOL_VERSION.to_be_bytes());
    buf[12] = FLAG_REPLY_ON_CHANGE;
    buf[13] = 0; // Diagnostics priority: none requested.
}

/// A node found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInfo {
    /// The address the node gives for itself. Some nodes give 0.0.0.0:
    /// callers then use the reply's sender address.
    pub ip: Ipv4Addr,
    /// Short name set on the node (an 18-byte field on the wire).
    pub short_name: String,
    /// Long name set on the node (a 64-byte field on the wire).
    pub long_name: String,
    /// The node's own status text, useful to spot a problem.
    pub report: String,
    /// Universes the node outputs as DMX, as Port-Addresses (at most four
    /// per reply; a node with more ports sends several replies).
    pub outputs: Vec<PortAddress>,
}

/// Why a packet is not a usable ArtPollReply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyError {
    /// An ArtPollReply shorter than the 194 bytes this reader needs.
    TooShort,
    /// Not an Art-Net packet at all.
    NotArtNet,
    /// An Art-Net packet of another kind (ArtDmx, ArtPoll…).
    NotPollReply,
}

impl std::fmt::Display for ReplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort => write!(f, "ArtPollReply too short"),
            Self::NotArtNet => write!(f, "not an Art-Net packet"),
            Self::NotPollReply => write!(f, "not an ArtPollReply"),
        }
    }
}

impl std::error::Error for ReplyError {}

/// Reads an ArtPollReply. Names are read up to their first zero; invalid
/// text is replaced, never refused. Never panics, whatever the input.
pub fn parse_art_poll_reply(packet: &[u8]) -> Result<NodeInfo, ReplyError> {
    if packet.len() < 10 || &packet[..8] != ID {
        return Err(ReplyError::NotArtNet);
    }
    if u16::from_le_bytes([packet[8], packet[9]]) != OP_POLL_REPLY {
        return Err(ReplyError::NotPollReply);
    }
    if packet.len() < REPLY_MIN_LEN {
        return Err(ReplyError::TooShort);
    }
    let ip = Ipv4Addr::new(packet[10], packet[11], packet[12], packet[13]);
    let (net, sub) = (packet[18], packet[19]);
    let ports = usize::from(u16::from_be_bytes([packet[172], packet[173]])).min(PORTS_PER_REPLY);
    let outputs = (0..ports)
        .filter(|p| packet[174 + p] & PORT_OUTPUTS_DMX != 0)
        .filter_map(|p| PortAddress::from_parts(net & 0x7F, sub & 0x0F, packet[190 + p] & 0x0F).ok())
        .collect();
    Ok(NodeInfo { ip, short_name: text(&packet[26..44]), long_name: text(&packet[44..108]), report: text(&packet[108..172]), outputs })
}

/// A fixed-size text field of the reply: up to its first zero, spaces
/// trimmed, bytes that are not UTF-8 replaced.
fn text(field: &[u8]) -> String {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply() -> Vec<u8> {
        let mut p = vec![0u8; 239];
        p[..8].copy_from_slice(ID);
        p[8..10].copy_from_slice(&OP_POLL_REPLY.to_le_bytes());
        p[10..14].copy_from_slice(&[2, 0, 0, 10]);
        p[18] = 0; // Net
        p[19] = 1; // Sub-Net
        p[26..35].copy_from_slice(b"Node 2 ch");
        p[44..57].copy_from_slice(b"Long name ok!");
        p[108..115].copy_from_slice(b"#0001 o");
        p[172..174].copy_from_slice(&2u16.to_be_bytes());
        p[174] = PORT_OUTPUTS_DMX;
        p[175] = PORT_OUTPUTS_DMX;
        p[190] = 0;
        p[191] = 3;
        p
    }

    #[test]
    fn a_poll_asks_every_node_to_answer() {
        let mut buf = [0u8; ART_POLL_LEN];
        write_art_poll(&mut buf);
        assert_eq!(&buf[..8], b"Art-Net\0");
        assert_eq!(&buf[8..10], &[0x00, 0x20], "OpPoll, little-endian");
        assert_eq!(&buf[10..12], &[0, 14]);
    }

    #[test]
    fn a_reply_gives_the_node_its_names_and_universes() {
        let node = parse_art_poll_reply(&reply()).unwrap();
        assert_eq!(node.ip, Ipv4Addr::new(2, 0, 0, 10));
        assert_eq!(node.short_name, "Node 2 ch");
        assert_eq!(node.long_name, "Long name ok!");
        assert_eq!(node.report, "#0001 o");
        let universes: Vec<u16> = node.outputs.iter().map(|p| p.value()).collect();
        assert_eq!(universes, vec![0x10, 0x13]);
    }

    #[test]
    fn other_packets_are_refused() {
        assert_eq!(parse_art_poll_reply(b"hello"), Err(ReplyError::NotArtNet));
        let mut poll = [0u8; ART_POLL_LEN];
        write_art_poll(&mut poll);
        assert_eq!(parse_art_poll_reply(&poll), Err(ReplyError::NotPollReply));
        assert_eq!(parse_art_poll_reply(&reply()[..100]), Err(ReplyError::TooShort));
    }

    #[test]
    fn ports_that_do_not_output_dmx_are_skipped() {
        let mut p = reply();
        p[175] = 0x40; // Input only.
        let node = parse_art_poll_reply(&p).unwrap();
        assert_eq!(node.outputs.len(), 1);
    }
}
