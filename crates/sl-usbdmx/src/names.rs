//! The maker name of a USB device, for the boxes that are recognised by it
//! (`family::needs_maker`: shared numbers, FTDI chips for DMXking). macOS
//! lists it with the device; Windows does not keep it, so nusb's
//! `DeviceInfo::manufacturer_string` is always `None` there (nusb 0.2.9
//! `enumeration.rs`). It is then asked from the device itself with
//! `DeviceInfo::get_manufacturer_string`: one string descriptor request
//! through the device's hub, which needs no driver (nusb
//! `windows_winusb/enumeration.rs`, `StringDescriptorRef::fetch`). The
//! answer is kept while the device stays plugged in, so a device is asked
//! once, not at every listing.
//!
//! Called on the listing thread (`list.rs`, every few seconds) and on a
//! box's own thread when it opens its box (`raw_usb::find_in`), never from
//! the window: a request takes a few milliseconds, and as long as the
//! system's own USB timeout for a device that does not answer.

use std::sync::{Mutex, MutexGuard, PoisonError};

use nusb::MaybeFuture;

use crate::family::needs_maker;

/// Times a device that does not answer is asked (once per listing) before
/// softlight goes by its product name alone (`family::recognise`).
const TRIES: u8 = 3;

/// What asking a device for its maker gave.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Name(String),
    /// Failed this many times.
    Failed(u8),
}

/// What the cache knows of a device.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Known {
    Name(String),
    /// Ask it (again).
    Ask,
}

/// Makers asked so far, by device. Generic over the key so it is tested
/// without devices.
#[derive(Debug)]
struct Cache<K> {
    entries: Vec<(K, Asked)>,
}

impl<K: PartialEq> Cache<K> {
    const fn new() -> Self {
        Self { entries: Vec::new() }
    }

    fn known(&self, key: &K) -> Known {
        match self.entries.iter().find(|(k, _)| k == key).map(|(_, asked)| asked) {
            Some(Asked::Name(name)) => Known::Name(name.clone()),
            Some(Asked::Failed(n)) if *n >= TRIES => Known::Name(String::new()),
            _ => Known::Ask,
        }
    }

    /// Keeps what asking `key` gave: its maker (empty: it has none), or a
    /// failure. A failure never erases a maker already known: the listing
    /// and a box's thread may ask at the same time, and the one that fails
    /// must not undo the one that got the answer.
    fn store(&mut self, key: K, answer: Option<String>) {
        let failed = match self.entries.iter().find(|(k, _)| *k == key) {
            Some((_, Asked::Name(_))) if answer.is_none() => return,
            Some((_, Asked::Failed(n))) => *n,
            _ => 0,
        };
        let asked = answer.map_or(Asked::Failed(failed.saturating_add(1)), Asked::Name);
        self.entries.retain(|(k, _)| *k != key);
        self.entries.push((key, asked));
    }

    /// Forgets the devices for which `present` is false (unplugged).
    fn keep(&mut self, present: impl Fn(&K) -> bool) {
        self.entries.retain(|(k, _)| present(k));
    }
}

/// A device while it stays plugged in: its system id, with its numbers and
/// product name, so a device plugged in later where it was is not taken
/// for it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    id: nusb::DeviceId,
    vendor: u16,
    product: u16,
    name: String,
}

impl Key {
    fn of(device: &nusb::DeviceInfo) -> Self {
        Self { id: device.id(), vendor: device.vendor_id(), product: device.product_id(), name: device.product_string().unwrap_or_default().to_owned() }
    }

    /// Whether `device` is this one.
    fn is(&self, device: &nusb::DeviceInfo) -> bool {
        device.id() == self.id && device.vendor_id() == self.vendor && device.product_id() == self.product && device.product_string().unwrap_or_default() == self.name
    }
}

static MAKERS: Mutex<Cache<Key>> = Mutex::new(Cache::new());

fn makers() -> MutexGuard<'static, Cache<Key>> {
    // A panic elsewhere while holding it leaves the list usable.
    MAKERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The maker name of `device` ("" when it has none, or none could be had),
/// asked from the device only when the system does not give it and its
/// numbers need it. The lock is never held while the device is asked.
#[must_use]
pub fn maker(device: &nusb::DeviceInfo) -> String {
    if let Some(maker) = device.manufacturer_string() {
        return maker.to_owned();
    }
    if !needs_maker(device.vendor_id(), device.product_id()) {
        return String::new();
    }
    let key = Key::of(device);
    if let Known::Name(name) = makers().known(&key) {
        return name;
    }
    let answer = device.get_manufacturer_string().wait().ok().map(Option::unwrap_or_default);
    let maker = answer.clone().unwrap_or_default();
    makers().store(key, answer);
    maker
}

/// Forgets the devices no longer in `devices` (the listing just made).
pub fn forget_unplugged(devices: &[nusb::DeviceInfo]) {
    makers().keep(|key| devices.iter().any(|d| key.is(d)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_asked_for_its_maker_once() {
        let mut cache = Cache::new();
        assert_eq!(cache.known(&1), Known::Ask);
        cache.store(1, Some("www.anyma.ch".to_owned()));
        assert_eq!(cache.known(&1), Known::Name("www.anyma.ch".to_owned()));
        cache.store(2, Some(String::new()));
        assert_eq!(cache.known(&2), Known::Name(String::new()), "no maker string: known, not asked again");
    }

    #[test]
    fn a_device_that_does_not_answer_is_asked_a_few_times_then_left() {
        let mut cache = Cache::new();
        for _ in 0..TRIES {
            assert_eq!(cache.known(&7), Known::Ask);
            cache.store(7, None);
        }
        assert_eq!(cache.known(&7), Known::Name(String::new()), "then recognised by its product name alone");
    }

    #[test]
    fn a_late_failure_does_not_erase_a_maker_already_known() {
        let mut cache = Cache::new();
        cache.store(4, Some("www.anyma.ch".to_owned()));
        cache.store(4, None);
        assert_eq!(cache.known(&4), Known::Name("www.anyma.ch".to_owned()));
    }

    #[test]
    fn an_unplugged_device_is_forgotten() {
        let mut cache = Cache::new();
        cache.store(1, Some("DMXking.com".to_owned()));
        cache.store(2, Some("FTDI".to_owned()));
        cache.keep(|key| *key == 2);
        assert_eq!(cache.known(&1), Known::Ask, "asked again if plugged in again");
        assert_eq!(cache.known(&2), Known::Name("FTDI".to_owned()));
    }
}
