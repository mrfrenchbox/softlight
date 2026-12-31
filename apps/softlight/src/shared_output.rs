//! Outputs shared with other programs (« Envoyer aussi à d'autres
//! logiciels » in an output's inspector): over the network with NDI
//! (`Output::ndi`), or on this computer with Spout or Syphon
//! (`Output::local`), or both. They get what the output's screen would show,
//! calibration included, beside that screen or without one.
//!
//! A picture is made only while some program reads it (Spout does not tell:
//! always then), 76 times a second at most: drawn once as an output window
//! is, into a picture on the graphics card (`grab`), read back without
//! waiting, a frame or two late, and sent by the thread of each
//! `sl_share::Broadcast`.
//!
//! The emergency blackout does not wait for the card: black goes out at
//! once, and what was on its way is dropped. Black is also sent when the
//! « Vidéo » switch is turned off, and when softlight ends.
//!
//! `SharedOutputs::follow` runs once per frame after the output windows
//! (`output_window::show_windows`), on the window's thread, under the
//! application's lock. As for output windows, no frame is drawn while
//! softlight's own windows are all hidden, or while a file dialog holds
//! the window: the last picture stays then. What cuts it does not wait for
//! a frame: `darken`, at every tick of the show (`tick.rs`), sends the
//! blackout and ends what is no longer sent. The picture comes back with
//! the next frame drawn.
//! How the sources are doing is left in `Show::shared_outputs` for the views.

mod grab;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui_wgpu::RenderState;
use egui::{Pos2, Rect, Vec2};
use sl_share::{Broadcast, BroadcastState, Way};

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

/// How the sources of each output are doing, by output (`Output::id`).
pub type SharedStates = BTreeMap<(u64, Way), BroadcastState>;

/// Starts a source of that name, that way.
type Start = Box<dyn Fn(Way, String) -> Broadcast + Send>;

/// One output being sent.
struct Stream {
    name: String,
    /// One source for each way it is sent.
    sources: BTreeMap<Way, Broadcast>,
    grabber: Grabber,
    /// When the last picture was made, in seconds.
    made: f64,
    /// Black was sent for the blackout going on.
    dark: bool,
    /// The output's name changed, and since when.
    renamed: Option<(String, f64)>,
}

/// The outputs being sent.
pub struct SharedOutputs {
    streams: BTreeMap<u64, Stream>,
    start: Start,
}

impl Default for SharedOutputs {
    fn default() -> Self {
        Self::starting(Broadcast::start)
    }
}

/// The ways `output` is sent to other programs while « Vidéo » is on: those
/// asked for that this computer has. A laser has no picture.
pub fn ways(output: &Output) -> impl Iterator<Item = Way> {
    let sends = output.enabled && output.kind != OutputKind::Laser;
    let (ndi, local) = (output.ndi, output.local);
    Way::ALL.into_iter().filter(move |way| {
        let asked = match way {
            Way::Ndi => ndi,
            Way::Local => local,
        };
        sends && asked && way.exists_here()
    })
}

