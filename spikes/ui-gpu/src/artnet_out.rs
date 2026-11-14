//! Sends the sampled LED universes as Art-Net, to check the whole chain
//! canvas → pixels → DMX. In the real software this hand-off goes to the
//! output thread; here it runs on the UI thread for simplicity.

use std::net::{SocketAddr, UdpSocket};

use sl_dmx::DmxFrame;
use sl_dmx::artnet::{ART_DMX_MAX_LEN, ARTNET_PORT, PortAddress, Sequence, write_art_dmx};

/// First Art-Net Port-Address used by the LED bars.
const FIRST_UNIVERSE: u16 = 100;

#[derive(Debug)]
pub struct ArtNetOut {
    socket: UdpSocket,
    target: SocketAddr,
    buf: [u8; ART_DMX_MAX_LEN],
    sequence: Sequence,
    pub packets_sent: u64,
    pub errors: u64,
}

impl ArtNetOut {
    /// Sends to the local machine, where a node monitor or visualiser can listen.
    pub fn to_localhost() -> std::io::Result<Self> {
        Ok(Self {
            socket: UdpSocket::bind(("0.0.0.0", 0))?,
            target: SocketAddr::from(([127, 0, 0, 1], ARTNET_PORT)),
            buf: [0; ART_DMX_MAX_LEN],
            sequence: Sequence::FIRST,
            packets_sent: 0,
            errors: 0,
        })
    }

    pub fn send(&mut self, universes: &[DmxFrame]) {
        for (index, frame) in universes.iter().enumerate() {
            let Some(port) = u16::try_from(index)
                .ok()
                .and_then(|i| PortAddress::new(FIRST_UNIVERSE + i).ok())
            else {
                self.errors += 1;
                continue;
            };
            write_art_dmx(&mut self.buf, self.sequence, port, frame);
            match self.socket.send_to(&self.buf, self.target) {
                Ok(_) => self.packets_sent += 1,
                Err(_) => self.errors += 1,
            }
        }
        self.sequence = self.sequence.next();
    }
}
