//! Outputs sent over the network with NDI (« Envoyer aussi en NDI » in an
//! output's inspector, `Output::ndi`): what the output's screen would show,
//! calibration included, as a source any program of the network can read.
//! Beside the output's screen, or without one.
//!
//! A picture is made only while some program receives it, 72 times a second
//! at most: drawn as an output window is, into a picture on the graphics
//! card (`grab`), read back without waiting, a frame or two late, and sent
//! by a thread of `sl_ndi::Broadcast`.
//!
//! The emergency blackout does not wait for the card: black goes out at
//! once, and what was on its way is dropped. Black is also sent when the
//! « Vidéo » switch is turned off, and when softlight ends.
//!
//! `NdiOutputs::follow` runs once per frame after the output windows
//! (`output_window::show_windows`), on the window's thread, under the
//! application's lock. As for output windows, no frame is drawn while
//! softlight's own windows are all hidden: the last picture stays then.
//! How the sources are doing is left in `Show::ndi_outputs` for the views.

mod grab;

use std::collections::BTreeMap;
use std::time::Duration;

use eframe::egui_wgpu::RenderState;
use egui::{Pos2, Rect, Vec2};
use sl_ndi::{Broadcast, BroadcastState};

use crate::canvas_draw::{Scene, Transform};
use crate::layers::Layers;
use crate::model::Show;
use crate::outputs::{Output, OutputKind};
use grab::Grabber;

/// Seconds between two pictures, at least: every frame of a screen up to 75
/// a second, one out of two above.
const GAP: f64 = 1.0 / 76.0;
/// Seconds a new name must stay before the source takes it: not one source
/// per letter typed.
const NAME_SETTLES: f64 = 1.0;
/// Longest side sent, in pixels: a larger output is sent smaller.
const LONGEST: u32 = 4096;
/// How long softlight waits, when it ends, for black to go out.
const PATIENCE: Duration = Duration::from_millis(300);

/// How each output's source is doing, by output (`Output::id`).
pub type NdiStates = BTreeMap<u64, BroadcastState>;

/// Starts a source of that name.
type Start = Box<dyn Fn(String) -> Broadcast + Send>;

/// One output being sent.
struct Stream {
    name: String,
    broadcast: Broadcast,
    grabber: Grabber,
    /// When the last picture was made, in seconds.
    made: f64,
    /// Black was sent for the blackout going on.
    dark: bool,
    /// The output's name changed, and since when.
    renamed: Option<(String, f64)>,
}

/// The outputs being sent.
pub struct NdiOutputs {
    streams: BTreeMap<u64, Stream>,
    start: Start,
}

impl Default for NdiOutputs {
    fn default() -> Self {
        Self::starting(Broadcast::start)
    }
}

/// Whether `output` is sent over the network while « Vidéo » is on. A laser
/// has no picture.
#[must_use]
pub fn is_sent(output: &Output) -> bool {
    output.ndi && output.enabled && output.kind != OutputKind::Laser
}

/// The names of the sources, by output: the output's own, with a number
/// when another one has it already.
fn names(show: &Show) -> BTreeMap<u64, String> {
    let mut given: BTreeMap<u64, String> = BTreeMap::new();
    for output in show.outputs.iter().filter(|o| is_sent(o)) {
        let plain = format!("softlight - {}", output.name.trim());
        let name = (1..).map(|n| if n == 1 { plain.clone() } else { format!("{plain} #{n}") }).find(|name| !given.values().any(|taken| taken == name));
        given.extend(name.map(|name| (output.id, name)));
    }
    given
}

/// The size of the picture sent: the screen's own (an LED processor's whole
/// picture for a wall placed in it), smaller when it is past `LONGEST`.
fn sent_size(output: &Output) -> (u32, u32) {
    let (w, h) = if output.pixel_exact() { output.wall().input } else { output.resolution };
    let (w, h) = (w.max(1), h.max(1));
    let longest = w.max(h);
    if longest <= LONGEST {
        return (w, h);
    }
    let shrunk = |side: u32| u32::try_from(u64::from(side) * u64::from(LONGEST) / u64::from(longest)).unwrap_or(LONGEST).max(1);
    (shrunk(w), shrunk(h))
}

