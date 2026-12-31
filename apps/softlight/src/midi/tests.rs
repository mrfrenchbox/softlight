//! Tests of `Midi` with fake devices: what a controller sends reaches
//! the show (learn, behaviours, priority over cues), and what the show
//! gives reaches the controller (values, LEDs, scribble strips), byte by
//! byte, without a window, a thread or a real port. What buttons lend and
//! give back is tested in `tests/buttons.rs`.

mod buttons;
#[cfg(target_os = "linux")]
mod virtual_port;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use sl_midi::assemble::Input;
use sl_midi::behaviour::{Behaviour, Encoding};
use sl_midi::control::{ControlKind, Raw};
use sl_midi::hub::Device;

use super::assignments::ControlRef;
use super::*;
use crate::model::{Mode, Origin};
use crate::state::{Setting, State, Value};

/// What the fake devices were told and will send.
#[derive(Debug, Default)]
struct Desk {
    devices: Vec<Device>,
    incoming: Vec<Incoming>,
    sent: Vec<(String, Vec<u8>)>,
    off: BTreeSet<String>,
    /// Messages are refused, as when the queue is full.
    full: bool,
}

#[derive(Debug, Clone, Default)]
struct Fake(Arc<Mutex<Desk>>);

impl Fake {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.0.lock().unwrap()
    }

    /// Plugs a device in, input and output open.
    fn plug(&self, name: &str) {
        let mut desk = self.desk();
        let connection = u64::try_from(desk.devices.len()).unwrap() + 1;
        desk.devices.push(Device { name: Arc::from(name), output: Some(Arc::from(name)), input_open: true, output_open: true, error: None, connection, missed: 0 });
    }

    /// `device`'s control sends a value.
    fn moves(&self, device: &str, key: ControlKey, raw: Raw) {
        self.desk().incoming.push(Incoming { device: Arc::from(device), input: Input::Control { key, raw }, at: Instant::now() });
    }

    /// What was sent to `device` since the last call.
    fn sent(&self, device: &str) -> Vec<Vec<u8>> {
        let mut desk = self.desk();
        let (mine, others) = std::mem::take(&mut desk.sent).into_iter().partition(|(name, _)| name == device);
        desk.sent = others;
        let mine: Vec<(String, Vec<u8>)> = mine;
        mine.into_iter().map(|(_, bytes)| bytes).collect()
    }
}

impl Link for Fake {
    fn devices(&self) -> Arc<Devices> {
        Arc::new(Devices { list: self.desk().devices.clone(), error: None, scanned: true })
    }
    fn drain(&self, limit: usize, take: &mut dyn FnMut(Incoming)) {
        let waiting: Vec<Incoming> = {
            let mut desk = self.desk();
            let count = desk.incoming.len().min(limit);
            desk.incoming.drain(..count).collect()
        };
        waiting.into_iter().for_each(take);
    }
    fn send(&self, device: &Arc<str>, bytes: Vec<u8>) -> bool {
        let mut desk = self.desk();
        if desk.full {
            return false;
        }
        desk.sent.push((device.to_string(), bytes));
        true
    }
    fn set_off(&self, off: &BTreeSet<String>) {
        self.desk().off.clone_from(off);
    }
}

/// Midi on fake devices, an empty show, and its clock.
struct Bench {
    midi: Midi,
    fake: Fake,
    show: Show,
    now: f64,
}

