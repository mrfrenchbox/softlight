//! A real show file tried whole, on demand:
//!
//! ```text
//! cargo test --release -p softlight -- --ignored --nocapture the_whole_show
//! ```
//!
//! - `SOFTLIGHT_SHOW`: the show file; without it, the public demonstration
//!   show, `~/softlight-show-public`. It is copied first: the file itself
//!   is never touched.
//! - `SOFTLIGHT_MATERIALS`: the user's materials folder, for a show saved
//!   without copies of them; read only.
//! - `SOFTLIGHT_IMAGES`: a folder, to keep a picture of the outputs (one
//!   below the other) for every scene, cue and look at a timeline.
//!
//! It opens the show, finds its media in the show's folder, plays every
//! scene, every cue over its bank's first scene and every big timeline to
//! its end, saves and opens again. At every tick the checks of `checks.rs`
//! are made; at every step the outputs are drawn, with and without the
//! blackout. All that is wrong is listed at the end, together.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::eyes::{self, Eyes};
use super::{Bench, STEP, canvas_text, checks, open, saved_and_opened};
use crate::media::{Category, Source};
use crate::missing_files;
use crate::model::Show;
use crate::outputs::{Output, OutputKind};
use crate::show_timeline::Clock;
use crate::state::Setting;

/// Seconds a scene or a cue is played for before it is looked at.
const SECONDS: f64 = 1.5;
/// Ticks for one computing of the pictures, while nobody looks: the light
/// is checked at every tick, the pictures only have to keep up.
const TICKS_PER_PICTURE: usize = 4;
/// Times a big timeline is looked at.
const LOOKS: u32 = 24;

/// The trial in progress: the show, its pictures, what was found wrong.
struct Trial {
    bench: Bench,
    eyes: Eyes,
    /// What is wrong, once each.
    wrong: BTreeSet<String>,
    images: Option<PathBuf>,
    /// Pictures expected on an output, and seen.
    seen: usize,
    /// Fixtures asked light of when the show was looked at.
    lit: usize,
}

/// The show file asked for.
fn asked() -> PathBuf {
    std::env::var_os("SOFTLIGHT_SHOW").map_or_else(|| std::env::home_dir().expect("no home folder: give SOFTLIGHT_SHOW").join("softlight-show-public/Show demo softlight.softlight"), PathBuf::from)
}

/// `name` as a file's name.
fn file_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect()
}

impl Trial {
    fn note(&mut self, what: &str, wrong: Vec<String>) {
        self.wrong.extend(wrong.into_iter().map(|w| format!("{what} : {w}")));
    }

    /// Plays `seconds` as fast as the machine goes, checking every tick.
    fn play(&mut self, what: &str, seconds: f64) {
        let end = self.bench.now + seconds;
        for tick in 0.. {
            if self.bench.now >= end {
                break;
            }
            if tick % TICKS_PER_PICTURE == 0 {
                self.eyes.frame(&mut self.bench);
            } else {
                self.bench.tick(self.eyes.layers.sampled());
            }
            let Bench { show, patch, frames, .. } = &self.bench;
            let wrong = [checks::values(show), checks::dmx(patch, frames), checks::still_lit(show, patch, frames), checks::moved_by_blackout(patch, frames), checks::lasers(show)].concat();
            self.note(what, wrong);
        }
        crate::gpu_bench::finished(&self.eyes.rs.device);
    }

    /// Looks at every output: lit where something plays, black in a
    /// blackout; and at the media playing, that none of them failed.
    fn look(&mut self, what: &str) {
        let expected = eyes::expected_lit(&self.bench.show);
        let dark = self.eyes.never_lit(&mut self.bench, expected.clone(), eyes::PATIENCE);
        self.seen += expected.len() - dark.len();
        let (asked, unlit) = checks::unlit(&self.bench.show, &self.bench.patch, &self.bench.frames);
        self.lit += asked;
        self.note(what, unlit);
        let names: Vec<String> = dark.iter().map(|o| format!("la sortie « {} » reste noire", self.bench.show.outputs[*o].name)).collect();
        self.note(what, names);
        let failed = self.failed_media();
        self.note(what, failed);
        if let Some(images) = self.images.clone() {
            eyes::write(&self.eyes.outputs(&self.bench).0, &images.join(format!("{}.png", file_name(what))));
        }
        self.look_dark(what);
    }

