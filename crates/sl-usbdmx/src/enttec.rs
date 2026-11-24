//! Boxes speaking the ENTTEC Pro protocol (`pro.rs`) through a serial
//! port: ENTTEC DMX USB Pro and Pro Mk2, DMXIS, the DMXking ultraDMX
//! family, the Eurolite USB-DMX512 PRO (Microchip, USB CDC port) and PRO
//! MK2 (FTDI). Each frame is one 518-byte message; the box makes the DMX
//! signal itself and repeats the last frame, at 40 frames a second at most.
//!
//! DMXking boxes are asked what they are before the first frame, as OLA
//! and QLC+ do (QLC+ `enttecdmxusbpro.cpp`, `detectDMXKingDevice`):
//! - an FTDI DMXking answers labels 77 (maker) and 78 (device). The
//!   ultraDMX Pro (device 2) takes label 6 as one universe on its four XLR
//!   sockets ("4 isolated DMX outputs all of the same universe", OLA wiki,
//!   UltraDMX Pro), labels 100 and 101 as one universe per pair. softlight
//!   sends label 6 until a second universe is routed to the box, then 100
//!   and 101 while the box stays open: an output that loses its universe
//!   then keeps its light-cut look, as on every box. The engine says which
//!   outputs a frame writes before writing them ([`Driver::begin_frame`]),
//!   so the first frame with two universes already uses 100 and 101;
//!   without that word, the switch happens at the first write to output 2;
//! - the ultraDMX MAX (its own numbers) answers labels 99 (port count) and
//!   113 (port directions: a set bit is an input); each output port takes
//!   its frames on label 100 + port. Without an answer, its two ports.
//!
//! What a DMXking said is kept for the listing (`probed_outputs`), which
//! then offers its outputs. ENTTEC boxes are never asked anything: any
//! request but labels 3 and 6 would switch their port to input.
//!
//! The Eurolite USB-DMX512 PRO without a COM port (Windows without
//! Eurolite's unsigned driver) can be reached through WinUSB instead: one
//! bulk transfer of the same message per frame, as OLA does.
//!
//! Called on the box's own thread (sl-engine `usb_output.rs`), never from
//! the window. Opening waits up to 200 ms per question a DMXking leaves
//! unanswered (two questions); a frame is one write, which gives up after
//! `serial::WRITE_TIMEOUT`.

use std::io::Write;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serialport::SerialPort;
use sl_dmx::DmxFrame;

use crate::driver::{Driver, UsbError};
use crate::family::{self, Family};
use crate::pro::{self, DMX_MESSAGE_LEN, Parser, Reply};
use crate::raw_usb::{self, OutPipe};
use crate::{BoxId, names, serial};

/// One frame every 25 ms: the boxes output at most 40 frames a second.
const PERIOD: Duration = Duration::from_millis(25);
/// How long a box may take to answer a question (OLA waits 200 ms).
const ANSWER_WITHIN: Duration = Duration::from_millis(200);
/// One read while waiting for an answer.
const ANSWER_STEP: Duration = Duration::from_millis(20);
/// DMXking's ESTA manufacturer id, in their label 77 answer.
const DMXKING: u16 = 0x6A6B;
/// DMXking device id of the ultraDMX Pro (two outputs on labels 100, 101).
const ULTRADMX_PRO: u16 = 0x0002;
/// Label 99 (DMXking MAX): how many DMX ports the box has.
const GET_PORT_COUNT: u8 = 0x63;
/// Label 113 (DMXking MAX): each port's direction, bit n set when port n
/// is an input (QLC+ `parsePortFlags`).
const GET_PORT_DIRECTIONS: u8 = 0x71;
/// The ultraDMX MAX's ports, when it does not say.
const MAX_PORTS_KNOWN: u8 = 2;
/// Most outputs softlight drives on one box (sl-engine `MAX_PORTS`).
const MOST_OUTPUTS: u8 = 4;
/// The Eurolite USB-DMX512 PRO's numbers (Microchip).
const EUROLITE_PRO: (u16, u16) = (0x04D8, 0xFA63);
/// The DMXking ultraDMX MAX's numbers (NXP).
const ULTRADMX_MAX: (u16, u16) = (0x1FC9, 0x0094);