impl Bench {
    fn new(devices: &[&str]) -> Self {
        let fake = Fake::default();
        for device in devices {
            fake.plug(device);
        }
        let (profiles, errors) = sl_midi::builtin::builtin();
        let midi = Midi::with_link(Some(Box::new(fake.clone())), None, profiles, errors);
        let mut bench = Self { midi, fake, show: Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux")), now: 0.0 };
        bench.show.live = State::default();
        bench.show.current_scene = None;
        bench.show.active_cues.clear();
        bench.tick();
        // A device greeted is given time to switch modes before it is
        // told everything.
        std::thread::sleep(feedback::GREETING_PAUSE);
        bench.tick();
        bench
    }

    /// One tick, as `tick.rs` does: inputs, the show, feedback.
    fn tick(&mut self) {
        self.now += 0.02;
        self.midi.input(&mut self.show, self.now);
        self.show.update(self.now);
        self.midi.feedback(&self.show);
    }

    /// Waits `ms` of real time: feedback gates count in it.
    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn assign(&mut self, target: MidiTarget, device: &str, key: ControlKey, behaviour: Behaviour) {
        self.show.midi_map.assign(target, ControlRef::on(device, key), behaviour, |_| String::new());
    }

    fn intensity(&self, fixture: usize) -> f32 {
        self.show.output.number(Setting::FixtureIntensity(fixture), 0.0)
    }
}

fn cc(number: u16) -> ControlKey {
    ControlKey::new(1, ControlKind::Cc, number).unwrap()
}

fn note(number: u16) -> ControlKey {
    ControlKey::new(1, ControlKind::Note, number).unwrap()
}

fn bend(channel: u8) -> ControlKey {
    ControlKey::new(channel, ControlKind::PitchBend, 0).unwrap()
}

const NANO: &str = "nanoKONTROL2";
const APC: &str = "APC mini mk2";
const X_TOUCH: &str = "X-Touch INT";
const LAUNCHPAD: &str = "LPX MIDI";

fn intensity(fixture: usize) -> MidiTarget {
    MidiTarget::of(Setting::FixtureIntensity(fixture))
}

// ------------------------------------------------------------------ learn

#[test]
fn a_fader_moved_while_learning_takes_the_target() {
    let mut bench = Bench::new(&[NANO]);
    bench.show.midi_learn = Some(MidiTarget::master());
    for value in [30, 31, 32, 33] {
        bench.fake.moves(NANO, cc(0), Raw::seven(value));
    }
    bench.tick();
    assert_eq!(bench.show.midi_learn, None);
    let assignment = bench.show.midi_map.for_target("master").unwrap();
    assert_eq!(assignment.control.label(), "nanoKONTROL2 · CC 0 · canal 1");
    assert_eq!(assignment.behaviour, Behaviour::Pickup, "a fader without a motor");
    let messages = bench.midi.take_messages();
    assert_eq!(messages, [("« Master » assigné à « nanoKONTROL2 · CC 0 · canal 1 » · prise au passage".to_owned(), false)]);
    assert!((bench.show.master - 1.0).abs() < 1e-6, "learning does not move anything");
}

#[test]
fn noise_and_the_clock_never_complete_a_learn() {
    let mut bench = Bench::new(&[NANO]);
    bench.show.midi_learn = Some(MidiTarget::master());
    for value in [64, 65, 64, 65, 64] {
        bench.fake.moves(NANO, cc(3), Raw::seven(value));
    }
    bench.fake.desk().incoming.push(Incoming { device: Arc::from(NANO), input: Input::Clock(sl_midi::assemble::Clock::Pulse), at: Instant::now() });
    bench.tick();
    assert!(bench.show.midi_learn.is_some());
}

#[test]
fn reassigning_a_target_moves_it_and_the_status_bar_says_so() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::master(), NANO, cc(0), Behaviour::Pickup);
    bench.assign(intensity(0), NANO, cc(1), Behaviour::Pickup);
    bench.show.midi_learn = Some(MidiTarget::master());
    for value in [0, 40, 80] {
        bench.fake.moves(NANO, cc(1), Raw::seven(value));
    }
    bench.tick();
    let messages = bench.midi.take_messages();
    assert_eq!(messages.len(), 1);
    let line = &messages[0].0;
    assert!(line.contains("« Master » passe de « nanoKONTROL2 · CC 0 · canal 1 » à « nanoKONTROL2 · CC 1 · canal 1 »"), "{line}");
    assert!(line.contains("ce contrôle pilote aussi « Spot 1 · intensité »"), "{line}");
    assert_eq!(bench.show.midi_map.assignments.len(), 2);
}

#[test]
fn touching_a_mackie_fader_is_not_the_control_learned() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.show.midi_learn = Some(MidiTarget::master());
    bench.fake.moves(X_TOUCH, note(104), Raw::seven(127));
    for value in [0, 4000, 8000] {
        bench.fake.moves(X_TOUCH, bend(1), Raw::fourteen(value));
    }
    bench.tick();
    let assignment = bench.show.midi_map.for_target("master").unwrap();
    assert_eq!(assignment.control.kind, ControlKind::PitchBend);
    assert_eq!(assignment.behaviour, Behaviour::Direct, "a motor fader follows softlight");
}

