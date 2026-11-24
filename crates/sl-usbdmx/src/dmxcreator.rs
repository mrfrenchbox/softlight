//! DMXCreator 512 Basic (USB to XLR cable): two OUT endpoints, from OLA
//! `DMXCreator512Basic.cpp` and a capture of the maker's software. One
//! update is a 6-byte header on endpoint 1, then slots 1-256 and 257-512 as
//! two 256-byte transfers on endpoint 2. The cable makes the DMX signal
//! itself from the last update, so it is sent when something changed (and
//! again every few seconds). No source shows the endpoints' type (OLA's
//! bulk calls would also work on interrupt endpoints under Linux), so it
//! is read from the device (`raw_usb::OutPipe`). A stalled transfer is
//! cleared and sent once more (OLA treats stalls as harmless here).
//!
//! Raw USB (`raw_usb.rs`): WinUSB from Zadig on Windows, nothing on macOS.
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window: an update is three transfers of at most `TIMEOUT` each
//! (twice that for one the cable stalled).

use std::time::{Duration, Instant};

use sl_dmx::{DMX_SLOTS, DmxFrame};

use crate::driver::{Driver, UsbError};
use crate::family::Family;
use crate::raw_usb::OutPipe;
use crate::{BoxId, raw_usb};

/// Header announcing both halves of the universe (OLA always sends both).
const HEADER: [u8; 6] = [0x80, 0x01, 0x00, 0x00, 0x00, 0x02];
const HEADER_ENDPOINT: u8 = 0x01;
const DATA_ENDPOINT: u8 = 0x02;
const HALF: usize = DMX_SLOTS / 2;
/// OLA gives a transfer 50 ms; softlight doubles it as margin for a busy
/// USB bus or an interrupt endpoint polled slowly, since a transfer that
/// runs out closes the box until it is opened again a second later.
const TIMEOUT: Duration = Duration::from_millis(100);
const PERIOD: Duration = Duration::from_millis(25);
const FULL_EVERY: Duration = Duration::from_secs(2);

pub struct DmxCreator {
    header: OutPipe,
    data: OutPipe,
    _interface: nusb::Interface,
    sent: Option<[u8; DMX_SLOTS]>,
    full_at: Instant,
}

impl std::fmt::Debug for DmxCreator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DmxCreator")
    }
}

pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let device = raw_usb::open(id, Family::DmxCreator)?;
    let interface = raw_usb::claim(&device, 0)?;
    let header = OutPipe::open(&device, &interface, HEADER_ENDPOINT, HEADER.len())?;
    let data = OutPipe::open(&device, &interface, DATA_ENDPOINT, HALF)?;
    Ok(Box::new(DmxCreator { header, data, _interface: interface, sent: None, full_at: Instant::now() }))
}

impl Driver for DmxCreator {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        let slots = frame.slots();
        let due = self.full_at.elapsed() >= FULL_EVERY;
        if port != 0 || (!due && self.sent.as_ref() == Some(slots)) {
            return Ok(());
        }
        let result = self
            .header
            .send(&HEADER, TIMEOUT)
            .and_then(|()| self.data.send(&slots[..HALF], TIMEOUT))
            .and_then(|()| self.data.send(&slots[HALF..], TIMEOUT));
        match result {
            Ok(()) => {
                self.sent = Some(*slots);
                if due {
                    self.full_at = Instant::now();
                }
                Ok(())
            }
            Err(e) => {
                self.sent = None;
                Err(e)
            }
        }
    }

    fn period(&self) -> Duration {
        PERIOD
    }
}