/// Where the messages go.
enum Link {
    Serial(Box<dyn SerialPort>),
    /// Eurolite PRO through WinUSB: its endpoint, interface kept claimed.
    Bulk { pipe: OutPipe, _interface: nusb::Interface },
}

/// The label each output's frames are sent with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Labels {
    /// Each output's own label: 6 on a box with one output, 100 + port on
    /// a DMXking with several.
    own: Vec<u8>,
    /// ultraDMX Pro: label 6 on the first output until another output is
    /// sent to (see the module doc).
    single_until_split: bool,
}

impl Labels {
    /// One output, label 6.
    fn single() -> Self {
        Self { own: vec![pro::SEND_DMX], single_until_split: false }
    }

    /// The label for output `port`; `None` for an output the box does not
    /// have: such a route gets nothing, and the listing, which shows the
    /// outputs the box said it has, lets the Interfaces view say so.
    fn label(&mut self, port: u8) -> Option<u8> {
        let own = *self.own.get(usize::from(port))?;
        if port > 0 {
            self.single_until_split = false;
        }
        Some(if self.single_until_split { pro::SEND_DMX } else { own })
    }

    /// The outputs the coming frame writes (bit n: output n): a second
    /// output switches to one label per output before the first write.
    fn begin_frame(&mut self, outputs: u8) {
        if outputs & !1 != 0 {
            self.single_until_split = false;
        }
    }

    fn outputs(&self) -> u8 {
        u8::try_from(self.own.len()).unwrap_or(u8::MAX)
    }
}

pub struct ProBox {
    link: Link,
    labels: Labels,
    message: [u8; DMX_MESSAGE_LEN],
}

impl std::fmt::Debug for ProBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProBox").field("labels", &self.labels).finish_non_exhaustive()
    }
}

/// Whether box `id` can be driven without a serial port (the Eurolite PRO,
/// through WinUSB).
#[must_use]
pub fn reachable_without_port(id: &BoxId) -> bool {
    (id.vendor, id.product) == EUROLITE_PRO
}

/// Opens box `id`: found among the USB devices, then through its serial
/// port (or WinUSB for a Eurolite PRO without one). A DMXking is asked
/// about its outputs first.
pub fn open(id: &BoxId) -> Result<Box<dyn Driver>, UsbError> {
    let found = serial::find(id, Family::Pro)?;
    let path = match found.port {
        Some(path) => path,
        None if reachable_without_port(id) => return open_bulk(&found.usb, &serial::no_port_hint(id)),
        None => return Err(UsbError::NoAccess(serial::no_port_hint(id))),
    };
    let dmxking = family::is_dmxking(&names::maker(&found.usb), found.usb.product_string().unwrap_or_default());
    let max = (id.vendor, id.product) == ULTRADMX_MAX;
    let mut port = serial::open(&path, serial::DMX_LINE)?;
    let labels = if dmxking || max { ask_outputs(port.as_mut(), &path, id, max)? } else { Labels::single() };
    Ok(Box::new(ProBox { link: Link::Serial(port), labels, message: [0; DMX_MESSAGE_LEN] }))
}

/// The Eurolite PRO through WinUSB, when it has no COM port (`no_port`:
/// what to do for it to get one).
fn open_bulk(usb: &nusb::DeviceInfo, no_port: &str) -> Result<Box<dyn Driver>, UsbError> {
    let device = raw_usb::open_found(usb).map_err(|e| match e {
        // Either way out works on Windows: the maker's driver or WinUSB.
        UsbError::NoAccess(_) if cfg!(windows) => UsbError::NoAccess(format!("{no_port}, ou bien {}", raw_usb::ZADIG_HINT)),
        other => other,
    })?;
    let (number, address, _) = raw_usb::bulk_out(&device).ok_or_else(|| UsbError::Io("ne s'ouvre pas : aucune sortie USB".to_owned()))?;
    let interface = raw_usb::claim(&device, number)?;
    let pipe = OutPipe::bulk(&interface, address, DMX_MESSAGE_LEN)?;
    Ok(Box::new(ProBox { link: Link::Bulk { pipe, _interface: interface }, labels: Labels::single(), message: [0; DMX_MESSAGE_LEN] }))
}

