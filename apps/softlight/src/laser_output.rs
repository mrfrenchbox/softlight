//! The laser boxes: one link (`sl_laser::link`) per « Laser » output that
//! has a box, fed at every tick with what the output draws
//! (`laser_draw::sent`), and the search for the boxes that answer.
//!
//! When a beam may light up:
//! - the « Laser » switch is on, no blackout, the master above 0
//!   (`Show::lasers_armed`): the same switch as the lasers in DMX, turned
//!   on by a human alone;
//! - the box was ready when the switch was turned on (`Held::granted`). One
//!   that comes later, or comes back, stays dark until the switch is turned
//!   off and on again: no beam appears by itself because a plug was put
//!   back;
//! - the show still ticks (the link cuts the beam after `link::SILENCE`).
//!
//! A box that stops answering while the lasers are lit turns the switch
//! off: every laser is cut, and the status bar says why (`laser_ui::serve`).
//!
//! `LaserLinks::follow` runs at each tick (`tick::Ticking::send`), on the
//! window's or the playback thread, under the application's lock; it never
//! waits. `cut` when another show is put in place, `stop` when softlight
//! ends. How the boxes are doing is left in `Show::laser_boxes` for the
//! views; it is never saved.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use sl_laser::boxes::{self, Found};
use sl_laser::guard::Zone;
use sl_laser::link::{Link, LinkState, Open, Order};

use crate::model::Show;
use crate::outputs::{Output, OutputKind};

/// How long softlight waits, when it ends, for the beams to be cut.
const PATIENCE: Duration = Duration::from_millis(500);

/// How a laser output's box is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoxState {
    Opening,
    Ready,
    /// It came once the switch was on: dark until it is turned on again.
    Waiting,
    Lost(String),
    /// Another output drives this box.
    Taken,
}

/// What the search for boxes found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Search {
    pub running: bool,
    /// The boxes that answered last time; `None` before the first search.
    pub found: Option<Result<Vec<Found>, String>>,
}

/// What the views show of the boxes (`Show::laser_boxes`).
#[derive(Debug, Default)]
pub struct LaserBoxes {
    /// By output (`Output::id`).
    states: BTreeMap<u64, BoxState>,
    search: Arc<Mutex<Search>>,
    /// Why the lasers were just cut, for the status bar.
    cut_because: Option<String>,
}

impl LaserBoxes {
    #[must_use]
    pub fn state(&self, output: &Output) -> Option<&BoxState> {
        self.states.get(&output.id)
    }

    /// Why a box just cut the lasers, once.
    pub fn take_cut(&mut self) -> Option<String> {
        self.cut_because.take()
    }

    #[must_use]
    pub fn search(&self) -> Search {
        self.search.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Looks for the boxes on this computer and its network, on a thread of
    /// its own: some take seconds to answer.
    pub fn look(&self) {
        self.look_with(boxes::list);
    }

    fn look_with(&self, list: impl FnOnce() -> Result<Vec<Found>, String> + Send + 'static) {
        {
            let mut search = self.search.lock().unwrap_or_else(PoisonError::into_inner);
            if search.running {
                return;
            }
            search.running = true;
        }
        let answer = Arc::clone(&self.search);
        let started = std::thread::Builder::new().name("softlight-lasers".to_owned()).spawn(move || {
            let found = list();
            *answer.lock().unwrap_or_else(PoisonError::into_inner) = Search { running: false, found: Some(found) };
        });
        if let Err(e) = started {
            *self.search.lock().unwrap_or_else(PoisonError::into_inner) = Search { running: false, found: Some(Err(format!("Recherche impossible : {e}"))) };
        }
    }
}

/// A box being driven.
#[derive(Debug)]
struct Held {
    device: String,
    link: Link,
    /// It was ready when the switch was turned on.
    granted: bool,
}

/// The links to the laser boxes.
pub struct LaserLinks {
    /// By output (`Output::id`).
    held: BTreeMap<u64, Held>,
    /// The switch at the last tick.
    was_on: bool,
    /// The forbidden zones each output had at the last tick.
    zones: BTreeMap<u64, Vec<Zone>>,
    open: Box<dyn Fn(&str) -> Open + Send>,
}

impl Default for LaserLinks {
    fn default() -> Self {
        Self::opening(|device| boxes::open(device.to_owned()))
    }
}

/// The laser outputs that have a box, each with it, one output per box; and
/// those whose box another output drives.
fn wanted(show: &Show) -> (BTreeMap<u64, String>, Vec<u64>) {
    let (mut drives, mut taken) = (BTreeMap::new(), Vec::new());
    for output in show.outputs.iter().filter(|o| o.kind == OutputKind::Laser && o.enabled) {
        let Some(device) = output.laser_box().device else { continue };
        if drives.values().any(|d| *d == device.id) {
            taken.push(output.id);
        } else {
            drives.insert(output.id, device.id);
        }
    }
    (drives, taken)
}

impl LaserLinks {
    fn opening(open: impl Fn(&str) -> Open + Send + 'static) -> Self {
        Self { held: BTreeMap::new(), was_on: false, zones: BTreeMap::new(), open: Box::new(open) }
    }

