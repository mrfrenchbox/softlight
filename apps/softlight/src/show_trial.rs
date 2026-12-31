//! The whole show tried by the machine, without any window: a show file is
//! opened as softlight opens it, every scene, cue and big timeline is
//! played, and what comes out is checked (`checks.rs`): values within
//! bounds, light where some is expected, everything dark in a blackout,
//! the same show after a save.
//!
//! Two sizes:
//! - `fabricated.rs`: a small show made here, with the other tests, no
//!   file and no graphics card needed;
//! - `whole.rs`: a real show file, on demand (its doc gives the command),
//!   with the pictures drawn on the graphics card.
//!
//! `frame_time.rs` measures what a frame costs with heavy masks.
//!
//! Only for tests. Nothing here reaches outside: no DMX box, no network,
//! no sound, no window.

mod checks;
mod eyes;
mod fabricated;
mod frame_time;
mod whole;

use std::path::Path;
use std::time::Instant;

use sl_engine::Frames;

use crate::missing_files::Missing;
use crate::model::Show;
use crate::pixel_map::Sampled;
use crate::session::{Current, Session};
use crate::tick::Ticking;
use crate::{document, patch_bridge, real_types};

/// Seconds between two ticks: the window's pace.
const STEP: f64 = 1.0 / 60.0;

/// A show and its patch, played tick by tick on a clock of its own.
pub(super) struct Bench {
    pub show: Show,
    pub patch: sl_show::Show,
    /// The DMX of the last tick.
    pub frames: Frames,
    /// The show's clock, in seconds.
    pub now: f64,
    buffers: patch_bridge::Buffers,
}

impl Bench {
    pub fn new(show: Show, patch: sl_show::Show) -> Self {
        Self { show, patch, frames: Frames::default(), now: 0.0, buffers: patch_bridge::Buffers::default() }
    }

    /// One tick, `STEP` later: the show played and its DMX computed by the
    /// application's own code (`Ticking::send`), pixel-mapped fixtures
    /// taking the pictures of `sampled`. The inputs of a real tick
    /// (controllers, phones, sound) are left out: there are none, and
    /// some would open a device.
    pub fn tick(&mut self, sampled: &Sampled) {
        self.now += STEP;
        real_types::sync(&mut self.show, &self.patch);
        self.show.update(self.now);
        let mut ticking = Ticking {
            patch: &self.patch,
            sampled,
            buffers: &mut self.buffers,
            dmx: &mut crate::dmx_output::DmxOutput::default(),
            frames: &mut self.frames,
            ticks: &mut crate::perf::TickLog::default(),
            midi: &mut crate::midi::Midi::without_devices(),
            pads: &mut crate::pads::Pads::without_devices(),
            remote: &mut crate::remote::Remote::default(),
            osc: &mut crate::osc::Osc::default(),
            listen: &mut crate::listen::Listen::without_devices(),
            sound: &mut crate::sound::Sound::default(),
            timecode: &mut crate::timecode::Timecodes::default(),
            lasers: &mut crate::laser_output::LaserLinks::without_devices(),
            shared: &mut crate::shared_output::SharedOutputs::default(),
            frame: Some((self.now, Instant::now())),
        };
        ticking.send(&mut self.show);
    }
}

/// A show file opened as softlight does (`DesignApp::load`).
pub(super) struct Opened {
    pub session: Session,
    pub show: Show,
    pub patch: sl_show::Show,
    pub warnings: Vec<String>,
    pub missing: Missing,
}

/// Opens the show at `path`; `materials`: the user's materials folder
/// (a show carries copies of its own, so it may be missing).
pub(super) fn open(path: &Path, materials: &Path) -> Result<Opened, String> {
    let (session, canvas, data) = Session::open(path, materials).map_err(|e| e.to_string())?;
    let canvas = canvas.ok_or("show sans canevas")?;
    let document::Opened { mut show, mut warnings, missing } = document::from_text_with(&canvas, materials, &[], session.materials_text())?;
    warnings.extend(patch_bridge::repair_links(&mut show));
    let patch = sl_show::Show::from_data(data);
    real_types::sync(&mut show, &patch);
    patch_bridge::sync_addresses(&mut show, &patch);
    Ok(Opened { session, show, patch, warnings, missing })
}

/// The canvas as a show file holds it.
pub(super) fn canvas_text(show: &Show) -> String {
    document::to_saved_text_with(show, &[], &mut document::SceneTexts::default()).unwrap()
}

/// Saves `show` to `path` as Ctrl+S does, then opens that file again.
pub(super) fn saved_and_opened(session: &mut Session, show: &Show, patch: &sl_show::Show, path: &Path) -> Opened {
    session.set_materials(crate::material_copies::text_of(show));
    session.save_as(path, Current { canvas: &canvas_text(show), patch }).unwrap();
    open(path, &show.materials_dir).unwrap()
}