#[test]
fn a_mackie_vpot_is_learned_relative_with_its_encoding() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.show.midi_learn = Some(intensity(0));
    for _ in 0..3 {
        bench.fake.moves(X_TOUCH, cc(16), Raw::seven(1));
    }
    bench.tick();
    assert_eq!(bench.show.midi_map.for_target("FixtureIntensity(0)").map(|a| a.behaviour), Some(Behaviour::Relative(Encoding::SignBit)));
}

#[test]
fn learning_a_pad_for_a_scene_does_not_launch_it_on_release() {
    let mut bench = Bench::new(&[APC]);
    bench.show.midi_learn = Some(MidiTarget::scene(0));
    bench.fake.moves(APC, note(0), Raw::seven(127));
    bench.tick();
    assert_eq!(bench.show.midi_map.for_target("scene:0").map(|a| a.behaviour), Some(Behaviour::Trigger));
    bench.fake.moves(APC, note(0), Raw::seven(0));
    bench.tick();
    assert_eq!(bench.show.current_scene, None, "the release does nothing");
    bench.fake.moves(APC, note(0), Raw::seven(127));
    bench.tick();
    assert_eq!(bench.show.current_scene, Some(0), "the next press launches it");
}

// ------------------------------------------------------------- behaviours

#[test]
fn a_fader_without_motor_is_picked_up_after_a_scene_change() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(intensity(0), NANO, cc(0), Behaviour::Pickup);
    bench.show.live.set(Setting::FixtureIntensity(0), Value::Number(0.5));
    bench.tick();
    bench.fake.moves(NANO, cc(0), Raw::seven(20));
    bench.tick();
    assert!((bench.intensity(0) - 0.5).abs() < 1e-3, "below the value: nothing moves");
    bench.fake.moves(NANO, cc(0), Raw::seven(70));
    bench.tick();
    assert!((bench.intensity(0) - 70.0 / 127.0).abs() < 1e-3, "passed the value: it drives it");
    assert_eq!(bench.show.origin(Setting::FixtureIntensity(0)), Origin::ByHand);
}

#[test]
fn several_steps_of_an_encoder_in_one_tick_add_up() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(intensity(0), NANO, cc(20), Behaviour::Relative(Encoding::TwosComplement));
    bench.show.live.set(Setting::FixtureIntensity(0), Value::Number(0.5));
    bench.tick();
    for _ in 0..4 {
        bench.fake.moves(NANO, cc(20), Raw::seven(1));
    }
    bench.tick();
    assert!(bench.intensity(0) >= 0.5 + 4.0 / 128.0 - 1e-4, "{}", bench.intensity(0));
    bench.fake.moves(NANO, cc(20), Raw::seven(127));
    let before = bench.intensity(0);
    bench.tick();
    assert!(bench.intensity(0) < before, "one step down");
}

#[test]
fn a_button_toggles_or_flashes_a_setting() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(intensity(0), NANO, cc(32), Behaviour::Toggle);
    bench.assign(intensity(1), NANO, cc(33), Behaviour::Flash);
    for (value, expected) in [(127, 1.0), (0, 1.0), (127, 0.0), (0, 0.0)] {
        bench.fake.moves(NANO, cc(32), Raw::seven(value));
        bench.tick();
        assert!((bench.intensity(0) - expected).abs() < 1e-6, "toggle after {value}");
    }
    bench.fake.moves(NANO, cc(33), Raw::seven(127));
    bench.tick();
    assert!((bench.intensity(1) - 1.0).abs() < 1e-6);
    bench.fake.moves(NANO, cc(33), Raw::seven(0));
    bench.tick();
    assert!(bench.intensity(1).abs() < 1e-6);
}

#[test]
fn a_motor_fader_on_its_way_to_a_recall_is_not_a_hand() {
    let mut bench = Bench::new(&["Boîtier"]);
    bench.assign(MidiTarget::master(), "Boîtier", bend(1), Behaviour::Direct);
    bench.fake.moves("Boîtier", bend(1), Raw::fourteen(0));
    bench.tick();
    Bench::pause(320);
    bench.show.master = 0.8;
    bench.tick();
    assert!(bench.fake.sent("Boîtier").iter().any(|b| b[0] == 0xE0), "recalled");
    for value in [3000, 7000, 11000, 12000] {
        bench.fake.moves("Boîtier", bend(1), Raw::fourteen(value));
    }
    bench.tick();
    assert!((bench.show.master - 0.8).abs() < 1e-3, "the motor's way is not a hand: {}", bench.show.master);
    // A hand pulling it back is a hand at once.
    bench.fake.moves("Boîtier", bend(1), Raw::fourteen(4000));
    bench.tick();
    assert!((bench.show.master - 4000.0 / 16383.0).abs() < 1e-3);
}

