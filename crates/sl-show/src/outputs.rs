//! Where the show's universes are sent: the network card to use and, for
//! each universe, one or more destinations (an Art-Net node, sACN, an
//! output of a USB DMX box). Part of the show, so a show opened elsewhere
//! goes to the same nodes and boxes.
//!
//! Changed by the window's Interfaces view through `Command::SetOutputs`
//! (`apps/softlight/src/dmx_routes.rs`), read on each window frame while
//! the DMX output is on (`apps/softlight/src/dmx_output.rs`, `sync`), and
//! saved by `sl-store`.

use std::net::Ipv4Addr;

use sl_engine::{Route, UsbRoute};

use crate::patch::PatchError;

/// The network card and every destination of the show's universes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutputSettings {
    /// The network card's address; `None`: the one the system prefers.
    pub interface: Option<Ipv4Addr>,
    /// Network destinations (Art-Net, sACN).
    pub routes: Vec<Route>,
    /// USB destinations: a universe to an output of a box.
    pub usb: Vec<UsbRoute>,
}

impl OutputSettings {
    /// The network destinations of one universe.
    pub fn routes_of(&self, universe: u16) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(move |r| r.universe == universe)
    }

    /// The USB destinations of one universe.
    pub fn usb_of(&self, universe: u16) -> impl Iterator<Item = &UsbRoute> {
        self.usb.iter().filter(move |r| r.universe == universe)
    }

    /// What the engine can send: not more destinations than it has room
    /// for, and USB destinations on a real universe and a possible output.
    pub fn check(&self) -> Result<(), PatchError> {
        let count = self.routes.len() + self.usb.len();
        if count > sl_engine::output::MAX_ROUTES {
            return Err(PatchError::TooManyRoutes(count));
        }
        if let Some(bad) = self.usb.iter().find(|r| r.universe == 0 || usize::from(r.port) >= sl_engine::MAX_PORTS) {
            return Err(PatchError::BadUsbRoute { universe: bad.universe, port: bad.port });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_engine::{BoxId, Family};

    fn usb(universe: u16, port: u8) -> UsbRoute {
        UsbRoute { universe, device: BoxId { vendor: 0x0403, product: 0x6001, serial: "EN1".to_owned() }, family: Family::Pro, port }
    }

    #[test]
    fn usb_destinations_must_name_a_universe_and_a_possible_output() {
        let mut settings = OutputSettings { usb: vec![usb(1, 0), usb(2, 1)], ..OutputSettings::default() };
        assert_eq!(settings.check(), Ok(()));
        assert_eq!(settings.usb_of(2).count(), 1);
        settings.usb.push(usb(0, 0));
        assert!(settings.check().is_err(), "universe 0 does not exist");
        settings.usb.pop();
        settings.usb.push(usb(1, 9));
        assert!(settings.check().is_err(), "no box has ten outputs");
    }
}