/// Asks a DMXking about its outputs, with short reads while waiting for
/// the answers, then back to normal writes.
fn ask_outputs(port: &mut dyn SerialPort, path: &str, id: &BoxId, max: bool) -> Result<Labels, UsbError> {
    port.set_timeout(ANSWER_STEP).map_err(|e| serial::not_opened(path, &e))?;
    let labels = if max { ask_max(port, id) } else { Ok(ask_ftdi_dmxking(port, id)) };
    port.set_timeout(serial::WRITE_TIMEOUT).map_err(|e| serial::not_opened(path, &e))?;
    labels
}

/// An FTDI DMXking: labels 77 then 78.
fn ask_ftdi_dmxking(port: &mut dyn SerialPort, id: &BoxId) -> Labels {
    let maker = ask(port, pro::GET_MANUFACTURER).as_deref().and_then(le_u16);
    let device = if maker == Some(DMXKING) { ask(port, pro::GET_DEVICE).as_deref().and_then(le_u16) } else { None };
    let Some(labels) = dmxking_labels(maker, device) else { return Labels::single() };
    remember(id, labels.outputs());
    labels
}

/// The ultraDMX MAX: labels 99 then 113.
fn ask_max(port: &mut dyn SerialPort, id: &BoxId) -> Result<Labels, UsbError> {
    let count = ask(port, GET_PORT_COUNT).and_then(|d| d.first().copied());
    let directions = ask(port, GET_PORT_DIRECTIONS).as_deref().and_then(directions);
    let own = max_labels(count, directions);
    if count.is_some() || directions.is_some() {
        remember(id, u8::try_from(own.len()).unwrap_or(u8::MAX));
    }
    if own.is_empty() {
        return Err(UsbError::NoAccess("toutes ses sorties sont réglées en entrée : règle-en une en sortie avec l'outil de configuration de DMXking".to_owned()));
    }
    Ok(Labels { own, single_until_split: false })
}

/// The outputs of an FTDI DMXking from its answers to labels 77 (maker
/// id) and 78 (device id); `None` when it did not say it is a DMXking.
fn dmxking_labels(maker: Option<u16>, device: Option<u16>) -> Option<Labels> {
    if maker != Some(DMXKING) {
        return None;
    }
    if device != Some(ULTRADMX_PRO) {
        return Some(Labels::single());
    }
    Some(Labels { own: vec![pro::SEND_DMX_PORT_A, pro::SEND_DMX_PORT_A + 1], single_until_split: true })
}

/// The ultraDMX MAX's outputs from its answers to labels 99 (port count)
/// and 113 (direction bits): every port that is not an input, on label
/// 100 + port. Without a count, its two ports; without directions, all
/// of them outputs.
fn max_labels(count: Option<u8>, directions: Option<u8>) -> Vec<u8> {
    let count = count.map_or(MAX_PORTS_KNOWN, |n| n.clamp(1, MOST_OUTPUTS));
    (0..count).filter(|p| directions.is_none_or(|d| d & (1 << p) == 0)).map(|p| pro::SEND_DMX_PORT_A + p).collect()
}

/// A little-endian 16-bit id at the start of an answer (QLC+ reads the
/// ESTA id and the device id this way).
fn le_u16(data: &[u8]) -> Option<u16> {
    let bytes: [u8; 2] = data.get(..2)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

/// The direction bits from a label 113 answer: its first byte, from an
/// answer of four bytes at least, as QLC+ reads it (`parsePortFlags`).
fn directions(data: &[u8]) -> Option<u8> {
    data.first().copied().filter(|_| data.len() >= 4)
}

/// Sends request `label` and waits for the answer with the same label.
fn ask(port: &mut dyn SerialPort, label: u8) -> Option<Vec<u8>> {
    let request = pro::request(label, &[])?;
    port.write_all(&request).ok()?;
    let mut parser = Parser::default();
    let mut buf = [0_u8; 64];
    let until = Instant::now() + ANSWER_WITHIN;
    while Instant::now() < until {
        // A read that times out returns an error: keep waiting until the
        // end. Any other error (the box unplugged) ends the question at
        // once instead of spinning on it.
        let n = match port.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
            Err(_) => return None,
        };
        if let Some(Reply { data, .. }) = parser.feed(&buf[..n]).into_iter().find(|r| r.label == label) {
            return Some(data);
        }
    }
    None
}

/// What each DMXking said of its outputs when last opened.
static PROBED: Mutex<Vec<(BoxId, u8)>> = Mutex::new(Vec::new());

