//! The profiles that come with softlight, embedded in the program from
//! `profiles/*.json`, read and checked once at start (`builtin`). A
//! profile added later is one more file in that folder and one more line
//! in `FILES`.
//!
//! Called once by the app's MIDI state when softlight starts, on the
//! window's thread.

use crate::profile::Profile;

/// Each embedded profile: its file name (for error messages) and text.
const FILES: [(&str, &str); 12] = [
    ("generic.json", include_str!("../profiles/generic.json")),
    ("mackie-control.json", include_str!("../profiles/mackie-control.json")),
    ("mackie-control-extender.json", include_str!("../profiles/mackie-control-extender.json")),
    ("akai-apc40-mk2.json", include_str!("../profiles/akai-apc40-mk2.json")),
    ("akai-apc-mini-mk2.json", include_str!("../profiles/akai-apc-mini-mk2.json")),
    ("novation-launchpad-mini-mk3.json", include_str!("../profiles/novation-launchpad-mini-mk3.json")),
    ("novation-launchpad-x.json", include_str!("../profiles/novation-launchpad-x.json")),
    ("novation-launchpad-pro-mk3.json", include_str!("../profiles/novation-launchpad-pro-mk3.json")),
    ("behringer-x-touch-mini.json", include_str!("../profiles/behringer-x-touch-mini.json")),
    ("behringer-x-touch-compact.json", include_str!("../profiles/behringer-x-touch-compact.json")),
    ("korg-nanokontrol2.json", include_str!("../profiles/korg-nanokontrol2.json")),
    ("midi-fighter-twister.json", include_str!("../profiles/midi-fighter-twister.json")),
];

/// The name of the generic profile, used for every device no other
/// profile fits.
pub const GENERIC: &str = "Générique";

/// Every embedded profile that reads and checks, the generic one first,
/// and the reason for each one that does not (in French, for the
/// Interfaces view).
#[must_use]
pub fn builtin() -> (Vec<Profile>, Vec<String>) {
    let mut profiles = Vec::new();
    let mut errors = Vec::new();
    for (file, text) in FILES {
        match Profile::parse(text) {
            Ok(profile) => profiles.push(profile),
            Err(e) => errors.push(format!("{file} : {e}")),
        }
    }
    (profiles, errors)
}