    /// The blackout on for two ticks: every output black, no light sent.
    fn look_dark(&mut self, what: &str) {
        self.bench.show.blackout = true;
        self.play(&format!("{what}, au noir"), 2.0 * STEP);
        let (_, lit) = self.eyes.outputs(&self.bench);
        // A laser's preview shows its forbidden zones even then: its points
        // are looked at instead (`checks::lasers`).
        let lit = self.bench.show.outputs.iter().zip(lit).filter(|(o, lit)| *lit > 0 && o.kind != OutputKind::Laser).map(|(o, _)| format!("la sortie « {} » n'est pas noire", o.name)).collect();
        self.note(&format!("{what}, au noir"), lit);
        self.bench.show.blackout = false;
        self.play(what, STEP);
    }

    /// Why a media on a surface cannot play, if one cannot.
    fn failed_media(&self) -> Vec<String> {
        let show = &self.bench.show;
        let playing: BTreeSet<usize> = (0..show.surfaces.len()).filter_map(|i| show.output.media(Setting::SurfaceMedia(i))).collect();
        let why = |media: &crate::media::Media| match &media.source {
            Source::File(path) if media.category == Category::Video => self.eyes.assets.video_error(path),
            _ => self.eyes.layers.shader_error(media).map(str::to_owned),
        };
        playing.into_iter().filter_map(|m| show.library.get(m)).filter_map(|m| Some(format!("« {} » ne joue pas : {}", m.name, why(m)?))).collect()
    }

    fn scenes(&mut self) {
        for index in 0..self.bench.show.scenes.len() {
            let what = format!("scène {:02} {}", index + 1, self.bench.show.scenes[index].name);
            self.bench.show.launch_scene(index);
            self.play(&what, SECONDS + f64::from(self.bench.show.scenes[index].fade));
            self.look(&what);
            self.bench.show.stop_timeline();
        }
    }

    /// Each cue alone, over the first scene of its bank.
    fn cues(&mut self) {
        for index in 0..self.bench.show.cues.len() {
            let what = format!("cue {:03} {}", index + 1, self.bench.show.cues[index].name);
            let bank = self.bench.show.cues[index].cell.map(|c| c.bank);
            let base = self.bench.show.scenes.iter().position(|s| s.cell.map(|c| c.bank) == bank).unwrap_or(0);
            if self.bench.show.current_scene != Some(base) {
                self.bench.show.launch_scene(base);
                self.play(&what, SECONDS + f64::from(self.bench.show.scenes[base].fade));
            }
            self.bench.show.start_cue(index);
            self.play(&what, SECONDS / 2.0);
            self.look(&what);
            self.bench.show.stop_cue(index);
            self.play(&what, STEP);
        }
    }

    /// Each big timeline from its start to its end. One that follows a
    /// timecode is counted in seconds instead: nobody sends any here.
    fn timelines(&mut self) {
        for index in 0..self.bench.show.timelines.len() {
            let timeline = &mut self.bench.show.timelines[index];
            if matches!(timeline.clock, Clock::Timecode { .. }) {
                timeline.clock = Clock::seconds();
            }
            let what = format!("timeline {} {}", index + 1, timeline.name);
            let per_second = if timeline.clock == Clock::Tempo { f64::from(self.bench.show.bpm) / 60.0 } else { 1.0 };
            let seconds = self.bench.show.timelines[index].length / per_second;
            self.bench.show.start_timeline(index, 0.0);
            for look in 1..=LOOKS {
                self.play(&what, seconds / f64::from(LOOKS));
                self.look(&format!("{what}, {look:02} sur {LOOKS}"));
            }
            self.play(&what, 1.0);
            self.bench.show.stop_timeline();
        }
    }
}

