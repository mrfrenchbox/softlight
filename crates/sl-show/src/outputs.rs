//! Where the show's universes are sent: the network card to use and, for
//! each universe, one or more destinations (an Art-Net node, sACN). Part
//! of the show, so a show opened elsewhere goes to the same nodes.

use std::net::Ipv4Addr;

use sl_engine::Route;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutputSettings {
    /// The network card's address; `None`: the one the system prefers.
    pub interface: Option<Ipv4Addr>,
    pub routes: Vec<Route>,
}

impl OutputSettings {
    /// The destinations of one universe.
    pub fn routes_of(&self, universe: u16) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(move |r| r.universe == universe)
    }
}
