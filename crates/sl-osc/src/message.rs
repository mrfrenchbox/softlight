//! The OSC messages of softlight, and what is accepted from the network.
//!
//! | Address | Arguments | Meaning |
//! |---|---|---|
//! | `/softlight/tempo` | one number, 20 to 300 | the tempo, in BPM |
//! | `/softlight/scene` | one whole number, 1 and up | launch that scene |
//! | `/softlight/scene/N` | none, or a button: 0 is let go | launch scene N |
//! | `/softlight/color` | three numbers (a fourth is ignored) | the main colour |
//! | `/softlight/downbeat` | the same | this is the first beat of the bar |
//!
//! Colour numbers: decimals are 0 to 1 (MadMapper's way), whole numbers
//! 0 to 255; a colour argument (RGBA) also works. Bundles are read
//! message by message. Anything else (another address, a wrong number of
//! arguments, a value that is not a number, a tempo out of range, a
//! scene 0) is ignored: a stray packet never changes the show. A decimal
//! colour out of 0 to 1 is brought back into it.

use rosc::{OscMessage, OscPacket, OscType};

/// The slowest and fastest tempo accepted, in BPM (`Show::bpm`'s range).
pub const BPM_MIN: f32 = 20.0;
/// See [`BPM_MIN`].
pub const BPM_MAX: f32 = 300.0;
/// The highest scene number accepted.
pub const SCENE_MAX: i64 = 9999;
/// A packet longer than this is not read (a real message is a few dozen
/// bytes): it also bounds how deep bundles can nest.
pub const PACKET_MAX: usize = 2048;
/// Messages read from one packet at most.
pub const EVENTS_PER_PACKET: usize = 32;

/// The root of every address.
const ROOT: &str = "/softlight";

/// What an OSC message asks softlight, or what softlight tells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The tempo, in BPM, within [`BPM_MIN`] and [`BPM_MAX`].
    Tempo(f32),
    /// A scene, counted from 0 (the message counts from 1).
    Scene(usize),
    /// The main colour, red, green, blue.
    Color([u8; 3]),
    /// The moment is the first beat of the bar.
    Downbeat,
}

/// The messages `packet` holds that softlight understands; nothing for a
/// damaged or oversized packet.
#[must_use]
pub fn decode(packet: &[u8]) -> Vec<Event> {
    let mut events = Vec::new();
    if packet.len() > PACKET_MAX {
        return events;
    }
    if let Ok((_, parsed)) = rosc::decoder::decode_udp(packet) {
        collect(&parsed, &mut events);
    }
    events
}

/// Adds what `packet` holds, up to the limit.
fn collect(packet: &OscPacket, events: &mut Vec<Event>) {
    match packet {
        OscPacket::Message(message) => {
            if events.len() < EVENTS_PER_PACKET
                && let Some(event) = understand(message)
            {
                events.push(event);
            }
        }
        OscPacket::Bundle(bundle) => {
            for inner in &bundle.content {
                collect(inner, events);
            }
        }
    }
}

/// What one message means, if anything.
fn understand(message: &OscMessage) -> Option<Event> {
    let rest = message.addr.strip_prefix(ROOT)?;
    let args = message.args.as_slice();
    match rest {
        "/tempo" => tempo(args),
        "/scene" => scene_number(args.first()?),
        "/color" => color(args),
        // A button says 1 when pressed and 0 when let go: once is enough.
        "/downbeat" => (!let_go(args)).then_some(Event::Downbeat),
        _ if let_go(args) => None,
        other => {
            let number = other.strip_prefix("/scene/")?;
            let number: i64 = number.parse().ok()?;
            scene_index(number)
        }
    }
}

/// Whether `args` are those of a button let go.
fn let_go(args: &[OscType]) -> bool {
    args.first().is_some_and(|arg| matches!(arg, OscType::Bool(false)) || number(arg) == Some(0.0))
}

/// A number argument, as a decimal; not a number is `None`.
fn number(arg: &OscType) -> Option<f64> {
    #[allow(clippy::cast_precision_loss)] // a tempo or a colour: small numbers
    match arg {
        OscType::Float(v) => Some(f64::from(*v)),
        OscType::Double(v) => Some(*v),
        OscType::Int(v) => Some(f64::from(*v)),
        OscType::Long(v) => Some(*v as f64),
        _ => None,
    }
    .filter(|v| v.is_finite())
}

/// `/softlight/tempo`: one number within the range.
fn tempo(args: &[OscType]) -> Option<Event> {
    let bpm = number(args.first()?)?;
    #[allow(clippy::cast_possible_truncation)] // within 20 to 300
    (f64::from(BPM_MIN)..=f64::from(BPM_MAX)).contains(&bpm).then_some(Event::Tempo(bpm as f32))
}