    /// Links that never reach a box, for the tests.
    #[cfg(test)]
    pub fn without_devices() -> Self {
        Self::opening(|_| Box::new(|_| Err("aucun boîtier dans les essais".to_owned())))
    }

    /// One tick: the links follow the outputs, and each box is sent what
    /// its output draws, dark unless its beam may light up.
    pub fn follow(&mut self, show: &mut Show) {
        let (drives, taken) = wanted(show);
        // Letting a link go cuts its beam.
        self.held.retain(|output, held| drives.get(output) == Some(&held.device));
        let mut states: BTreeMap<u64, BoxState> = taken.into_iter().map(|id| (id, BoxState::Taken)).collect();
        for (id, device) in drives {
            if self.held.contains_key(&id) {
                continue;
            }
            match Link::start((self.open)(&device)) {
                Ok(link) => drop(self.held.insert(id, Held { device, link, granted: false })),
                Err(e) => drop(states.insert(id, BoxState::Lost(format!("Impossible de piloter le boîtier : {e}")))),
            }
        }
        self.keep_zones(show);
        self.grant(show, &mut states);
        self.send(show);
        show.laser_boxes.states = states;
    }

    /// A forbidden zone taken away, moved or made smaller, whatever did it,
    /// cuts every laser: the beam goes there again only once a human lights
    /// them. One added or made larger does not.
    fn keep_zones(&mut self, show: &mut Show) {
        let now: BTreeMap<u64, Vec<Zone>> = show.outputs.iter().filter(|o| o.kind == OutputKind::Laser).map(|o| (o.id, o.laser_box().zones.iter().map(|z| z.in_field()).collect())).collect();
        let opened = now.iter().any(|(id, zones)| self.zones.get(id).is_some_and(|before| before.iter().any(|old| !zones.iter().any(|new| new.covers(old)))));
        self.zones = now;
        if opened && show.laser_on {
            show.laser_boxes.cut_because = Some("Une zone interdite a été enlevée, déplacée ou réduite : tous les lasers sont coupés. Vérifie, puis rallume.".to_owned());
            show.cut_lasers();
        }
    }

    /// Decides which boxes may light up, and cuts every laser when one of
    /// them stopped answering.
    fn grant(&mut self, show: &mut Show, states: &mut BTreeMap<u64, BoxState>) {
        let turned_on = show.laser_on && !self.was_on;
        for (id, held) in &mut self.held {
            let state = match held.link.state() {
                LinkState::Ready => {
                    held.granted = show.laser_on && (held.granted || turned_on);
                    if show.laser_on && !held.granted { BoxState::Waiting } else { BoxState::Ready }
                }
                other => {
                    if std::mem::take(&mut held.granted) && show.laser_on {
                        let name = show.outputs.iter().find(|o| o.id == *id).map_or_else(String::new, |o| format!(" « {} »", o.name));
                        show.laser_boxes.cut_because = Some(format!("Laser{name} : le boîtier ne répond plus, tous les lasers sont coupés."));
                        show.cut_lasers();
                    }
                    if let LinkState::Lost(why) = other { BoxState::Lost(why) } else { BoxState::Opening }
                }
            };
            states.insert(*id, state);
        }
        self.was_on = show.laser_on;
    }

    /// Hands each box its picture, or the dark.
    fn send(&self, show: &Show) {
        for (id, held) in &self.held {
            let Some(output) = show.outputs.iter().find(|o| o.id == *id) else { continue };
            let laser = output.laser_box();
            let lit = held.granted && show.lasers_armed();
            let points = if lit { crate::laser_draw::sent(show, output).points } else { Arc::default() };
            held.link.send(Order { points, zones: Arc::new(laser.zones.iter().map(|z| z.in_field()).collect()), speed: laser.speed, lit });
        }
    }

    /// Every beam cut, every box let go, without waiting.
    pub fn cut(&mut self) {
        self.held.clear();
        self.zones.clear();
        self.was_on = false;
    }

    /// As `cut`, and waits a little for the beams to be cut: softlight ends.
    pub fn stop(&mut self) {
        let until = Instant::now() + PATIENCE;
        // All at once: a box that does not answer must not keep the next
        // one lit.
        self.held.values().for_each(|held| held.link.ask_closing());
        for (_, held) in std::mem::take(&mut self.held) {
            if !held.link.close(until.saturating_duration_since(Instant::now())) {
                crate::error_report::note("un boîtier laser n'a pas confirmé la coupure à la fermeture");
            }
        }
        self.was_on = false;
    }
}

#[cfg(test)]
mod tests;
