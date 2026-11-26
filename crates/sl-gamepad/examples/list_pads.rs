//! Lists the gamepads this computer shows, without a window: what gilrs
//! sees (name, vendor and product, mapping) and the Sony pads the HID
//! layer sees, then three seconds of what they send. Run by hand:
//! `cargo run -p sl-gamepad --example list_pads`.

#![allow(clippy::print_stdout)]

use std::time::{Duration, Instant};

fn main() {
    let mut gilrs = match gilrs::Gilrs::new() {
        Ok(g) => g,
        Err(gilrs::Error::NotImplemented(g)) => {
            println!("gilrs : pas de prise en charge sur ce système");
            g
        }
        Err(e) => {
            println!("gilrs : erreur {e}");
            return;
        }
    };
    // Connections are reported as events at first.
    let until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < until {
        while gilrs.next_event().is_some() {}
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("--- gilrs ---");
    for (id, pad) in gilrs.gamepads() {
        println!(
            "{id}: « {} » os « {} » vid {:04x?} pid {:04x?} connecté {} mapping {:?} uuid {:02x?}",
            pad.name(),
            pad.os_name(),
            pad.vendor_id(),
            pad.product_id(),
            pad.is_connected(),
            pad.mapping_source(),
            pad.uuid()
        );
    }
    println!("--- hidapi (Sony 054c) ---");
    match hidapi::HidApi::new() {
        Ok(api) => {
            for d in api.device_list().filter(|d| d.vendor_id() == 0x054c) {
                println!("{:04x}:{:04x} « {} » bus {:?} usage {:x}/{:x} interface {}", d.vendor_id(), d.product_id(), d.product_string().unwrap_or("?"), d.bus_type(), d.usage_page(), d.usage(), d.interface_number());
            }
        }
        Err(e) => println!("hidapi : erreur {e}"),
    }
    println!("--- 3 s d'événements gilrs ---");
    let until = Instant::now() + Duration::from_secs(3);
    let mut count = 0;
    while Instant::now() < until {
        while let Some(event) = gilrs.next_event() {
            count += 1;
            if count <= 20 {
                println!("{:?}", event.event);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("{count} événement(s)");
    drop(gilrs);
    println!("--- 3 s avec le hub de softlight ---");
    let hub = match sl_gamepad::Hub::start() {
        Ok(hub) => hub,
        Err(e) => {
            println!("{e}");
            return;
        }
    };
    let mut tracker = sl_gamepad::Tracker::default();
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        hub.drain(1024, &mut |incoming| {
            for edge in tracker.apply(incoming) {
                println!("{edge:?}");
            }
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    for pad in tracker.pads() {
        println!("{:?} « {} » {:?} gauche {:?} droite {:?}", pad.id, pad.info.name, pad.info.source, pad.state.stick(sl_gamepad::Stick::Left), pad.state.stick(sl_gamepad::Stick::Right));
    }
    println!("problèmes : {:?} ; perdus : {}", hub.problems(), hub.dropped());
}