#[test]
fn faders_and_rings_get_the_value_before_tempo_effects() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(intensity(0), NANO, cc(16), Behaviour::Pickup);
    bench.show.live.set(Setting::FixtureIntensity(0), Value::Number(0.5));
    bench.show.set_attr_effect(&[0], crate::fixtures::Attribute::Dimmer, Some(crate::widgets::default_effect()), 0.0);
    let mut sent = Vec::new();
    for _ in 0..6 {
        Bench::pause(40);
        bench.now += 0.1;
        bench.tick();
        sent.extend(bench.fake.sent(NANO).into_iter().filter(|b| b[..2] == [0xB0, 16]));
    }
    assert_eq!(sent, [vec![0xB0, 16, 64]], "one value, never the swing");
}

#[test]
fn a_button_that_never_says_released_works_at_each_press() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, ControlKey::new(1, ControlKind::Program, 4).unwrap(), Behaviour::Toggle);
    bench.assign(MidiTarget::video(), NANO, cc(44), Behaviour::Toggle);
    for expected in [true, false, true] {
        bench.fake.moves(NANO, ControlKey::new(1, ControlKind::Program, 4).unwrap(), Raw::seven(127));
        bench.fake.moves(NANO, cc(44), Raw::seven(127));
        bench.tick();
        assert_eq!((bench.show.blackout, bench.show.video_on), (expected, expected));
    }
}

#[test]
fn a_fader_found_to_be_14_bit_still_drives_what_it_was_assigned_to() {
    let mut bench = Bench::new(&["Boîtier"]);
    bench.assign(MidiTarget::master(), "Boîtier", cc(1), Behaviour::Direct);
    bench.fake.moves("Boîtier", ControlKey::new(1, ControlKind::Cc14, 1).unwrap(), Raw::fourteen(4096));
    bench.tick();
    assert!((bench.show.master - 4096.0 / 16383.0).abs() < 1e-3);
}

#[test]
fn one_control_drives_several_targets() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, cc(41), Behaviour::Flash);
    bench.assign(MidiTarget::video(), NANO, cc(41), Behaviour::Toggle);
    bench.fake.moves(NANO, cc(41), Raw::seven(127));
    bench.tick();
    assert!(bench.show.blackout && bench.show.video_on);
    bench.fake.moves(NANO, cc(41), Raw::seven(0));
    bench.tick();
    assert!(!bench.show.blackout && bench.show.video_on, "flash ends, toggle stays");
}

#[test]
fn a_controller_value_passes_over_a_running_cue() {
    let mut bench = Bench::new(&[X_TOUCH]);
    let mut state = State::default();
    state.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    bench.show.cues.push(crate::model::Cue { name: "Flash".to_owned(), state, timeline: crate::timeline::Timeline::default(), trigger: Default::default(), cell: None });
    let cue = bench.show.cues.len() - 1;
    bench.show.toggle_cue(cue);
    bench.assign(intensity(0), X_TOUCH, bend(1), Behaviour::Direct);
    bench.fake.moves(X_TOUCH, bend(1), Raw::fourteen(2000));
    bench.tick();
    assert!((bench.intensity(0) - 2000.0 / 16383.0).abs() < 1e-3, "the fader wins over the cue");
}

#[test]
fn an_older_show_s_assignment_answers_any_controller() {
    let mut bench = Bench::new(&[NANO]);
    let any = ControlRef { device: None, channel: 1, kind: ControlKind::Cc, number: 20 };
    bench.show.midi_map.assign(intensity(0), any, Behaviour::Direct, |_| String::new());
    bench.fake.moves(NANO, cc(20), Raw::seven(127));
    bench.tick();
    assert!((bench.intensity(0) - 1.0).abs() < 1e-6);
}

