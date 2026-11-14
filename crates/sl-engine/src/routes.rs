//! Where each universe goes: an Art-Net node (by its IP, or broadcast) on
//! a Port-Address, or an sACN universe (multicast, or unicast to one
//! receiver). One softlight universe can go to several places.

use std::net::{Ipv4Addr, SocketAddrV4};

use sl_dmx::artnet::{ARTNET_PORT, PortAddress};
use sl_dmx::sacn::{SACN_PORT, SacnUniverse};

/// One destination of one universe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// softlight's universe number.
    pub universe: u16,
    pub target: Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    ArtNet {
        /// The node's address, or a broadcast address.
        node: Ipv4Addr,
        port: PortAddress,
    },
    Sacn {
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