/// Whether some other program may get `output`'s picture.
#[must_use]
pub fn is_sent(output: &Output) -> bool {
    ways(output).next().is_some()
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

impl SharedOutputs {
    fn starting(start: impl Fn(Way, String) -> Broadcast + Send + 'static) -> Self {
        Self { streams: BTreeMap::new(), start: Box::new(start) }
    }

    /// An output being sent, without a source, for the tests.
    #[cfg(test)]
    pub fn sending(id: u64) -> Self {
        Self { streams: BTreeMap::from([(id, Stream::new("essai".to_owned()))]), ..Self::default() }
    }

    /// Whether `id` is sent, and in the dark, for the tests.
    #[cfg(test)]
    pub fn is_dark(&self, id: u64) -> Option<bool> {
        self.streams.get(&id).map(|stream| stream.dark)
    }

    /// One frame: the sources follow the outputs, and those received by
    /// some program get a picture. How they are doing.
    pub fn follow(&mut self, ctx: &egui::Context, rs: Option<&RenderState>, show: &Show, layers: &Layers) -> SharedStates {
        let now = ctx.input(|i| i.time);
        let names = if show.video_on { names(show) } else { BTreeMap::new() };
        // Letting a source go sends black last.
        self.streams.retain(|id, _| names.contains_key(id));
        for (id, name) in names {
            let Some(output) = show.outputs.iter().find(|o| o.id == id) else { continue };
            let start = &self.start;
            let stream = self.streams.entry(id).or_insert_with(|| Stream::new(name.clone()));
            stream.take_name(name, now);
            stream.take_ways(start, &ways(output).collect::<Vec<_>>());
            if let Some(rs) = rs {
                stream.send(ctx, rs, &Scene { show, layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: now }, output);
            }
        }
        self.streams.iter().flat_map(|(id, stream)| stream.sources.iter().map(|(way, source)| ((*id, *way), source.state()))).collect()
    }

    /// One tick, even with no window drawn: black during the blackout, and
    /// the end, in black, of the sources of an output no longer sent.
    /// Never uses the graphics card.
    pub fn darken(&mut self, show: &Show) {
        self.streams.retain(|id, stream| {
            let Some(output) = show.outputs.iter().find(|o| o.id == *id && show.video_on && is_sent(o)) else { return false };
            if show.blackout {
                stream.black(show.now, sent_size(output));
            }
            true
        });
    }

    /// Every source ends, in black: another show is in place, or softlight
    /// ends (`stop` then waits a little for it).
    pub fn cut(&mut self) {
        self.streams.clear();
    }

    /// As `cut`, for the end of softlight.
    pub fn stop(&mut self) {
        let streams = std::mem::take(&mut self.streams);
        let ends: Vec<_> = streams.into_values().flat_map(|stream| stream.sources.into_values()).map(Broadcast::end).collect();
        let until = std::time::Instant::now() + PATIENCE;
        for end in ends {
            end.wait(until.saturating_duration_since(std::time::Instant::now()));
        }
    }
}

impl Stream {
    fn new(name: String) -> Self {
        Self { name, sources: BTreeMap::new(), grabber: Grabber::default(), made: f64::NEG_INFINITY, dark: false, renamed: None }
    }

    /// Starts the sources that lack, and ends, in black, those no longer
    /// asked for.
    fn take_ways(&mut self, start: &Start, ways: &[Way]) {
        self.sources.retain(|way, _| ways.contains(way));
        for way in ways {
            self.sources.entry(*way).or_insert_with(|| start(*way, self.name.clone()));
        }
    }

    /// Takes a new name once it has settled: a source cannot change its own,
    /// so all begin again.
    fn take_name(&mut self, name: String, now: f64) {
        if name == self.name {
            self.renamed = None;
            return;
        }
        match &self.renamed {
            Some((wanted, since)) if *wanted == name => {
                if now - since >= NAME_SETTLES {
                    *self = Self::new(name);
                }
            }
            _ => self.renamed = Some((name, now)),
        }
    }

    /// Black at once, then as often as a picture: a program that comes to
    /// read meanwhile gets it too. What was on its way is dropped.
    fn black(&mut self, now: f64, size: (u32, u32)) {
        self.grabber.forget();
        if !self.dark || now - self.made >= GAP {
            self.sources.values().for_each(|source| source.black(size));
            (self.made, self.dark) = (now, true);
        }
    }

    /// Sends what the card has finished, then has it draw this frame.
    fn send(&mut self, ctx: &egui::Context, rs: &RenderState, scene: &Scene<'_>, output: &Output) {
        let (now, size) = (scene.time, sent_size(output));
        if scene.show.blackout {
            return self.black(now, size);
        }
        self.dark = false;
        if let Some(shot) = self.grabber.finished(&rs.device) {
            self.sources.values().filter(|source| source.watched()).for_each(|source| source.offer(Arc::clone(&shot)));
        }
        // A clock set back (a new window) does not hold the pictures.
        if !self.sources.values().any(Broadcast::watched) || (0.0..GAP).contains(&(now - self.made)) {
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