#[test]
fn a_tick_of_the_playback_thread_applies_and_answers_the_controllers() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(intensity(0), X_TOUCH, bend(1), Behaviour::Direct);
    bench.fake.moves(X_TOUCH, bend(1), Raw::fourteen(8192));
    let patch = sl_show::Show::new();
    let (mut dmx, mut frames, mut ticks) = (crate::dmx_output::DmxOutput::default(), sl_engine::Frames::default(), crate::perf::TickLog::default());
    let frame = Some((bench.now, Instant::now()));
    let (sampled, mut buffers) = (crate::pixel_map::Sampled::default(), crate::patch_bridge::Buffers::default());
    let mut pads = crate::pads::Pads::without_devices();
    let mut listen = crate::listen::Listen::without_devices();
    let mut ticking = crate::tick::Ticking { patch: &patch, sampled: &sampled, buffers: &mut buffers, dmx: &mut dmx, frames: &mut frames, ticks: &mut ticks, midi: &mut bench.midi, pads: &mut pads, remote: &mut crate::remote::Remote::default(), osc: &mut crate::osc::Osc::default(), listen: &mut listen, sound: &mut crate::sound::Sound::default(), timecode: &mut crate::timecode::Timecodes::default(), lasers: &mut crate::laser_output::LaserLinks::without_devices(), shared: &mut crate::shared_output::SharedOutputs::default(), frame };
    ticking.tick(&mut bench.show, Instant::now(), crate::perf::Ticker::Thread);
    assert!((bench.intensity(0) - 8192.0 / 16383.0).abs() < 1e-3, "the window hidden, the fader still drives the light");
    assert!(!bench.fake.sent(X_TOUCH).is_empty(), "and the controller is answered");
}

#[test]
fn a_device_unknown_or_gone_is_ignored() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::master(), "Fantôme", cc(7), Behaviour::Direct);
    bench.fake.moves("Fantôme", cc(7), Raw::seven(0));
    bench.tick();
    assert!((bench.show.master - 1.0).abs() < 1e-6);
}

// ------------------------------------------------------------------ tempo

#[test]
fn a_pad_taps_the_tempo_at_the_moment_it_was_hit() {
    let mut bench = Bench::new(&[APC]);
    bench.assign(MidiTarget::tap(), APC, note(0), Behaviour::Trigger);
    let start = Instant::now();
    bench.now = 100.0;
    // Four hits 500 ms apart, all read by the same late tick.
    for n in 0..4u64 {
        let at = start - Duration::from_millis(1500 - n * 500);
        for velocity in [127, 0] {
            bench.fake.desk().incoming.push(Incoming { device: Arc::from(APC), input: Input::Control { key: note(0), raw: Raw::seven(velocity) }, at });
        }
    }
    bench.tick();
    assert!((bench.show.bpm - 120.0).abs() < 0.5, "{}", bench.show.bpm);
}

#[test]
fn the_tempo_follows_the_midi_clock_until_it_stops() {
    let mut bench = Bench::new(&[NANO]);
    bench.show.bpm = 90.0;
    let start = Instant::now();
    for n in 0..60u32 {
        let at = start + Duration::from_secs_f64(60.0 / (140.0 * 24.0) * f64::from(n)) - Duration::from_secs(2);
        bench.fake.desk().incoming.push(Incoming { device: Arc::from(NANO), input: Input::Clock(sl_midi::assemble::Clock::Pulse), at });
    }
    bench.tick();
    assert!((bench.show.bpm - 90.0).abs() < 1e-6, "not followed unless asked");
    bench.show.midi_map.follow_clock = true;
    let start = Instant::now();
    for n in 0..60u32 {
        let at = start - Duration::from_secs_f64(60.0 / (140.0 * 24.0) * f64::from(60 - n));
        bench.fake.desk().incoming.push(Incoming { device: Arc::from(NANO), input: Input::Clock(sl_midi::assemble::Clock::Pulse), at });
    }
    bench.tick();
    assert!(bench.show.tempo.clock_followed);
    assert!((bench.show.bpm - 140.0).abs() < 0.2, "{}", bench.show.bpm);
    assert_eq!(bench.midi.clock().map(|(name, _)| name.as_str()), Some(NANO));
    Bench::pause(600);
    bench.tick();
    assert!(!bench.show.tempo.clock_followed, "the clock stopped: the tap takes over");
}

// --------------------------------------------------------------- feedback

#[test]
fn a_value_changed_elsewhere_goes_back_to_the_fader() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(MidiTarget::master(), X_TOUCH, bend(1), Behaviour::Direct);
    Bench::pause(80);
    bench.fake.sent(X_TOUCH);
    bench.tick();
    bench.fake.sent(X_TOUCH);
    bench.show.master = 0.5;
    Bench::pause(80);
    bench.tick();
    assert_eq!(bench.fake.sent(X_TOUCH), [vec![0xE0, 0x00, 0x40]]);
    bench.tick();
    assert!(bench.fake.sent(X_TOUCH).is_empty(), "nothing changed, nothing sent");
}

