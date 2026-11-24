//! How `Midi` reaches the devices (`Link`): the background threads of
//! `sl_midi::hub` in the program, a desk of fake devices in tests.
//!
//! Called from the tick, under the application's lock: none of it waits.

use std::collections::BTreeSet;
use std::sync::Arc;

use sl_midi::hub::{Devices, Hub, Incoming};

/// The devices as `Midi` sees them.
pub trait Link: std::fmt::Debug {
    /// The devices plugged in, as last listed.
    fn devices(&self) -> Arc<Devices>;
    /// Hands every input received since the last call, in order, at most
    /// `limit` of them.
    fn drain(&self, limit: usize, take: &mut dyn FnMut(Incoming));
    /// Queues bytes for a device's output; false when they were dropped.
    fn send(&self, device: &Arc<str>, bytes: Vec<u8>) -> bool;
    /// The devices switched off.
    fn set_off(&self, off: &BTreeSet<String>);
}

impl Link for Hub {
    fn devices(&self) -> Arc<Devices> {
        Hub::devices(self)
    }

    fn drain(&self, limit: usize, take: &mut dyn FnMut(Incoming)) {
        Hub::drain(self, limit, take);
    }

    fn send(&self, device: &Arc<str>, bytes: Vec<u8>) -> bool {
        Hub::send(self, device, bytes)
    }

    fn set_off(&self, off: &BTreeSet<String>) {
        Hub::set_off(self, off);
    }
}
