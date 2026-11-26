//! `sl-test usb-sonde`: describes one USB device without sending it
//! anything (`sl_usbdmx::probe`: descriptors, strings, driver, whether
//! softlight could open it, and with `--ezusb` whether its chip is a
//! Cypress EZ-USB). The device is chosen by its number in `sl-test usb`,
//! or by its USB numbers even when softlight does not recognise it. The
//! report is printed, and written to a file when asked. Runs once, on the
//! main thread.

use std::path::Path;

use sl_usbdmx::UsbError;
use sl_usbdmx::probe::{self, Wanted};

/// Prints (and writes to `file`) the report on the device chosen by
/// `boitier` or by `vid` and `pid`.
pub fn run(boitier: Option<usize>, numbers: (Option<u16>, Option<u16>), ezusb: bool, file: Option<&Path>) -> Result<(), String> {
    let wanted = wanted(boitier, numbers)?;
    let lines = probe::probe(&wanted, ezusb).map_err(|e| match e {
        UsbError::Absent => format!("aucun appareil {} n'est branché (« sl-test usb » liste les boîtiers reconnus)", label(&wanted)),
        other => other.to_string(),
    })?;
    for line in &lines {
        println!("{line}");
    }
    if let Some(path) = file {
        let text = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
        std::fs::write(path, text).map_err(|e| format!("le rapport n'a pas pu être écrit dans {} : {e}", path.display()))?;
        println!("Rapport écrit dans {}", path.display());
    }
    Ok(())
}

/// The device the options designate: a box of the listing, or numbers.
fn wanted(boitier: Option<usize>, numbers: (Option<u16>, Option<u16>)) -> Result<Wanted, String> {
    match (boitier, numbers) {
        (Some(which), (None, None)) => {
            let listing = sl_usbdmx::list()?;
            let found = which.checked_sub(1).and_then(|i| listing.boxes.get(i)).ok_or_else(|| format!("pas de boîtier n° {which} : « sl-test usb » les liste"))?;
            Ok(Wanted::Box(found.id.clone()))
        }
        (None, (Some(vendor), Some(product))) => Ok(Wanted::Numbers { vendor, product }),
        _ => Err("donne soit --boitier N (son numéro dans « sl-test usb »), soit --vid et --pid ensemble (en hexadécimal : --vid 0962 --pid 1000)".to_owned()),
    }
}

/// "USB 0962:1000" for the error message.
fn label(wanted: &Wanted) -> String {
    match wanted {
        Wanted::Box(id) => id.label(),
        Wanted::Numbers { vendor, product } => format!("USB {vendor:04X}:{product:04X}"),
    }
}

/// A USB number written in hexadecimal, as Windows and Zadig show it:
/// "0962", "0x0962".
pub fn parse_hex(text: &str) -> Result<u16, String> {
    let digits = text.trim();
    let digits = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).unwrap_or(digits);
    u16::from_str_radix(digits, 16).map_err(|_| format!("« {text} » n'est pas un numéro USB en hexadécimal (par exemple 0962)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_numbers_are_read_in_hexadecimal() {
        assert_eq!(parse_hex("0962"), Ok(0x0962));
        assert_eq!(parse_hex("0x1000"), Ok(0x1000));
        assert_eq!(parse_hex(" 2001 "), Ok(0x2001));
        assert_eq!(parse_hex("FFFF"), Ok(0xFFFF));
        assert!(parse_hex("10000").is_err(), "more than 16 bits");
        assert!(parse_hex("SIUDI").is_err());
        assert!(parse_hex("").is_err());
    }

    #[test]
    fn a_device_is_chosen_one_way_only() {
        assert_eq!(wanted(None, (Some(0x0962), Some(0x1000))), Ok(Wanted::Numbers { vendor: 0x0962, product: 0x1000 }));
        assert!(wanted(None, (None, None)).is_err(), "nothing chosen");
        assert!(wanted(None, (Some(0x0962), None)).is_err(), "a maker number alone");
        assert!(wanted(Some(1), (Some(0x0962), Some(0x1000))).is_err(), "both ways at once");
        assert_eq!(label(&Wanted::Numbers { vendor: 0x0962, product: 0x1000 }), "USB 0962:1000");
    }
}