impl NdiOutputs {
    fn starting(start: impl Fn(String) -> Broadcast + Send + 'static) -> Self {
        Self { streams: BTreeMap::new(), start: Box::new(start) }
    }

    /// One frame: the sources follow the outputs, and those received by
    /// some program get a picture. How they are doing.
    pub fn follow(&mut self, ctx: &egui::Context, rs: Option<&RenderState>, show: &Show, layers: &Layers) -> NdiStates {
        let now = ctx.input(|i| i.time);
        let names = if show.video_on { names(show) } else { BTreeMap::new() };
        // Letting a source go sends black last.
        self.streams.retain(|id, _| names.contains_key(id));
        for (id, name) in names {
            let Some(output) = show.outputs.iter().find(|o| o.id == id) else { continue };
            let start = &self.start;
            let stream = self.streams.entry(id).or_insert_with(|| Stream::new(start, name.clone()));
            stream.take_name(start, name, now);
            if let Some(rs) = rs {
                stream.send(ctx, rs, &Scene { show, layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: now }, output);
            }
        }
        self.streams.iter().map(|(id, stream)| (*id, stream.broadcast.state())).collect()
    }

    /// Every source ends, in black: another show is in place, or softlight
    /// ends (`stop` then waits a little for it).
    pub fn cut(&mut self) {
        self.streams.clear();
    }

    /// As `cut`, for the end of softlight.
    pub fn stop(&mut self) {
        let streams = std::mem::take(&mut self.streams);
        let ends: Vec<_> = streams.into_values().map(|stream| stream.broadcast.end()).collect();
        let until = std::time::Instant::now() + PATIENCE;
        for end in ends {
            end.wait(until.saturating_duration_since(std::time::Instant::now()));
        }
    }
}

impl Stream {
    fn new(start: &Start, name: String) -> Self {
        Self { broadcast: start(name.clone()), name, grabber: Grabber::default(), made: f64::NEG_INFINITY, dark: false, renamed: None }
    }

    /// Takes a new name once it has settled: a source cannot change its own.
    fn take_name(&mut self, start: &Start, name: String, now: f64) {
        if name == self.name {
            self.renamed = None;
            return;
        }
        match &self.renamed {
            Some((wanted, since)) if *wanted == name => {
                if now - since >= NAME_SETTLES {
                    *self = Self::new(start, name);
                }
            }
            _ => self.renamed = Some((name, now)),
        }
    }

    /// Sends what the card has finished, then has it draw this frame.
    fn send(&mut self, ctx: &egui::Context, rs: &RenderState, scene: &Scene<'_>, output: &Output) {
        let (now, size) = (scene.time, sent_size(output));
        if scene.show.blackout {
            self.grabber.forget();
            if !self.dark || now - self.made >= GAP {
                self.broadcast.black(size);
                (self.made, self.dark) = (now, true);
            }
            return;
        }
        self.dark = false;
        if let Some(shot) = self.grabber.finished(&rs.device) {
            self.broadcast.offer(shot);
        }
        // A clock set back (a new window) does not hold the pictures.
        if !self.broadcast.watched() || (0.0..GAP).contains(&(now - self.made)) {
            return;
        }
        let ppp = ctx.pixels_per_point();
        #[allow(clippy::cast_precision_loss)] // a picture's size
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(size.0 as f32, size.1 as f32) / ppp);
        if self.grabber.draw(rs, size, ppp, || crate::output_delay::drawn(ctx, scene, output, rect, ppp)) {
            self.made = now;
        }
    }
}

#[cfg(test)]
mod tests;
