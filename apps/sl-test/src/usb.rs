//! USB DMX boxes from the command line: list what is plugged in, and light
//! channels through one box, with the same drivers (`sl-usbdmx`) and the
//! same sending thread (`sl-engine`, `usb_output.rs`) as softlight. Meant
//! for checking a box on its own, without the interface. The main thread
//! drives the chase and prints; the box is written on its own thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sl_engine::{Family, Frames, MAX_PORTS, Opener, UniverseFrame, UsbOutput, UsbStart, UsbState};
use sl_usbdmx::{Access, FoundBox, sunlite};

/// The universe number the tool sends (any number works: the box gets it
/// on its first output).
const UNIVERSE: u16 = 1;
/// Longest wait for the box to send its light-cut frame at the end.
const DARK_WAIT: Duration = Duration::from_millis(1500);

/// Prints every USB DMX box plugged in, numbered for `chase`.
pub fn list() -> Result<(), String> {
    let listing = sl_usbdmx::list()?;
    if listing.boxes.is_empty() {
        println!("Aucun boîtier DMX USB reconnu ({} autre(s) appareil(s) USB branché(s)).", listing.others);
        return Ok(());
    }
    for (n, found) in listing.boxes.iter().enumerate() {
        println!("{}. {} · {} · {}", n + 1, found.recognised.model, found.recognised.family.label(), found.id.label());
        match &found.access {
            Access::Ready => println!("   prêt"),
            Access::Blocked(why) => println!("   à faire d'abord : {why}"),
            Access::Unsupported(why) => println!("   non pris en charge : {why}"),
        }
        if !found.recognised.alternatives.is_empty() {
            println!("   ne dit pas ce qu'il est : ajoute --protocole open-dmx (câble Open DMX, par défaut) ou --protocole pro (Eurolite PRO MK2)");
        }
        if (found.id.vendor, found.id.product) == (sunlite::VENDOR, sunlite::SIUDI_DMX_OUT) {
            println!("   protocole deviné (essai) : « sl-test usb-sonde --boitier {} » le décrit sans rien lui envoyer", n + 1);
        }
    }
    Ok(())
}

/// Lights channels `first`.. one after the other on box number `which`
/// (as `list` numbers them), 4 per second, for `duration` or until `stop`.
pub fn chase(which: usize, protocol: Option<&str>, (first, count): (u16, u16), duration: Duration, stop: &AtomicBool) -> Result<(), String> {
    let listing = sl_usbdmx::list()?;
    let found: &FoundBox = which.checked_sub(1).and_then(|i| listing.boxes.get(i)).ok_or_else(|| format!("pas de boîtier n° {which} : « sl-test usb » les liste"))?;
    let family = match protocol {
        Some(key) => Family::from_key(key).filter(|f| f.supported()).ok_or_else(|| format!("protocole « {key} » inconnu ({})", protocol_keys()))?,
        None => found.recognised.family,
    };
    let id = found.id.clone();
    let open: Opener = Box::new(move || sl_usbdmx::open(&id, family));
    let mut ports = [None; MAX_PORTS];
    ports[0] = Some(UNIVERSE);
    let first_frames = UsbStart { frames: Arc::new(frame(&[])), ports, blackout: false };
    let output = UsbOutput::start(&found.id.label(), open, first_frames).map_err(|e| e.to_string())?;
    println!("Chenillard sur {} ({}) pendant {} s… (Ctrl+C pour arrêter)", found.recognised.model, family.label(), duration.as_secs());
    let start = Instant::now();
    let mut shown = None;
    while start.elapsed() < duration && !stop.load(Ordering::Acquire) {
        let step = u16::try_from(start.elapsed().as_millis() / crate::CHASE_STEP.as_millis()).unwrap_or(0) % count.max(1);
        output.set_frames(Arc::new(frame(&[(first.saturating_add(step), 255)])));
        let state = output.state();
        if shown.as_ref() != Some(&state) {
            println!("   {}", describe(&state));
            shown = Some(state);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // Light cut, and wait until the box has sent it (it may repeat the last
    // frame). The switch first, then the count: see `has_gone_dark`.
    output.set_blackout(true);
    let mark = output.frames_sent();
    let ended = Instant::now();
    while ended.elapsed() < DARK_WAIT && !output.has_gone_dark(mark) {
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("Terminé : {} images envoyées au boîtier, {} panne(s) en route.", output.frames_sent(), output.failures());
    Ok(())
}

/// The protocols `--protocole` takes: every family softlight drives.
fn protocol_keys() -> String {
    Family::ALL.iter().filter(|f| f.supported()).map(|f| f.key()).collect::<Vec<_>>().join(", ")
}

/// Universe 1 with `levels` set (channels outside 1..=512 are left out).
/// Every channel the chase lights counts as an intensity, so the light cut
/// at the end turns it off.
fn frame(levels: &[(u16, u8)]) -> Frames {
    let mut universe = UniverseFrame::new(UNIVERSE);
    for &(channel, value) in levels {
        // Channels were checked by the caller; a wrong one is simply not set.
        let _ = universe.levels.set(channel, value);
        universe.intensities.insert(channel);
    }
    Frames { universes: vec![universe] }
}

/// The box thread's state, in French, for the terminal.
fn describe(state: &UsbState) -> String {
    match state {
        UsbState::Opening => "ouverture du boîtier…".to_owned(),
        UsbState::Sending => "envoi en cours".to_owned(),
        UsbState::Waiting(why) => format!("en attente : {why} (nouvel essai chaque seconde)"),
        UsbState::Stopped => "envoi arrêté tout seul : relance la commande".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_softlight_drives_can_be_asked_for() {
        let keys = protocol_keys();
        assert!(keys.contains("open-dmx") && keys.contains("pro") && keys.contains("sunlite"), "{keys}");
        assert!(!keys.contains("nicolaudie"), "never driven");
    }
}
