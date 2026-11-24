//! Where each universe goes: an Art-Net node (by its IP, or broadcast) on
//! a Port-Address, an sACN universe (multicast, or unicast to one
//! receiver), or an output of a USB DMX box. One softlight universe can go
//! to several places.
//!
//! Routes are part of the show (`sl_show::OutputSettings`, saved by
//! `sl-store`) and edited in the window's Interfaces view
//! (`apps/softlight/src/dmx_routes.rs`). The network thread reads its
//! `Route` list every DMX frame; `UsbRoute`s are turned by the window into
//! one `PortMap` per box (`apps/softlight/src/dmx_output.rs`).

use std::net::{Ipv4Addr, SocketAddrV4};

use sl_dmx::artnet::{ARTNET_PORT, PortAddress};
use sl_dmx::sacn::{SACN_PORT, SacnUniverse};
use sl_usbdmx::{BoxId, Family};

/// One universe sent to one output of a USB DMX box. The box is found by
/// its identity (numbers and serial number), never by its COM port or USB
/// socket, which change from one plug-in to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbRoute {
    /// softlight's universe number.
    pub universe: u16,
    /// The box: maker and product numbers, and serial number.
    pub device: BoxId,
    /// The protocol the box is spoken to with: recognised from the box,
    /// or chosen by the user when the box does not tell (a bare FTDI
    /// adapter may be an Open DMX cable or a Eurolite PRO MK2).
    pub family: Family,
    /// The box's output, 0 for the first (most boxes have only one).
    pub port: u8,
}

/// One destination of one universe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// softlight's universe number.
    pub universe: u16,
    /// Where its packets go.
    pub target: Target,
}

/// A network destination: a protocol and where on the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Art-Net: one ArtDmx packet per frame to a node, or broadcast.
    ArtNet {
        /// The node's address, or a broadcast address.
        node: Ipv4Addr,
        /// The Art-Net universe (Net, Sub-Net, Universe) the node outputs.
        port: PortAddress,
    },
    /// sACN (E1.31): one data packet per frame to a multicast group, or
    /// to one receiver.
    Sacn {
        /// The sACN universe number, 1..=63999.
        universe: SacnUniverse,
        /// `None`: the universe's multicast group (the usual case).
        unicast: Option<Ipv4Addr>,
    },
}

impl Target {
    /// The UDP address packets for this target are sent to.
    #[must_use]
    pub fn socket_address(&self) -> SocketAddrV4 {
        match *self {
            Self::ArtNet { node, .. } => SocketAddrV4::new(node, ARTNET_PORT),
            Self::Sacn { universe, unicast } => SocketAddrV4::new(unicast.unwrap_or_else(|| universe.multicast_address()), SACN_PORT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_net_goes_to_the_node_on_port_6454() {
        let target = Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port: PortAddress::new(0).unwrap() };
        assert_eq!(target.socket_address(), "2.0.0.10:6454".parse().unwrap());
    }

    #[test]
    fn sacn_goes_to_its_multicast_group_unless_unicast() {
        let universe = SacnUniverse::new(2).unwrap();
        assert_eq!(Target::Sacn { universe, unicast: None }.socket_address(), "239.255.0.2:5568".parse().unwrap());
        let one = Ipv4Addr::new(192, 168, 1, 50);
        assert_eq!(Target::Sacn { universe, unicast: Some(one) }.socket_address(), "192.168.1.50:5568".parse().unwrap());
    }
}