/// `/softlight/scene`: a whole number, from 1.
fn scene_number(arg: &OscType) -> Option<Event> {
    let value = number(arg)?;
    if value.fract() != 0.0 || !(1.0..=SCENE_MAX as f64).contains(&value) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)] // whole, within 1 to 9999
    scene_index(value as i64)
}

/// The scene numbered `number` (from 1), within the limit.
fn scene_index(number: i64) -> Option<Event> {
    if !(1..=SCENE_MAX).contains(&number) {
        return None;
    }
    usize::try_from(number - 1).ok().map(Event::Scene)
}

/// `/softlight/color`: three numbers, or one colour.
fn color(args: &[OscType]) -> Option<Event> {
    if let [OscType::Color(c)] = args {
        return Some(Event::Color([c.red, c.green, c.blue]));
    }
    let [r, g, b, ..] = args else { return None };
    Some(Event::Color([channel(r)?, channel(g)?, channel(b)?]))
}

/// One colour channel: a decimal is 0 to 1, a whole number 0 to 255.
fn channel(arg: &OscType) -> Option<u8> {
    let value = match arg {
        OscType::Float(_) | OscType::Double(_) => number(arg)?.clamp(0.0, 1.0) * 255.0,
        OscType::Int(_) | OscType::Long(_) => number(arg)?.clamp(0.0, 255.0),
        _ => return None,
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 255
    Some(value.round() as u8)
}

/// The packet that tells `event`.
#[must_use]
pub fn encode(event: &Event) -> Vec<u8> {
    let (address, args) = match event {
        Event::Tempo(bpm) => ("/tempo", vec![OscType::Float(*bpm)]),
        Event::Scene(index) => ("/scene", vec![OscType::Int(i32::try_from(index + 1).unwrap_or(i32::MAX))]),
        Event::Color([r, g, b]) => ("/color", [r, g, b].map(|c| OscType::Float(f32::from(*c) / 255.0)).to_vec()),
        Event::Downbeat => ("/downbeat", Vec::new()),
    };
    let message = OscMessage { addr: format!("{ROOT}{address}"), args };
    // Only fails for strings the protocol cannot hold: ours are fixed.
    rosc::encoder::encode(&OscPacket::Message(message)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosc::{OscBundle, OscTime};

    fn packet(addr: &str, args: Vec<OscType>) -> Vec<u8> {
        rosc::encoder::encode(&OscPacket::Message(OscMessage { addr: addr.to_owned(), args })).unwrap()
    }

    #[test]
    fn what_softlight_sends_it_reads_back() {
        for event in [Event::Tempo(128.5), Event::Scene(0), Event::Scene(41), Event::Color([255, 128, 0]), Event::Downbeat] {
            assert_eq!(decode(&encode(&event)), vec![event]);
        }
    }

    #[test]
    fn the_tempo_is_taken_in_range_in_any_number_type() {
        assert_eq!(decode(&packet("/softlight/tempo", vec![OscType::Float(120.0)])), vec![Event::Tempo(120.0)]);
        assert_eq!(decode(&packet("/softlight/tempo", vec![OscType::Int(90)])), vec![Event::Tempo(90.0)]);
        assert_eq!(decode(&packet("/softlight/tempo", vec![OscType::Double(300.0)])), vec![Event::Tempo(300.0)]);
    }

    #[test]
    fn a_tempo_out_of_range_or_not_a_number_is_ignored() {
        for arg in [OscType::Float(0.0), OscType::Float(19.9), OscType::Float(301.0), OscType::Float(f32::NAN), OscType::Float(f32::INFINITY), OscType::Int(-5), OscType::String("120".into())] {
            assert!(decode(&packet("/softlight/tempo", vec![arg])).is_empty());
        }
        assert!(decode(&packet("/softlight/tempo", vec![])).is_empty());
    }

    #[test]
    fn scenes_count_from_one_and_are_bounded() {
        assert_eq!(decode(&packet("/softlight/scene", vec![OscType::Int(1)])), vec![Event::Scene(0)]);
        assert_eq!(decode(&packet("/softlight/scene", vec![OscType::Float(3.0)])), vec![Event::Scene(2)]);
        assert_eq!(decode(&packet("/softlight/scene/4", vec![])), vec![Event::Scene(3)]);
        for arg in [OscType::Int(0), OscType::Int(-1), OscType::Int(10_000), OscType::Float(2.5), OscType::Float(f32::NAN)] {
            assert!(decode(&packet("/softlight/scene", vec![arg])).is_empty());
        }
        assert!(decode(&packet("/softlight/scene/0", vec![])).is_empty());
        assert!(decode(&packet("/softlight/scene/abc", vec![])).is_empty());
        assert!(decode(&packet("/softlight/scene/99999999999999999999", vec![])).is_empty());
    }

    #[test]
    fn a_button_counts_when_pressed_not_when_let_go() {
        for pressed in [vec![], vec![OscType::Float(1.0)], vec![OscType::Int(127)], vec![OscType::Bool(true)], vec![OscType::String("go".into())]] {
            assert_eq!(decode(&packet("/softlight/scene/4", pressed.clone())), vec![Event::Scene(3)]);
            assert_eq!(decode(&packet("/softlight/downbeat", pressed)), vec![Event::Downbeat]);
        }
        for let_go in [OscType::Float(0.0), OscType::Int(0), OscType::Bool(false)] {
            assert!(decode(&packet("/softlight/scene/4", vec![let_go.clone()])).is_empty());
            assert!(decode(&packet("/softlight/downbeat", vec![let_go])).is_empty());
        }
    }

    #[test]
    fn colours_are_decimals_0_to_1_or_whole_numbers_0_to_255() {
        let floats = vec![OscType::Float(1.0), OscType::Float(0.5), OscType::Float(0.0)];
        assert_eq!(decode(&packet("/softlight/color", floats)), vec![Event::Color([255, 128, 0])]);
        let ints = vec![OscType::Int(10), OscType::Int(20), OscType::Int(30)];
        assert_eq!(decode(&packet("/softlight/color", ints)), vec![Event::Color([10, 20, 30])]);
        let wild = vec![OscType::Float(7.0), OscType::Int(900), OscType::Float(-3.0)];
        assert_eq!(decode(&packet("/softlight/color", wild)), vec![Event::Color([255, 255, 0])]);
        let rgba = vec![OscType::Color(rosc::OscColor { red: 1, green: 2, blue: 3, alpha: 4 })];
        assert_eq!(decode(&packet("/softlight/color", rgba)), vec![Event::Color([1, 2, 3])]);
        let four = vec![OscType::Float(0.0), OscType::Float(0.0), OscType::Float(1.0), OscType::Float(0.3)];
        assert_eq!(decode(&packet("/softlight/color", four)), vec![Event::Color([0, 0, 255])]);
    }

    #[test]
    fn a_colour_with_too_few_or_odd_arguments_is_ignored() {
        assert!(decode(&packet("/softlight/color", vec![OscType::Float(1.0), OscType::Float(1.0)])).is_empty());
        assert!(decode(&packet("/softlight/color", vec![OscType::Float(1.0), OscType::Float(f32::NAN), OscType::Float(1.0)])).is_empty());
        assert!(decode(&packet("/softlight/color", vec![OscType::String("a".into()), OscType::Int(1), OscType::Int(1)])).is_empty());
    }

    #[test]
    fn unknown_addresses_and_damaged_packets_give_nothing() {
        assert!(decode(&packet("/other/tempo", vec![OscType::Float(120.0)])).is_empty());
        assert!(decode(&packet("/softlightx/tempo", vec![OscType::Float(120.0)])).is_empty());
        assert!(decode(&packet("/softlight/nope", vec![])).is_empty());
        assert!(decode(&[]).is_empty());
        assert!(decode(b"not osc at all").is_empty());
        let mut cut = encode(&Event::Tempo(120.0));
        cut.truncate(cut.len() - 2);
        assert!(decode(&cut).is_empty());
        assert!(decode(&vec![0xff; 5000]).is_empty());
        // Bytes of every length and value: never a panic.
        for len in 0..64u8 {
            let bytes: Vec<u8> = (0..len).map(|i| i.wrapping_mul(37).wrapping_add(len)).collect();
            let _ = decode(&bytes);
        }
    }

    #[test]
    fn a_bundle_is_read_message_by_message_and_bounded() {
        let one = |addr: &str, args| OscPacket::Message(OscMessage { addr: addr.to_owned(), args });
        let bundle = OscPacket::Bundle(OscBundle {
            timetag: OscTime { seconds: 0, fractional: 1 },
            content: vec![one("/softlight/tempo", vec![OscType::Float(100.0)]), one("/nope", vec![]), one("/softlight/scene", vec![OscType::Int(2)])],
        });
        let bytes = rosc::encoder::encode(&bundle).unwrap();
        assert_eq!(decode(&bytes), vec![Event::Tempo(100.0), Event::Scene(1)]);
        let many = OscPacket::Bundle(OscBundle { timetag: OscTime { seconds: 0, fractional: 1 }, content: (0..50).map(|_| one("/softlight/downbeat", vec![])).collect() });
        let bytes = rosc::encoder::encode(&many).unwrap();
        assert_eq!(decode(&bytes).len(), EVENTS_PER_PACKET);
    }
}