#[test]
fn a_fader_being_moved_gets_no_feedback_and_its_echo_is_not_a_hand() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(MidiTarget::master(), X_TOUCH, bend(1), Behaviour::Direct);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(X_TOUCH);
    bench.fake.moves(X_TOUCH, bend(1), Raw::fourteen(4096));
    bench.tick();
    assert!((bench.show.master - 4096.0 / 16383.0).abs() < 1e-3);
    assert!(!bench.fake.sent(X_TOUCH).iter().any(|b| b[0] == 0xE0), "not sent back to the hand that moves it");
    // A scene changes the master: sent 300 ms after the hand stopped.
    bench.show.master = 0.75;
    Bench::pause(320);
    bench.tick();
    let sent = bench.fake.sent(X_TOUCH);
    let position: Vec<_> = sent.iter().filter(|b| b[0] == 0xE0).collect();
    assert_eq!(position.len(), 1);
    // The device reports the place it was put: not a hand, nothing held.
    let value = u16::from(position[0][1]) | (u16::from(position[0][2]) << 7);
    bench.fake.moves(X_TOUCH, bend(1), Raw::fourteen(value));
    bench.show.master = 0.75;
    bench.tick();
    assert!((bench.show.master - 0.75).abs() < 1e-3, "no jump");
}

#[test]
fn a_touched_mackie_fader_waits_for_the_hand_to_let_go() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(MidiTarget::master(), X_TOUCH, bend(1), Behaviour::Direct);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(X_TOUCH);
    bench.fake.moves(X_TOUCH, note(104), Raw::seven(127));
    bench.show.master = 0.2;
    bench.tick();
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent(X_TOUCH).iter().all(|b| b[0] != 0xE0), "held: not a message to its motor");
    bench.fake.moves(X_TOUCH, note(104), Raw::seven(0));
    Bench::pause(80);
    bench.tick();
    let expected = sl_midi::control::encode(bend(1), sl_midi::control::scaled(0.2, 16383), 16383);
    assert!(bench.fake.sent(X_TOUCH).contains(&expected), "put in place once let go");
}

#[test]
fn scene_pads_show_available_running_and_fading() {
    let mut bench = Bench::new(&[APC]);
    let scenes = bench.show.scenes.len();
    assert!(scenes >= 2, "the demo has scenes");
    bench.assign(MidiTarget::scene(0), APC, note(0), Behaviour::Trigger);
    bench.assign(MidiTarget::scene(1), APC, note(1), Behaviour::Trigger);
    bench.assign(MidiTarget::scene(99), APC, note(2), Behaviour::Trigger);
    bench.fake.sent(APC);
    Bench::pause(80);
    bench.tick();
    let sent = bench.fake.sent(APC);
    assert!(sent.contains(&vec![0x92, 0, 9]), "scene 1 available: {sent:?}");
    assert!(sent.contains(&vec![0x92, 1, 9]));
    assert!(!sent.iter().any(|b| b[1] == 2 && b[2] == 9), "no scene 100: nothing to show");
    bench.show.scenes[0].fade = 60.0;
    bench.show.launch_scene(0);
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent(APC).contains(&vec![0x9E, 0, 21]), "blinking while it fades in");
    bench.show.scenes[0].fade = 0.0;
    bench.show.launch_scene(0);
    bench.now += 1.0;
    Bench::pause(80);
    bench.tick();
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent(APC).contains(&vec![0x96, 0, 21]), "running");
}

#[test]
fn a_pad_s_light_follows_at_once_and_is_said_again_on_release() {
    let mut bench = Bench::new(&[APC]);
    bench.show.scenes[0].fade = 0.0;
    bench.assign(MidiTarget::scene(0), APC, note(0), Behaviour::Trigger);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(APC);
    Bench::pause(80);
    bench.fake.moves(APC, note(0), Raw::seven(127));
    bench.tick();
    assert!(!bench.fake.sent(APC).is_empty(), "not 300 ms later: there is no motor to fight");
    // Many pads put their own light out when released: it is said again.
    bench.now += 1.0;
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(APC);
    Bench::pause(80);
    bench.fake.moves(APC, note(0), Raw::seven(0));
    bench.tick();
    assert!(bench.fake.sent(APC).contains(&vec![0x96, 0, 21]), "running");
}

