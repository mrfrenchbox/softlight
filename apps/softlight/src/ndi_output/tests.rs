//! Which outputs are sent, under which name and size; then the whole way on
//! the graphics card, through a made-up NDI (`sl_ndi::fake`): drawn, read
//! back, sent, received. The card is lent by `gpu_bench`.

use std::path::Path;
use std::time::{Duration, Instant};

use sl_ndi::NdiReader;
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
    let start: Start = Box::new(|name| Broadcast::start_with(name, || Err("pas de NDI".to_owned())));
    let mut stream = Stream::new(&start, "a".into());
    stream.take_name(&start, "ab".into(), 0.0);
    stream.take_name(&start, "abc".into(), 0.9);
    stream.take_name(&start, "abc".into(), 1.8);
    assert_eq!(stream.name, "a");
    stream.take_name(&start, "abc".into(), 2.0);
    assert_eq!(stream.name, "abc");
}

/// Softlight's window drawn without one, its outputs sent through the
/// made-up NDI.
struct Rig {
    card: gpu_bench::Lent,
    rs: RenderState,
    ctx: egui::Context,
    ndi: NdiOutputs,
    show: Show,
    layers: Layers,
    time: f64,
}

impl Rig {
    fn new(show: Show) -> Option<Self> {
        let card = gpu_bench::card("ndi_output::tests")?;
        let rs = card.render_state();
        let runtime = sl_ndi::fake::runtime().expect("rustc builds the made-up runtime");
        let ndi = NdiOutputs::starting(move |name| {
            let runtime = runtime.clone();
            Broadcast::start_with(name, move || Ok(runtime.clone()))
        });
        Some(Self { card, rs, ctx: egui::Context::default(), ndi, show, layers: Layers::default(), time: 0.0 })
    }

    fn frame(&mut self) -> NdiStates {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput { time: Some(self.time), ..Default::default() };
        let mut states = NdiStates::new();
        let mut full = self.ctx.run_ui(input, |ui| states = self.ndi.follow(ui.ctx(), Some(&self.rs), &self.show, &self.layers));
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
    fn until(&mut self, what: &str, mut done: impl FnMut(&NdiStates) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done(&self.frame()) {
            assert!(Instant::now() < limit, "never came: {what}");
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

/// The colour in the middle of what is received, and its size.
fn middle(reader: &NdiReader) -> Option<((u32, u32), [u8; 3])> {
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
    let runtime = sl_ndi::fake::runtime().unwrap();
    rig.until("the source", |states| matches!(&states[&7], BroadcastState::Ready { name, .. } if name == "PC-FAUX (softlight - Essai)"));
    assert!(rig.ndi.streams[&7].made < 0.0, "nobody receives: nothing is drawn");

    let reader = NdiReader::open_with("PC-FAUX (softlight - Essai)".into(), move || Ok(runtime.clone()));
    let near = |seen: Option<((u32, u32), [u8; 3])>, wanted: u8| seen.is_some_and(|(size, c)| size == (320, 180) && c.iter().all(|v| v.abs_diff(wanted) <= 1));
    rig.until("the white pattern", |_| near(middle(&reader), 255));
    rig.show.outputs[0].settings.brightness = 0.5;
    rig.until("half its light", |_| near(middle(&reader), 128));

    rig.show.blackout = true;
    rig.until("the emergency black", |_| near(middle(&reader), 0));
    rig.show.blackout = false;
    rig.until("the picture again", |_| near(middle(&reader), 128));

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
    let runtime = sl_ndi::fake::runtime().unwrap();
    let reader = NdiReader::open_with("PC-FAUX (softlight - Mesure)".into(), move || Ok(runtime.clone()));
    rig.until("a picture", |_| reader.latest().is_some());
    let (mut spent, mut seen, mut last) = (Duration::ZERO, 0, 0);
    let began = Instant::now();
    for frame in 0..FRAMES {
        let since = Instant::now();
        rig.time += 1.0 / 60.0;
        let input = egui::RawInput { time: Some(rig.time), ..Default::default() };
        let mut full = rig.ctx.run_ui(input, |ui| drop(rig.ndi.follow(ui.ctx(), Some(&rig.rs), &rig.show, &rig.layers)));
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
