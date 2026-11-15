//! The DMX output as the window sees it: off at launch (nothing lights up
//! by surprise), switched on by the user, fed with new frames whenever the
//! show changes, restarted when the network card changes. Switching it off
//! (or quitting) first cuts the light, keeping moving heads where they
//! are, so nodes are not left holding the last look. A destination that is
//! removed gets the same treatment for a moment before it stops receiving.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use sl_dmx::sacn::SacnSource;
use sl_engine::{DEFAULT_RATE_HZ, Frames, Output, Route, StatsSnapshot, UniverseFrame};
use sl_show::OutputSettings;

/// Name softlight gives itself in sACN.
const SOURCE_NAME: &str = "softlight";
/// sACN priority (100 is the standard default).
const PRIORITY: u8 = 100;
/// Time given to the output to send the dark frames before stopping.
const DARK_BEFORE_STOP: Duration = Duration::from_millis(120);
/// How long a removed destination keeps receiving the look, light cut.
const FADE_FOR: Duration = Duration::from_millis(500);

/// What the status bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Off,
    Running { frames_per_second: u64, errors: u64, late: u64 },
    /// The sending thread stopped by itself: the light no longer follows.
    Stopped,
    Failed(String),
}

#[derive(Debug, Default)]
pub struct DmxOutput {
    output: Option<Output>,
    /// The card the running output was opened on.
    interface: Option<Ipv4Addr>,
    /// The routes as the engine has them (with fading destinations).
    engine_routes: Vec<Route>,
    sent_routes: Vec<Route>,
    /// Destinations just removed, and since when.
    fading: Vec<(Route, Instant)>,
    blackout: bool,
    error: Option<String>,
    /// Last statistics read and when, to compute frames per second.
    last_stats: Option<(Instant, StatsSnapshot)>,
    frames_per_second: u64,
}

impl DmxOutput {
    /// Whether the user switched the output on (it may have failed since:
    /// see [`DmxOutput::is_healthy`]).
    #[must_use]
    pub const fn is_on(&self) -> bool {
        self.output.is_some()
    }

    /// On, and its sending thread still running.
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        self.output.as_ref().is_some_and(Output::is_running)
    }

    /// Starts sending `frames` as `settings` say.
    pub fn start(&mut self, settings: &OutputSettings, frames: Frames) {
        self.stop();
        let interface = settings.interface;
        let started = SacnSource::new(source_id(), SOURCE_NAME, PRIORITY)
            .map_err(|e| e.to_string())
            .and_then(|source| Output::start(DEFAULT_RATE_HZ, source, interface).map_err(|e| format!("réseau : {e}")));
        match started {
            Ok(output) => {
                output.set_blackout(self.blackout);
                self.output = Some(output);
                self.interface = interface;
                self.error = None;
                self.last_stats = None;
                self.sync(settings, frames);
            }
            Err(e) => self.error = Some(format!("sortie DMX impossible : {e}")),
        }
    }

    /// Cuts the light, then stops sending.
    pub fn stop(&mut self) {
        if let Some(output) = self.output.take() {
            output.set_blackout(true);
            std::thread::sleep(DARK_BEFORE_STOP);
        }
        self.engine_routes.clear();
        self.sent_routes.clear();
        self.fading.clear();
    }

    pub fn set_blackout(&mut self, on: bool) {
        self.blackout = on;
        if let Some(output) = &self.output {
            output.set_blackout(on);
        }
    }

    /// Sends the latest frames (the show moves all the time: call once per
    /// frame of the window). Routes reach the engine only when they change,
    /// since a change restarts the packets' sequence numbers.
    pub fn sync(&mut self, settings: &OutputSettings, frames: Frames) {
        if self.output.is_some() && settings.interface != self.interface {
            // Another card: the socket must be opened again.
            self.start(settings, frames);
            return;
        }
        if self.output.is_none() {
            return;
        }
        let routes = &settings.routes;
        if *routes != self.sent_routes {
            let now = Instant::now();
            self.fading.extend(self.sent_routes.iter().filter(|r| !routes.contains(r)).map(|r| (*r, now)));
            self.fading.retain(|(r, _)| !routes.contains(r));
            self.sent_routes.clone_from(routes);
        }
        self.fading.retain(|(_, since)| since.elapsed() < FADE_FOR);
        let (frames, routes) = with_fading(frames, &self.sent_routes, &self.fading);
        if let Some(output) = &self.output {
            // Frames first: a route stored before its frames would make the
            // engine send that universe all at zero (heads to 0, shutters
            // closed) for one frame.
            output.set_frames(frames);
            if routes != self.engine_routes {
                output.set_routes(routes.clone());
                self.engine_routes = routes;
            }
        }
    }

    #[must_use]
    pub fn status(&mut self) -> Status {
        if let Some(e) = &self.error {
            return Status::Failed(e.clone());
        }
        let Some(output) = &self.output else { return Status::Off };
        if !output.is_running() {
            return Status::Stopped;
        }
        let stats = output.stats();
        let now = Instant::now();
        match self.last_stats {
            Some((at, before)) if now.duration_since(at) >= Duration::from_secs(1) => {
                let seconds = now.duration_since(at).as_secs_f64();
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a frame rate, small and positive
                let rate = (stats.frames.saturating_sub(before.frames) as f64 / seconds).round() as u64;
                self.frames_per_second = rate;
                self.last_stats = Some((now, stats));
            }
            None => self.last_stats = Some((now, stats)),
            Some(_) => {}
        }
        Status::Running { frames_per_second: self.frames_per_second, errors: stats.send_errors, late: stats.late_frames }
    }
}