/// The profile proposed for a port name: the one whose name fits best,
/// if any does.
#[must_use]
pub fn propose<'a>(profiles: &'a [Profile], port: &str) -> Option<&'a Profile> {
    profiles.iter().map(|p| (p.fit(port), p)).filter(|(fit, _)| *fit > 0).max_by_key(|(fit, _)| *fit).map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviour::Encoding;
    use crate::control::{ControlKey, ControlKind, MAX_14BIT, MAX_7BIT};
    use crate::encode::{lcd_bytes, led_bytes, value_bytes};
    use crate::feedback::Led;
    use crate::profile::Role;

    fn all() -> Vec<Profile> {
        let (profiles, errors) = builtin();
        assert!(errors.is_empty(), "{errors:?}");
        profiles
    }

    fn named(name: &str) -> Profile {
        all().into_iter().find(|p| p.name == name).unwrap()
    }

    fn key(channel: u8, kind: ControlKind, number: u16) -> ControlKey {
        ControlKey::new(channel, kind, number).unwrap()
    }

    fn role(profile: &Profile, key: ControlKey) -> Role {
        profile.control(key).unwrap().group.role
    }

    #[test]
    fn every_profile_reads_the_generic_one_first() {
        let profiles = all();
        assert_eq!(profiles.len(), FILES.len());
        assert_eq!(profiles[0].name, GENERIC);
        assert_eq!(profiles[0].controls().count(), 0);
    }

    #[test]
    fn profiles_are_proposed_from_port_names() {
        let profiles = all();
        let proposed = |port: &str| propose(&profiles, port).map(|p| p.name.as_str());
        assert_eq!(proposed("X-Touch INT"), Some("Mackie Control"));
        assert_eq!(proposed("X-TOUCH MINI"), Some("Behringer X-Touch Mini"));
        assert_eq!(proposed("X-TOUCH COMPACT"), Some("Behringer X-Touch Compact"));
        assert_eq!(proposed("X-Touch-Ext"), Some("Mackie Control Extender"));
        assert_eq!(proposed("PreSonus FP8"), Some("Mackie Control"));
        assert_eq!(proposed("iCON Platform M+ V2.10"), Some("Mackie Control"));
        assert_eq!(proposed("APC40 mkII"), Some("Akai APC40 mkII"));
        assert_eq!(proposed("APC mini mk2 Control"), Some("Akai APC mini mk2"));
        assert_eq!(proposed("LPMiniMK3 MIDI"), Some("Novation Launchpad Mini mk3"));
        assert_eq!(proposed("MIDIIN2 (LPMiniMK3 MIDI)"), Some("Novation Launchpad Mini mk3"));
        assert_eq!(proposed("LPX MIDI"), Some("Novation Launchpad X"));
        assert_eq!(proposed("LPProMK3 MIDI"), Some("Novation Launchpad Pro mk3"));
        assert_eq!(proposed("nanoKONTROL2"), Some("Korg nanoKONTROL2"));
        assert_eq!(proposed("nanoKONTROL2 SLIDER/KNOB"), Some("Korg nanoKONTROL2"));
        assert_eq!(proposed("Midi Fighter Twister"), Some("MIDI Fighter Twister"));
        assert_eq!(proposed("Arturia BeatStep"), None, "unknown: generic");
    }

    #[test]
    fn mackie_control_faders_touch_rings_buttons_and_strips() {
        let mackie = named("Mackie Control");
        let fader = key(1, ControlKind::PitchBend, 0);
        assert_eq!(role(&mackie, fader), Role::MotorFader);
        assert_eq!(role(&mackie, key(9, ControlKind::PitchBend, 0)), Role::MotorFader, "the master fader");
        assert_eq!(value_bytes(Some(&mackie), fader, 1.0, MAX_14BIT), [0xE0, 0x7F, 0x7F]);
        assert_eq!(value_bytes(Some(&mackie), key(8, ControlKind::PitchBend, 0), 0.5, MAX_14BIT), [0xE7, 0x00, 0x40]);
        assert_eq!(mackie.touched_by(key(1, ControlKind::Note, 104)), Some(fader));
        assert_eq!(mackie.touched_by(key(1, ControlKind::Note, 111)), Some(key(8, ControlKind::PitchBend, 0)));
        assert_eq!(mackie.touched_by(key(1, ControlKind::Note, 112)), Some(key(9, ControlKind::PitchBend, 0)));
        // V-Pot 1: sign-bit steps in, its ring on CC 48 out.
        let vpot = key(1, ControlKind::Cc, 16);
        assert_eq!(mackie.control(vpot).unwrap().group.encoding, Some(Encoding::SignBit));
        assert_eq!(value_bytes(Some(&mackie), vpot, 0.5, MAX_7BIT), [0xB0, 48, 0x26]);
        assert_eq!(value_bytes(Some(&mackie), key(1, ControlKind::Cc, 23), 0.0, MAX_7BIT), [0xB0, 55, 0x20]);
        assert_eq!(value_bytes(Some(&mackie), key(1, ControlKind::Cc, 23), 1.0, MAX_7BIT), [0xB0, 55, 0x2B]);
        // Buttons: 127 on, 1 blinks, 0 off.
        let select = key(1, ControlKind::Note, 24);
        assert_eq!(led_bytes(Some(&mackie), select, Led::Running, false), [0x90, 24, 127]);
        assert_eq!(led_bytes(Some(&mackie), select, Led::Fading, false), [0x90, 24, 1]);
        assert_eq!(led_bytes(Some(&mackie), select, Led::Available, false), [0x90, 24, 0]);
        assert_eq!(led_bytes(Some(&mackie), key(1, ControlKind::Note, 94), Led::On, false), [0x90, 94, 127], "Play");
        // Strip 1 of 8 on the main unit (14), first row at 0, second at 56.
        let lcd = mackie.lcd.as_ref().unwrap();
        assert_eq!(mackie.control(fader).unwrap().group.strip, Some(0));
        let rows = lcd_bytes(lcd, 0, "Master");
        assert_eq!(rows[0], [0xF0, 0x00, 0x00, 0x66, 0x14, 0x12, 0x00, b'M', b'a', b's', b't', b'e', b'r', b' ', 0xF7]);
        assert_eq!(rows[1][6], 0x38);
        assert!(mackie.on_connect.is_empty());
    }

    #[test]
    fn mackie_extender_strips_answer_to_its_own_id() {
        let extender = named("Mackie Control Extender");
        let rows = lcd_bytes(extender.lcd.as_ref().unwrap(), 2, "Wash");
        assert_eq!(&rows[0][..7], [0xF0, 0x00, 0x00, 0x66, 0x15, 0x12, 14]);
        assert_eq!(extender.touched_by(key(1, ControlKind::Note, 107)), Some(key(4, ControlKind::PitchBend, 0)));
        assert!(extender.control(key(9, ControlKind::PitchBend, 0)).is_none(), "no master fader");
    }

    #[test]
    fn apc40_mk2_greets_lights_pads_by_velocity_and_has_track_faders() {
        let apc = named("Akai APC40 mkII");
        assert_eq!(apc.on_connect[0], [0xF0, 0x47, 0x7F, 0x29, 0x60, 0x00, 0x04, 0x42, 0x08, 0x02, 0x01, 0xF7]);
        assert_eq!(apc.on_connect[1], [0xB0, 0x18, 2], "device knob 1's ring in volume style");
        assert_eq!(apc.on_connect.last().unwrap(), &[0xB0, 0x3F, 2], "track knob 8's");
        let pad = key(1, ControlKind::Note, 0);
        assert_eq!(role(&apc, pad), Role::Pad);
        assert_eq!(led_bytes(Some(&apc), pad, Led::Running, false), [0x90, 0, 21]);
        assert_eq!(led_bytes(Some(&apc), pad, Led::Available, false), [0x90, 0, 9]);
        assert_eq!(led_bytes(Some(&apc), pad, Led::Fading, false), [0x9E, 0, 21], "blinking on channel 15");
        assert_eq!(led_bytes(Some(&apc), pad, Led::Off, false), [0x90, 0, 0]);
        assert_eq!(led_bytes(Some(&apc), key(1, ControlKind::Note, 84), Led::Running, false), [0x90, 84, 21], "scene launch 3");
        assert_eq!(role(&apc, key(3, ControlKind::Cc, 7)), Role::Fader, "track 3's fader");
        assert_eq!(role(&apc, key(1, ControlKind::Cc, 14)), Role::Fader, "master");
        let stop = key(5, ControlKind::Note, 52);
        assert_eq!(led_bytes(Some(&apc), stop, Led::Fading, false), [0x94, 52, 2], "clip stop blinks by itself");
        let arm = key(5, ControlKind::Note, 48);
        assert_eq!(led_bytes(Some(&apc), arm, Led::Fading, true), [0x94, 48, 1], "the others are blinked by softlight");
        assert_eq!(led_bytes(Some(&apc), arm, Led::Fading, false), [0x94, 48, 0]);
        assert_eq!(role(&apc, key(1, ControlKind::Cc, 48)), Role::KnobRing);
        assert_eq!(value_bytes(Some(&apc), key(1, ControlKind::Cc, 48), 1.0, MAX_7BIT), [0xB0, 48, 127]);
    }

    #[test]
    fn apc_mini_mk2_sets_brightness_and_blinking_by_channel() {
        let apc = named("Akai APC mini mk2");
        let pad = key(1, ControlKind::Note, 63);
        assert_eq!(led_bytes(Some(&apc), pad, Led::Available, false), [0x92, 63, 9], "orange at half brightness");
        assert_eq!(led_bytes(Some(&apc), pad, Led::Running, false), [0x96, 63, 21], "green at full brightness");
        assert_eq!(led_bytes(Some(&apc), pad, Led::Fading, false), [0x9E, 63, 21]);
        assert_eq!(led_bytes(Some(&apc), pad, Led::Off, false), [0x90, 63, 0]);
        assert_eq!(led_bytes(Some(&apc), key(1, ControlKind::Note, 112), Led::Running, false), [0x90, 112, 1], "scene button LED");
        assert_eq!(role(&apc, key(1, ControlKind::Cc, 56)), Role::Fader, "the ninth fader");
        assert!(apc.control(key(1, ControlKind::Cc, 57)).is_none());
    }

    #[test]
    fn launchpads_enter_programmer_mode_and_take_rgb_colours() {
        for (name, device) in [("Novation Launchpad Mini mk3", 0x0D), ("Novation Launchpad X", 0x0C), ("Novation Launchpad Pro mk3", 0x0E)] {
            let launchpad = named(name);
            assert_eq!(launchpad.on_connect[0], [0xF0, 0x00, 0x20, 0x29, 0x02, device, 0x0E, 0x01, 0xF7], "{name}");
            let pad = key(1, ControlKind::Note, 11);
            assert_eq!(role(&launchpad, pad), Role::Pad);
            assert_eq!(led_bytes(Some(&launchpad), pad, Led::Running, false), [0xF0, 0x00, 0x20, 0x29, 0x02, device, 0x03, 0x03, 11, 0, 127, 0, 0xF7], "{name}");
            assert_eq!(led_bytes(Some(&launchpad), key(1, ControlKind::Note, 88), Led::Available, false), [0xF0, 0x00, 0x20, 0x29, 0x02, device, 0x03, 0x03, 88, 40, 16, 0, 0xF7]);
            assert_eq!(led_bytes(Some(&launchpad), pad, Led::Fading, false), [0x91, 11, 21], "flashing on channel 2");
            assert_eq!(led_bytes(Some(&launchpad), pad, Led::Off, false), [0x90, 11, 0]);
            assert!(launchpad.control(key(1, ControlKind::Note, 19)).is_none(), "19 is a side button, a control change");
            let top = key(1, ControlKind::Cc, 91);
            assert_eq!(led_bytes(Some(&launchpad), top, Led::Off, false), [0xB0, 91, 0]);
            assert_eq!(led_bytes(Some(&launchpad), top, Led::On, false), [0xF0, 0x00, 0x20, 0x29, 0x02, device, 0x03, 0x03, 91, 127, 127, 127, 0xF7]);
            assert_eq!(role(&launchpad, key(1, ControlKind::Cc, 89)), Role::Button);
        }
    }

    #[test]
    fn x_touch_mini_rings_buttons_and_fader_on_channel_11() {
        let mini = named("Behringer X-Touch Mini");
        let encoder = key(11, ControlKind::Cc, 1);
        assert_eq!(role(&mini, encoder), Role::KnobRing);
        assert_eq!(value_bytes(Some(&mini), encoder, 1.0, MAX_7BIT), [0xBA, 1, 127]);
        // The button LEDs are notes 0 to 15 of the global channel: 0 off,
        // 1 on, 2 blinks.
        assert_eq!(led_bytes(Some(&mini), key(11, ControlKind::Note, 8), Led::On, false), [0x90, 0, 1]);
        assert_eq!(led_bytes(Some(&mini), key(11, ControlKind::Note, 23), Led::Fading, false), [0x90, 15, 2]);
        assert_eq!(led_bytes(Some(&mini), key(11, ControlKind::Note, 9), Led::Off, false), [0x90, 1, 0]);
        assert!(led_bytes(Some(&mini), key(11, ControlKind::Note, 40), Led::On, false).is_empty(), "layer B's LEDs are layer A's");
        assert_eq!(mini.on_connect[0], [0xB0, 1, 2], "rings in fan style");
        assert_eq!(role(&mini, key(11, ControlKind::Cc, 9)), Role::Fader);
        assert_eq!(role(&mini, key(11, ControlKind::Cc, 18)), Role::KnobRing, "layer B");
    }

    #[test]
    fn x_touch_compact_has_motor_faders_with_touch() {
        let compact = named("Behringer X-Touch Compact");
        let fader = key(1, ControlKind::Cc, 1);
        assert_eq!(role(&compact, fader), Role::MotorFader);
        assert_eq!(value_bytes(Some(&compact), fader, 0.5, MAX_7BIT), [0xB0, 1, 64]);
        assert_eq!(compact.touched_by(key(1, ControlKind::Cc, 101)), Some(fader), "touch is a control change");
        assert_eq!(compact.touched_by(key(1, ControlKind::Cc, 109)), Some(key(1, ControlKind::Cc, 9)));
        assert_eq!(compact.touched_by(key(1, ControlKind::Cc, 111)), Some(key(1, ControlKind::Cc, 28)), "layer B");
        assert_eq!(role(&compact, key(1, ControlKind::Cc, 25)), Role::KnobRing);
        assert_eq!(led_bytes(Some(&compact), key(1, ControlKind::Note, 54), Led::On, false), [0x90, 38, 1], "LEDs on notes 0 to 38");
        assert_eq!(led_bytes(Some(&compact), key(1, ControlKind::Note, 16), Led::Fading, false), [0x90, 0, 2]);
    }

    #[test]
    fn nanokontrol2_buttons_light_by_their_control_change() {
        let nano = named("Korg nanoKONTROL2");
        assert_eq!(role(&nano, key(1, ControlKind::Cc, 0)), Role::Fader);
        assert_eq!(role(&nano, key(1, ControlKind::Cc, 16)), Role::Knob);
        let solo = key(1, ControlKind::Cc, 32);
        assert_eq!(role(&nano, solo), Role::Button);
        assert_eq!(led_bytes(Some(&nano), solo, Led::On, false), [0xB0, 32, 127]);
        assert_eq!(led_bytes(Some(&nano), solo, Led::Off, false), [0xB0, 32, 0]);
        assert_eq!(led_bytes(Some(&nano), key(1, ControlKind::Cc, 41), Led::Running, false), [0xB0, 41, 127], "Play");
    }

    #[test]
    fn twister_rings_and_colours() {
        let twister = named("MIDI Fighter Twister");
        let encoder = key(1, ControlKind::Cc, 5);
        assert_eq!(role(&twister, encoder), Role::KnobRing);
        assert_eq!(value_bytes(Some(&twister), encoder, 0.5, MAX_7BIT), [0xB0, 5, 64]);
        assert_eq!(role(&twister, key(1, ControlKind::Cc, 63)), Role::KnobRing, "bank 4");
        let switch = key(2, ControlKind::Cc, 5);
        assert_eq!(role(&twister, switch), Role::Button);
        assert_eq!(led_bytes(Some(&twister), switch, Led::Running, false), [0xB1, 5, 127]);
        assert_eq!(led_bytes(Some(&twister), switch, Led::Available, false), [0xB1, 5, 45]);
        assert_eq!(led_bytes(Some(&twister), switch, Led::Off, false), [0xB1, 5, 0]);
    }

    #[test]
    fn every_profile_says_what_was_not_checked_on_a_device() {
        for profile in all().iter().skip(1) {
            assert!(!profile.uncertain.is_empty(), "{}", profile.name);
        }
    }
}
