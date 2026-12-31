//! `Midi` with this computer's real MIDI system and a controller that is a
//! program: a virtual port. Only the hardware is missing: the listing, the
//! opening, the driver's threads and both directions are the real ones.
//!
//! On demand (`cargo test -p softlight -- --ignored virtual_port`): a
//! computer without a MIDI system, like GitHub's, has none to try. Only the
//! test's own port is opened, never a controller plugged in; a softlight
//! already running does see it, so it only speaks on channel 16, which no
//! older show listens to.

use midir::os::unix::{VirtualInput, VirtualOutput};
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use sl_midi::backend::{Backend, InputPort, OutputPort, Port, Sink};
use sl_midi::hub::Hub;
use sl_midi::midir_backend::MidirBackend;

use super::*;

/// The controller's name.
const NAME: &str = "Essai softlight";
/// Nothing takes longer than this, two listings included.
const LIMIT: Duration = Duration::from_secs(8);

/// The computer's ports, but only the test's own.
struct OnlyOurs {
    real: MidirBackend,
    inputs: Vec<usize>,
    outputs: Vec<usize>,
}

/// The ports of the test among `listed`, and their places.
fn ours(listed: Vec<Port>) -> (Vec<usize>, Vec<Port>) {
    listed.into_iter().enumerate().filter(|(_, p)| p.name.contains(NAME)).unzip()
}

impl Backend for OnlyOurs {
    fn inputs(&mut self) -> Result<Vec<Port>, String> {
        let (places, ports) = ours(self.real.inputs()?);
        self.inputs = places;
        Ok(ports)
    }
    fn outputs(&mut self) -> Result<Vec<Port>, String> {
        let (places, ports) = ours(self.real.outputs()?);
        self.outputs = places;
        Ok(ports)
    }
    fn open_input(&mut self, index: usize, name: &str, sink: Sink) -> Result<Box<dyn InputPort>, String> {
        self.real.open_input(self.inputs[index], name, sink)
    }
    fn open_output(&mut self, index: usize, name: &str) -> Result<Box<dyn OutputPort>, String> {
        self.real.open_output(self.outputs[index], name)
    }
}

/// The controller: what it sends, and what it was told.
struct Controller {
    keys: MidiOutputConnection,
    _lights: MidiInputConnection<()>,
    told: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Controller {
    fn plug() -> Self {
        let told = Arc::<Mutex<Vec<Vec<u8>>>>::default();
        let heard = Arc::clone(&told);
        let keys = MidiOutput::new(NAME).unwrap().create_virtual("MIDI 1").unwrap();
        let lights = MidiInput::new(NAME).unwrap().create_virtual("MIDI 1", move |_, bytes, ()| heard.lock().unwrap().push(bytes.to_vec()), ()).unwrap();
        Self { keys, _lights: lights, told }
    }
}

/// Ticks until `done`, or fails with `what`.
fn until(bench: &mut Bench, what: &str, mut done: impl FnMut(&Bench) -> bool) {
    let started = Instant::now();
    while !done(bench) {
        assert!(started.elapsed() < LIMIT, "{what}");
        bench.tick();
        Bench::pause(10);
    }
}

/// A hand moves the fader through `values`.
fn slide<const N: usize>(controller: &mut Controller, bench: &mut Bench, values: [u8; N]) {
    for value in values {
        controller.keys.send(&[0xBF, 20, value]).unwrap();
        Bench::pause(20);
        bench.tick();
    }
}

#[test]
#[ignore = "needs a MIDI system: on demand"]
fn a_virtual_controller_is_learned_drives_the_show_and_hears_back() {
    let mut controller = Controller::plug();
    let mut bench = Bench::new(&[]);
    let backend = OnlyOurs { real: MidirBackend::new(), inputs: Vec::new(), outputs: Vec::new() };
    bench.midi.link = Some(Box::new(Hub::start(Box::new(backend), |_| None).unwrap()));

    until(&mut bench, "le port n'est pas vu, ou pas ouvert", |b| b.midi.devices.list.iter().any(|d| d.input_open && d.output_open));
    let names: Vec<String> = bench.midi.devices.list.iter().map(|d| d.name.to_string()).collect();
    assert_eq!(names, [format!("{NAME}:MIDI 1")], "one controller, without the system's number");

    // softlight's own ports, open now, are not taken for controllers.
    let mut whole = MidirBackend::new();
    let seen: Vec<Port> = whole.inputs().unwrap().into_iter().chain(whole.outputs().unwrap()).collect();
    assert!(!seen.is_empty() && seen.iter().all(|p| !p.name.starts_with("softlight:")), "{seen:?}");

    // Learned from the hand that moves it, as « Assigner au MIDI » does.
    bench.show.midi_learn = Some(intensity(0));
    bench.tick();
    slide(&mut controller, &mut bench, [10, 40, 80, 127]);
    until(&mut bench, "le curseur n'est pas appris", |b| b.show.midi_map.assignments.len() == 1);
    let key = bench.show.midi_map.assignments[0].control.clone();
    assert_eq!((key.device.as_deref(), key.channel, key.number), (Some(names[0].as_str()), 16, 20));

    // It drives, once it has passed the value in place (« prise au passage »).
    slide(&mut controller, &mut bench, [127, 60, 0]);
    slide(&mut controller, &mut bench, [0, 60, 127]);
    until(&mut bench, "le curseur ne règle rien à fond", |b| b.intensity(0) > 0.99);
    slide(&mut controller, &mut bench, [127, 60, 0]);
    until(&mut bench, "le curseur ne règle rien à zéro", |b| b.intensity(0) < 0.01);

    // It hears what the show does without it.
    Bench::pause(400);
    controller.told.lock().unwrap().clear();
    bench.show.live.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    let told = Arc::clone(&controller.told);
    until(&mut bench, "rien ne revient au contrôleur", |_| told.lock().unwrap().iter().any(|m| m.as_slice() == [0xBF, 20, 127]));

    // Unplugged, then plugged in again: the same controller, still assigned.
    drop(controller);
    until(&mut bench, "le débranchement n'est pas vu", |b| b.midi.devices.list.is_empty());
    let mut controller = Controller::plug();
    until(&mut bench, "rebranché, il n'est pas rouvert", |b| b.midi.devices.list.iter().any(|d| d.input_open && d.output_open));
    // Its fader was left at the bottom: up to the value in place, then down.
    slide(&mut controller, &mut bench, [40, 90, 126]);
    slide(&mut controller, &mut bench, [127, 60, 0]);
    until(&mut bench, "rebranché, il ne règle plus rien", |b| b.intensity(0) < 0.01);
}