impl Drop for DmxOutput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The frames and routes to send, with each removed destination still fed
/// its universe's look, light cut, through a spare universe number.
fn with_fading(mut frames: Frames, routes: &[Route], fading: &[(Route, Instant)]) -> (Frames, Vec<Route>) {
    let mut all = routes.to_vec();
    let mut spare = u16::MAX;
    for (route, _) in fading {
        // Without the universe's look, a dark frame would also send every
        // position to 0: then the destination simply stops receiving.
        let Some(mut dark_levels) = frames.universe(route.universe).map(|u| u.levels.clone()) else { continue };
        if let Some(source) = frames.universe(route.universe) {
            source.blacked_out_into(&mut dark_levels);
        }
        while frames.universe(spare).is_some() || routes.iter().any(|r| r.universe == spare) {
            spare = spare.saturating_sub(1);
        }
        let mut dark = UniverseFrame::new(spare);
        dark.levels = dark_levels;
        frames.universes.push(dark);
        all.push(Route { universe: spare, target: route.target });
        spare = spare.saturating_sub(1);
    }
    (frames, all)
}

/// A source id different at each launch (sACN asks for one per sender).
fn source_id() -> [u8; 16] {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    nanos.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_dmx::artnet::PortAddress;
    use sl_engine::Target;

    #[test]
    fn a_removed_destination_gets_the_look_with_light_cut() {
        let mut universe = UniverseFrame::new(1);
        universe.levels.set(1, 255).unwrap(); // a dimmer
        universe.levels.set(2, 100).unwrap(); // a pan
        universe.intensities.insert(1);
        let frames = Frames { universes: vec![universe] };
        let node = Target::ArtNet { node: Ipv4Addr::new(2, 0, 0, 10), port: PortAddress::new(0).unwrap() };
        let removed = Route { universe: 1, target: node };
        let (frames, routes) = with_fading(frames, &[], &[(removed, Instant::now())]);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].target, node);
        let sent = frames.universe(routes[0].universe).unwrap();
        assert_eq!(sent.levels.get(1), Ok(0), "light cut");
        assert_eq!(sent.levels.get(2), Ok(100), "position kept");
        assert_eq!(frames.universe(1).unwrap().levels.get(1), Ok(255), "the show itself is untouched");
    }
}