#[test]
fn a_mackie_ring_follows_the_turn_at_once() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(MidiTarget::master(), X_TOUCH, cc(16), Behaviour::Relative(Encoding::SignBit));
    bench.show.master = 0.5;
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(X_TOUCH);
    Bench::pause(80);
    for _ in 0..10 {
        bench.fake.moves(X_TOUCH, cc(16), Raw::seven(5));
    }
    bench.tick();
    assert!(bench.fake.sent(X_TOUCH).iter().any(|b| b[0] == 0xB0 && b[1] == 48), "the V-Pot's ring is softlight's to light");
}

#[test]
fn a_device_plugged_in_is_greeted_then_shown_everything() {
    let mut bench = Bench::new(&[LAUNCHPAD]);
    bench.assign(MidiTarget::blackout(), LAUNCHPAD, note(11), Behaviour::Toggle);
    let sent = bench.fake.sent(LAUNCHPAD);
    assert_eq!(sent[0], [0xF0, 0x00, 0x20, 0x29, 0x02, 0x0C, 0x0E, 0x01, 0xF7], "programmer mode first");
    assert!(sent.contains(&vec![0x90, 88, 0]), "pads that drive nothing are put out");
    bench.show.blackout = true;
    Bench::pause(80);
    bench.tick();
    let white = vec![0xF0, 0x00, 0x20, 0x29, 0x02, 0x0C, 0x03, 0x03, 11, 127, 127, 127, 0xF7];
    assert!(bench.fake.sent(LAUNCHPAD).contains(&white));
    // Unplugged and back: greeted and told everything again.
    bench.fake.desk().devices[0].connection = 9;
    Bench::pause(80);
    bench.tick();
    assert_eq!(bench.fake.sent(LAUNCHPAD)[0][0], 0xF0);
    std::thread::sleep(feedback::GREETING_PAUSE);
    bench.tick();
    assert!(bench.fake.sent(LAUNCHPAD).contains(&white));
}

#[test]
fn a_greeting_refused_is_tried_again_and_the_device_given_time_to_switch() {
    let mut bench = Bench::new(&[]);
    bench.fake.desk().full = true;
    bench.fake.plug(LAUNCHPAD);
    bench.tick();
    bench.fake.desk().full = false;
    bench.tick();
    let greeting = bench.fake.sent(LAUNCHPAD);
    assert!(!greeting.is_empty() && greeting.iter().all(|m| m[0] == 0xF0), "the greeting, and nothing else yet: {greeting:?}");
    bench.tick();
    assert!(bench.fake.sent(LAUNCHPAD).is_empty(), "the device switches modes");
    std::thread::sleep(feedback::GREETING_PAUSE + Duration::from_millis(20));
    bench.tick();
    assert!(bench.fake.sent(LAUNCHPAD).contains(&vec![0x90, 88, 0]), "then everything");
}

#[test]
fn a_control_that_drives_nothing_any_more_is_put_out() {
    let mut bench = Bench::new(&[APC, "Clavier"]);
    bench.assign(MidiTarget::master(), APC, note(5), Behaviour::Toggle);
    bench.assign(MidiTarget::video(), "Clavier", note(40), Behaviour::Toggle);
    bench.show.video_on = true;
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent("Clavier").contains(&vec![0x90, 40, 127]));
    bench.fake.sent(APC);
    bench.show.midi_map.remove("master");
    bench.show.midi_map.remove("video");
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent(APC).contains(&vec![0x90, 5, 0]));
    assert!(bench.fake.sent("Clavier").contains(&vec![0x90, 40, 0]));
}

#[test]
fn a_fader_unplugged_while_touched_is_free_once_back() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(MidiTarget::master(), X_TOUCH, bend(1), Behaviour::Direct);
    bench.fake.moves(X_TOUCH, note(104), Raw::seven(127));
    bench.tick();
    bench.fake.desk().devices[0].connection = 7;
    bench.show.master = 0.25;
    bench.fake.sent(X_TOUCH);
    Bench::pause(80);
    bench.tick();
    let expected = sl_midi::control::encode(bend(1), sl_midi::control::scaled(0.25, 16383), 16383);
    assert!(bench.fake.sent(X_TOUCH).contains(&expected));
}

