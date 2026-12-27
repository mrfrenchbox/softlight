//! softlight says on the local network that its remote is there, as a
//! printer does (mDNS, « _softlight._tcp »): the phone app finds it by
//! itself, even after the computer's address changed.
//!
//! What is said: the computer's name, its local addresses and the port.
//! Neither the code nor anything of the show. Only while the remote is on;
//! a goodbye is sent when it goes off. Announcing is a comfort: when the
//! network refuses it, the remote works all the same, by its address.
//!
//! Held by the thread that welcomes the browsers (`server`); the library
//! has a thread of its own.

use std::time::Duration;

use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};

/// What the phone app looks for.
pub const SERVICE: &str = "_softlight._tcp.local.";
/// Longest wait for the goodbye to leave.
const GOODBYE_WITHIN: Duration = Duration::from_millis(500);
/// Longest name the network takes, in bytes (one DNS label).
const MAX_LABEL: usize = 63;
/// Before the computer's name, so as not to answer in place of the system,
/// which often announces the bare name itself.
const HOST_PREFIX: &str = "softlight-";
/// Name of a computer that has none we can use.
const NAMELESS: &str = "ordinateur";

/// The announcement, until it is dropped.
pub struct Announcement {
    daemon: ServiceDaemon,
    fullname: String,
}

impl Announcement {
    /// Announces the remote of the computer called `name`, open on `port`.
    pub fn new(name: &str, port: u16) -> Result<Self, mdns_sd::Error> {
        let daemon = ServiceDaemon::new()?;
        // The remote only answers on IPv4, and a phone is never this
        // computer itself.
        daemon.disable_interface(vec![IfKind::IPv6, IfKind::LoopbackV4])?;
        Self::with(daemon, name, port)
    }

    fn with(daemon: ServiceDaemon, name: &str, port: u16) -> Result<Self, mdns_sd::Error> {
        let info = ServiceInfo::new(SERVICE, instance(name), &host(name), "", port, None)?.enable_addr_auto();
        let fullname = info.get_fullname().to_owned();
        daemon.register(info)?;
        Ok(Self { daemon, fullname })
    }
}

impl Drop for Announcement {
    fn drop(&mut self) {
        // Best effort: phones forget a silent computer by themselves.
        if let Ok(gone) = self.daemon.unregister(&self.fullname) {
            let _ = gone.recv_timeout(GOODBYE_WITHIN);
        }
        let _ = self.daemon.shutdown();
    }
}

/// The name shown in the app's list, cut to what the network takes.
fn instance(name: &str) -> &str {
    let name = name.trim();
    if name.is_empty() { NAMELESS } else { &name[..name.floor_char_boundary(MAX_LABEL)] }
}

/// The address by name: letters without accents, digits and dashes only.
fn host(name: &str) -> String {
    // « studio.local » or « studio.home »: the computer is « studio ».
    let first = name.trim().split('.').next().unwrap_or_default();
    let plain: String = first.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).take(MAX_LABEL - HOST_PREFIX.len()).collect();
    let plain = plain.trim_matches('-');
    format!("{HOST_PREFIX}{}.local.", if plain.is_empty() { NAMELESS } else { plain })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdns_sd::ServiceEvent;
    use std::time::Instant;

    const PATIENCE: Duration = Duration::from_secs(15);
    /// Not the real one (5353): a test says nothing on the network's.
    const TEST_PORT: u16 = 53_530;

    #[test]
    fn a_host_name_is_plain_whatever_the_computer_is_called() {
        assert_eq!(host("Regie-PC"), "softlight-regie-pc.local.");
        assert_eq!(host("studio.home"), "softlight-studio.local.");
        assert_eq!(host("Mac de Zoé"), "softlight-mac-de-zo.local.");
        assert_eq!(host("  "), "softlight-ordinateur.local.");
        assert_eq!(host("机器"), "softlight-ordinateur.local.");
        assert!(host(&"a".repeat(200)).trim_end_matches(".local.").len() <= MAX_LABEL);
    }

    #[test]
    fn a_long_name_is_cut_between_two_letters() {
        assert_eq!(instance(" Régie "), "Régie");
        assert_eq!(instance(""), NAMELESS);
        let cut = instance(&"é".repeat(40)).to_owned();
        assert_eq!(cut, "é".repeat(31));
    }

    #[test]
    fn a_phone_finds_softlight_then_hears_it_go() {
        let phone = ServiceDaemon::new_with_port(TEST_PORT).unwrap();
        let heard = phone.browse(SERVICE).unwrap();
        let told = Announcement::with(ServiceDaemon::new_with_port(TEST_PORT).unwrap(), "Régie", 8765).unwrap();

        let give_up = Instant::now() + PATIENCE;
        let found = loop {
            if let ServiceEvent::ServiceResolved(found) = heard.recv_deadline(give_up).expect("softlight was not found") {
                break found;
            }
        };
        assert_eq!(found.get_port(), 8765);
        assert_eq!(found.get_hostname(), "softlight-r-gie.local.");
        assert!(!found.get_addresses().is_empty());

        drop(told);
        let give_up = Instant::now() + PATIENCE;
        while !matches!(heard.recv_deadline(give_up).expect("no goodbye"), ServiceEvent::ServiceRemoved(..)) {}
        let _ = phone.shutdown();
    }
}
