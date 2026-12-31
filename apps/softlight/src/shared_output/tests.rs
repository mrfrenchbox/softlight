//! Which outputs are sent, under which name and size; then the whole way on
//! the graphics card, through a made-up NDI (`sl_share::fake`): drawn, read
//! back, sent, received. The card is lent by `gpu_bench`.

use std::path::Path;
use std::time::{Duration, Instant};

use sl_share::ShareReader;
use sl_video::Pixels;

use super::*;
use crate::gpu_bench;
use crate::outputs::{Destination, LedWall, Pattern};

fn projector(name: &str, id: u64) -> Output {
    let mut output = Output::new(name, OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (320, 180));
    (output.id, output.ndi) = (id, true);
    output
}

fn show_of(outputs: Vec<Output>) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    (show.outputs, show.video_on) = (outputs, true);
    show
}

#[test]
fn only_active_outputs_that_ask_for_it_are_sent_each_under_its_own_name() {
    let mut off = projector("Éteinte", 3);
    off.enabled = false;
    let mut laser = Output::new_laser("Laser", Pos2::ZERO);
    (laser.id, laser.ndi) = (4, true);
    let mut plain = projector("Écran", 5);
    plain.ndi = false;
    let show = show_of(vec![projector("Face", 1), projector("Face", 2), off, laser, plain]);
    assert_eq!(names(&show), BTreeMap::from([(1, "softlight - Face".to_owned()), (2, "softlight - Face #2".to_owned())]));
}

#[test]
fn the_picture_sent_has_the_screen_s_size_and_a_giant_one_is_shrunk() {
    let mut output = projector("Face", 1);
    assert_eq!(sent_size(&output), (320, 180));
    output.resolution = (8192, 1024);
    assert_eq!(sent_size(&output), (4096, 512));
    output.kind = OutputKind::LedScreen;
    output.set_wall(LedWall { pixel_exact: true, ..LedWall::new_default() });
    assert_eq!(sent_size(&output), output.wall().input, "the processor's whole picture");
}

#[test]
fn a_name_being_typed_does_not_start_a_source_per_letter() {
    let mut stream = Stream::new("a".into());
    stream.take_name("ab".into(), 0.0);
    stream.take_name("abc".into(), 0.9);
    stream.take_name("abc".into(), 1.8);
    assert_eq!(stream.name, "a");
    stream.take_name("abc".into(), 2.0);
    assert_eq!(stream.name, "abc");
}

#[test]
fn an_output_goes_each_way_it_asks_for_and_this_computer_has() {
    let mut output = projector("Face", 1);
    output.local = true;
    let here: Vec<Way> = Way::ALL.into_iter().filter(|way| way.exists_here()).collect();
    assert_eq!(ways(&output).collect::<Vec<_>>(), here);
    output.ndi = false;
    assert_eq!(is_sent(&output), Way::Local.exists_here(), "a show made on Windows or a Mac sends nothing on Linux");

    let start: Start = Box::new(|_, name| Broadcast::start_with(name, || Err("pas de NDI".to_owned())));
    let mut stream = Stream::new("a".into());
    stream.take_ways(&start, &Way::ALL);
    assert_eq!(stream.sources.keys().copied().collect::<Vec<_>>(), Way::ALL);
    stream.take_ways(&start, &[Way::Local]);
    assert_eq!(stream.sources.keys().copied().collect::<Vec<_>>(), [Way::Local]);
}

/// Softlight's window drawn without one, its outputs sent through the
/// made-up NDI.
struct Rig {
    card: gpu_bench::Lent,
    rs: RenderState,
    ctx: egui::Context,
    shared: SharedOutputs,
    show: Show,
    layers: Layers,
    time: f64,
}

impl Rig {
    fn new(show: Show) -> Option<Self> {
        let card = gpu_bench::card("shared_output::tests")?;
        let rs = card.render_state();
        let runtime = sl_share::fake::runtime().expect("rustc builds the made-up runtime");
        let ndi = SharedOutputs::starting(move |_, name| {
            let runtime = runtime.clone();
            Broadcast::start_with(name, move || Ok(runtime.clone()))
        });
        Some(Self { card, rs, ctx: egui::Context::default(), shared: ndi, show, layers: Layers::default(), time: 0.0 })
    }

    fn frame(&mut self) -> SharedStates {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput { time: Some(self.time), ..Default::default() };
        let mut states = SharedStates::new();
        let mut full = self.ctx.run_ui(input, |ui| states = self.shared.follow(ui.ctx(), Some(&self.rs), &self.show, &self.layers));
        let mut renderer = self.rs.renderer.write();
        for (id, deltas) in full.textures_delta.set.drain() {
            deltas.iter().for_each(|delta| renderer.update_texture(&self.rs.device, &self.rs.queue, id, delta));
        }
        full.textures_delta.clear();
        drop(renderer);
        gpu_bench::finished(&self.card.device);
        states
    }