fn probed() -> MutexGuard<'static, Vec<(BoxId, u8)>> {
    // A panic elsewhere while holding it leaves the list usable.
    PROBED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn remember(id: &BoxId, outputs: u8) {
    let mut probed = probed();
    probed.retain(|(known, _)| known != id);
    probed.push((id.clone(), outputs));
}

/// How many outputs DMXking box `id` said it has when it was last opened
/// (`None`: not asked since softlight started), for the listing.
#[must_use]
pub fn probed_outputs(id: &BoxId) -> Option<u8> {
    probed().iter().find(|(known, _)| known == id).map(|(_, outputs)| *outputs)
}

impl Driver for ProBox {
    fn send(&mut self, port: u8, frame: &DmxFrame) -> Result<(), UsbError> {
        let Some(label) = self.labels.label(port) else { return Ok(()) };
        pro::dmx_message(label, frame, &mut self.message);
        match &mut self.link {
            Link::Serial(serial) => serial.write_all(&self.message).map_err(UsbError::from),
            Link::Bulk { pipe, .. } => pipe.send(&self.message, serial::WRITE_TIMEOUT),
        }
    }

    fn period(&self) -> Duration {
        PERIOD
    }

    fn ports(&self) -> u8 {
        self.labels.outputs()
    }

    fn begin_frame(&mut self, outputs: u8) {
        self.labels.begin_frame(outputs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ultradmx_pro_sends_label_6_until_a_second_universe_is_routed() {
        let mut labels = dmxking_labels(Some(DMXKING), Some(ULTRADMX_PRO)).unwrap();
        assert_eq!(labels.outputs(), 2);
        assert_eq!(labels.label(0), Some(0x06), "one universe on all four XLR outputs");
        assert_eq!(labels.label(0), Some(0x06));
        assert_eq!(labels.label(1), Some(0x65), "XLR outputs 3-4");
        assert_eq!(labels.label(0), Some(0x64), "XLR outputs 1-2, from then on");
    }

    #[test]
    fn an_ultradmx_pro_told_both_outputs_are_used_never_sends_label_6() {
        // Label 6 would put output 1's universe on XLR outputs 3-4 for a
        // frame before label 101 arrives.
        let mut labels = dmxking_labels(Some(DMXKING), Some(ULTRADMX_PRO)).unwrap();
        labels.begin_frame(0b11);
        assert_eq!((labels.label(0), labels.label(1)), (Some(0x64), Some(0x65)));
        let mut single = dmxking_labels(Some(DMXKING), Some(ULTRADMX_PRO)).unwrap();
        single.begin_frame(0b01);
        assert_eq!(single.label(0), Some(0x06), "output 1 alone: one universe on all four XLR outputs");
    }

    #[test]
    fn a_box_that_is_not_a_two_output_dmxking_has_one_output_on_label_6() {
        assert_eq!(dmxking_labels(None, None), None, "no answer: not a DMXking");
        assert_eq!(dmxking_labels(Some(0x454E), Some(ULTRADMX_PRO)), None, "another maker");
        let mut micro = dmxking_labels(Some(DMXKING), Some(3)).unwrap();
        assert_eq!((micro.outputs(), micro.label(0), micro.label(1)), (1, Some(0x06), None), "a route to a second output gets nothing");
    }

    #[test]
    fn an_ultradmx_max_drives_its_output_ports_on_their_own_labels() {
        assert_eq!(max_labels(Some(2), Some(0b00)), vec![0x64, 0x65]);
        assert_eq!(max_labels(Some(2), Some(0b01)), vec![0x65], "port 1 set as an input");
        assert_eq!(max_labels(None, None), vec![0x64, 0x65], "no answer: its two ports");
        assert_eq!(max_labels(Some(9), None).len(), 4, "never more outputs than the engine drives");
        assert!(max_labels(Some(2), Some(0b11)).is_empty(), "every port an input");
    }

    #[test]
    fn dmxking_answers_are_read_as_qlcplus_reads_them() {
        assert_eq!(le_u16(&[0x6B, 0x6A, b'D']), Some(DMXKING), "the ESTA id first, low byte first");
        assert_eq!(le_u16(&[0x6B]), None);
        assert_eq!(directions(&[0b10, 0, 0, 0]), Some(0b10));
        assert_eq!(directions(&[0b10]), None, "QLC+ reads four bytes or nothing");
    }
}