/// The canvas without what playing changes on purpose: what is live.
fn at_rest(show: &Show) -> serde_json::Value {
    let mut canvas: serde_json::Value = serde_json::from_str(&canvas_text(show)).unwrap();
    canvas.as_object_mut().unwrap().remove("live");
    canvas
}

/// The parts of two canvases that differ, by name.
fn differences(a: &serde_json::Value, b: &serde_json::Value) -> Vec<String> {
    let parts = a.as_object().unwrap();
    parts.iter().filter(|(name, value)| b.get(name) != Some(value)).map(|(name, _)| format!("« {name} » a changé")).collect()
}

#[test]
#[ignore = "un vrai fichier de show, à la demande"]
fn the_whole_show_plays_without_a_fault() {
    let (file, folder) = (asked(), tempfile::tempdir().unwrap());
    let copy = folder.path().join("essai.softlight");
    std::fs::copy(&file, &copy).unwrap_or_else(|e| panic!("{} : {e}", file.display()));
    let materials = folder.path().join("materiaux");
    std::fs::create_dir(&materials).unwrap();
    if let Some(own) = std::env::var_os("SOFTLIGHT_MATERIALS") {
        for entry in std::fs::read_dir(own).unwrap().flatten().filter(|e| e.path().is_file()) {
            std::fs::copy(entry.path(), materials.join(entry.file_name())).unwrap();
        }
    }
    let mut opened = open(&copy, &materials).unwrap();
    println!("avertissements à l'ouverture : {:#?}", opened.warnings);
    let found = missing_files::search(&opened.missing, file.parent().unwrap_or(Path::new(".")), &materials);
    missing_files::apply(&mut opened.show, &found);

    let Some(eyes) = Eyes::open("show_trial") else { panic!("cet essai demande une carte graphique") };
    let mut trial = Trial { bench: Bench::new(opened.show, opened.patch), eyes, wrong: BTreeSet::new(), images: std::env::var_os("SOFTLIGHT_IMAGES").map(PathBuf::from), seen: 0, lit: 0 };
    trial.note("ouverture", found.still.media.iter().map(|p| format!("introuvable : {}", p.display())).collect());
    trial.note("ouverture", found.still.materials.iter().map(|m| format!("matériau introuvable : {m}")).collect());

    // Without an output nobody would look at the surfaces.
    if trial.bench.show.outputs.is_empty() && !trial.bench.show.surfaces.is_empty() {
        let all = trial.bench.show.surfaces.iter().map(crate::surfaces::Surface::reach_bounds).reduce(egui::Rect::union).unwrap();
        trial.bench.show.outputs = crate::outputs::with_own_ids(vec![Output::new("Essai", OutputKind::Projector, all, (1920, 1080))]);
    }

    // Saved and opened again: the same show, to the letter.
    let reopened = saved_and_opened(&mut opened.session, &trial.bench.show, &trial.bench.patch, &folder.path().join("deux.softlight"));
    trial.note("enregistré puis rouvert", differences(&at_rest(&trial.bench.show), &at_rest(&reopened.show)));
    if canvas_text(&trial.bench.show) != canvas_text(&reopened.show) || trial.bench.patch.data() != reopened.patch.data() {
        trial.note("enregistré puis rouvert", vec!["le show n'est pas identique".to_owned()]);
    }

    Eyes::plug_cameras(&trial.bench.show);
    // The lasers may light up: the blackout has something to cut.
    trial.bench.show.laser_on = true;
    let before = at_rest(&trial.bench.show);
    trial.scenes();
    trial.cues();
    let played = at_rest(&trial.bench.show);
    trial.note("après avoir tout joué", differences(&before, &played));
    trial.timelines();

    let show = &trial.bench.show;
    println!("{} scènes, {} cues, {} timelines, {} sorties ", show.scenes.len(), show.cues.len(), show.timelines.len(), show.outputs.len());
    println!("{} images attendues et vues, {} fois un projecteur attendu allumé", trial.seen, trial.lit);
    println!("{} défauts : {:#?}", trial.wrong.len(), trial.wrong);
    assert!(trial.seen + trial.lit > 0, "ni image ni lumière : l'essai n'a rien essayé");
    assert!(trial.wrong.is_empty());
}