    /// Frames until `done`, a few seconds at most.
    fn until(&mut self, what: &str, mut done: impl FnMut(&SharedStates) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done(&self.frame()) {
            assert!(Instant::now() < limit, "never came: {what}");
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

/// The colour in the middle of what is received, and its size.
fn middle(reader: &ShareReader) -> Option<((u32, u32), [u8; 3])> {
    let picture = reader.latest()?;
    let Pixels::Rgba { data, .. } = picture.pixels() else { return None };
    let (w, h) = picture.size();
    let at = ((h / 2 * w + w / 2) * 4) as usize;
    Some(((w, h), [data[at], data[at + 1], data[at + 2]]))
}

#[test]
fn an_output_is_received_as_its_screen_shows_it_and_the_blackout_too() {
    let mut output = projector("Essai", 7);
    (output.settings.pattern, output.destination) = (Pattern::White, Destination::Preview);
    let Some(mut rig) = Rig::new(show_of(vec![output])) else { return };
    let runtime = sl_share::fake::runtime().unwrap();
    rig.until("the source", |states| matches!(&states[&(7, Way::Ndi)], BroadcastState::Ready { name, .. } if name == "PC-FAUX (softlight - Essai)"));
    assert!(rig.shared.streams[&7].made < 0.0, "nobody receives: nothing is drawn");

    let reader = ShareReader::open_with("PC-FAUX (softlight - Essai)".into(), move || Ok(runtime.clone()));
    let near = |seen: Option<((u32, u32), [u8; 3])>, wanted: u8| seen.is_some_and(|(size, c)| size == (320, 180) && c.iter().all(|v| v.abs_diff(wanted) <= 1));
    rig.until("the white pattern", |_| near(middle(&reader), 255));
    rig.show.outputs[0].settings.brightness = 0.5;
    rig.until("half its light", |_| near(middle(&reader), 128));

    rig.show.blackout = true;
    rig.until("the emergency black", |_| near(middle(&reader), 0));
    rig.show.blackout = false;
    rig.until("the picture again", |_| near(middle(&reader), 128));

    // Every window hidden, or held by a file dialog: only ticks.
    rig.show.now = rig.time;
    rig.show.blackout = true;
    rig.shared.darken(&rig.show);
    let black = |what: &str| {
        let limit = Instant::now() + Duration::from_secs(5);
        while !near(middle(&reader), 0) {
            assert!(Instant::now() < limit, "never came: {what}");
            std::thread::sleep(Duration::from_millis(4));
        }
    };
    black("the emergency black without a frame");
    rig.show.blackout = false;
    rig.until("the picture with the window", |_| near(middle(&reader), 128));
    rig.show.video_on = false;
    rig.shared.darken(&rig.show);
    assert!(rig.shared.streams.is_empty());
    black("« Vidéo » off without a frame");
    rig.show.video_on = true;
    rig.until("the picture of a new source", |_| near(middle(&reader), 128));

    rig.show.video_on = false;
    assert!(rig.frame().is_empty(), "« Vidéo » off: no source");
    rig.until("black, last", |_| near(middle(&reader), 0));
}

/// How long a frame takes with an output in full HD received by a program:
/// what `follow` costs the window's thread, and the pictures received.
/// `cargo test --release -p softlight -- --ignored --nocapture cost_of_an_output`
#[test]
#[ignore = "measure, on demand"]
fn cost_of_an_output_sent_in_full_hd() {
    const FRAMES: u32 = 300;
    let mut output = projector("Mesure", 9);
    (output.settings.pattern, output.resolution) = (Pattern::Grid, (1920, 1080));
    let Some(mut rig) = Rig::new(show_of(vec![output])) else { return };
    let runtime = sl_share::fake::runtime().unwrap();
    let reader = ShareReader::open_with("PC-FAUX (softlight - Mesure)".into(), move || Ok(runtime.clone()));
    rig.until("a picture", |_| reader.latest().is_some());
    let (mut spent, mut seen, mut last) = (Duration::ZERO, 0, 0);
    let began = Instant::now();
    for frame in 0..FRAMES {
        let since = Instant::now();
        rig.time += 1.0 / 60.0;
        let input = egui::RawInput { time: Some(rig.time), ..Default::default() };
        let mut full = rig.ctx.run_ui(input, |ui| drop(rig.shared.follow(ui.ctx(), Some(&rig.rs), &rig.show, &rig.layers)));
        full.textures_delta.clear();
        spent += since.elapsed();
        std::thread::sleep((began + (frame + 1) * Duration::from_micros(16_667)).saturating_duration_since(Instant::now()));
        let now = reader.latest().map_or(0, |p| p.serial());
        seen += u32::from(now != last);
        last = now;
    }
    eprintln!("{:.2} ms par image, {seen} images reçues sur {FRAMES}", spent.as_secs_f64() * 1000.0 / f64::from(FRAMES));
    assert!(seen > FRAMES * 9 / 10, "{seen}");
}