#[test]
fn switching_between_edit_and_live_refreshes_everything() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, cc(32), Behaviour::Toggle);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(NANO);
    Bench::pause(80);
    bench.show.mode = Mode::Live;
    bench.tick();
    assert!(bench.fake.sent(NANO).contains(&vec![0xB0, 32, 0]), "sent again though nothing changed");
}

#[test]
fn another_show_refreshes_everything() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, cc(32), Behaviour::Toggle);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(NANO);
    Bench::pause(80);
    bench.midi.show_replaced();
    bench.tick();
    assert!(bench.fake.sent(NANO).contains(&vec![0xB0, 32, 0]));
}

#[test]
fn mackie_strips_show_what_their_faders_drive() {
    let mut bench = Bench::new(&[X_TOUCH]);
    bench.assign(intensity(0), X_TOUCH, bend(2), Behaviour::Direct);
    Bench::pause(80);
    bench.tick();
    let sent = bench.fake.sent(X_TOUCH);
    let strip = [0xF0, 0x00, 0x00, 0x66, 0x14, 0x12, 7, b'S', b'p', b'o', b't', b' ', b'1', b' ', 0xF7];
    assert!(sent.iter().any(|b| b.starts_with(&strip)), "second strip: {sent:?}");
}

#[test]
fn a_full_queue_is_tried_again() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, cc(32), Behaviour::Toggle);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(NANO);
    Bench::pause(80);
    bench.fake.desk().full = true;
    bench.show.blackout = true;
    bench.tick();
    bench.fake.desk().full = false;
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent(NANO).contains(&vec![0xB0, 32, 127]));
}

#[test]
fn a_message_the_device_refused_is_said_again_with_everything() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::blackout(), NANO, cc(32), Behaviour::Toggle);
    Bench::pause(80);
    bench.tick();
    bench.fake.sent(NANO);
    // The driver refused a message for good: the device's light may be
    // wrong, so all it shows is sent again.
    bench.fake.desk().devices[0].missed = 1;
    Bench::pause(80);
    bench.tick();
    assert!(bench.fake.sent(NANO).contains(&vec![0xB0, 32, 0]));
}

// ------------------------------------------------------------------ view

#[test]
fn the_interfaces_view_lists_the_devices_their_profiles_and_the_absent() {
    let mut bench = Bench::new(&[APC, "Clavier"]);
    bench.assign(MidiTarget::master(), "Vieux contrôleur", cc(7), Behaviour::Pickup);
    bench.show.midi_map.set_profile("Clavier", Some("Mackie Control".to_owned()));
    bench.show.midi_map.set_on(APC, false);
    bench.tick();
    let rows = bench.midi.rows(&bench.show);
    assert_eq!(rows.len(), 3);
    let apc = rows.iter().find(|r| r.name == APC).unwrap();
    assert_eq!((apc.profile.as_str(), apc.on, apc.plugged), ("Akai APC mini mk2", false, true));
    let keyboard = rows.iter().find(|r| r.name == "Clavier").unwrap();
    assert_eq!((keyboard.profile.as_str(), keyboard.proposed.as_str(), keyboard.chosen.as_deref()), ("Mackie Control", "Générique", Some("Mackie Control")));
    let absent = rows.iter().find(|r| r.name == "Vieux contrôleur").unwrap();
    assert!(!absent.plugged);
    assert_eq!(bench.fake.desk().off, BTreeSet::from([APC.to_owned()]), "the background threads are told");
}

#[test]
fn without_midi_everything_still_runs() {
    let mut midi = Midi::without_devices();
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    midi.input(&mut show, 0.0);
    midi.feedback(&show);
    assert!(midi.rows(&show).is_empty() && midi.problems().is_empty());
    assert_eq!(midi.profile_names().next(), Some(GENERIC));
}

#[test]
fn a_key_assigned_to_cut_the_lasers_cuts_them_and_never_lights_them() {
    let mut bench = Bench::new(&[NANO]);
    bench.assign(MidiTarget::laser_cut(), NANO, note(40), Behaviour::Trigger);
    bench.show.laser_on = true;
    bench.tick();
    assert!(bench.show.laser_on, "nothing but the key cuts them");
    for _ in 0..2 {
        bench.fake.moves(NANO, note(40), Raw::seven(127));
        bench.tick();
        bench.fake.moves(NANO, note(40), Raw::seven(0));
        bench.tick();
        assert!(!bench.show.laser_on, "cut at the first press, still cut at the next");
    }
}
