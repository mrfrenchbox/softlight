//! The AI bridge: an AI (Claude Code, Claude Desktop, through the
//! `sl-mcp` program) plays the show as a hand would, when the user allows
//! it: the ☰ menu's « Autoriser l'IA », unticked at every launch. Unticked,
//! no door is open at all.
//!
//! - What it may do: read the show; colours, intensities, positions and
//!   every attribute, the Palettes panel's looks and movements, the user's
//!   palettes, surfaces' media, effects, opacity, blend mode and volume,
//!   scenes and cues (record, launch, Go, stop), the big timelines (start,
//!   pause, stop), « Enchaînement auto », master, tempo, video outputs,
//!   undo and redo; on the plan, as a hand (Edit mode only, never what is
//!   locked: `plan.rs`), move surfaces and fixtures, turn fixed fixtures;
//!   on this computer, the tempo's source and the videos' sound, and save
//!   the show to its own file (`computer.rs`). Never the patch, never a
//!   file dialog. It may put the emergency blackout on, never lift it, and
//!   cut the lasers, never light them: only a human does (keyboard,
//!   gamepad, screen). The requests are in `sl_mcp::protocol`, what each
//!   does in `orders.rs`.
//! - Each setting it makes is one step of the undo history, named after
//!   its request (« IA : couleur Rouge sur Face »): Ctrl+Z undoes it. What
//!   it plays (scenes, cues, timelines, auto, Go, master, tempo, blackout,
//!   lasers) and what this computer keeps are never a step, as by hand.
//!   Its setting waits while the user drags something, so it never mixes
//!   with a gesture of theirs; what the user changed before is noted as
//!   their own step first.
//! - Each action shows a line in the status bar (« IA : … »), and the
//!   status bar says whether an AI is connected (`status`).
//!
//! Threads: the door's threads (`door.rs`) only pass orders; everything
//! that touches the show is here, on the window's thread, under the
//! application's lock: `DesignApp::serve_ai` at each pass of `logic`
//! (every frame, and every 100 ms while the window is hidden), at most
//! `PER_PASS` orders at a time. `Bridge::close` is taken under the lock
//! when softlight closes and dropped after it (`shell.rs`): the door's
//! threads are waited for without holding anyone up.

mod computer;
mod door;
mod names;
mod orders;
mod plan;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod playing_tests;
mod reading;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::time::Duration;

use sl_mcp::door::Place;
use sl_mcp::protocol::{Outcome, Request};

use crate::history::{Answer, History, Way};
use crate::model::Show;
use crate::output_window::Monitor;
use crate::threads::Worker;
use orders::Kind;

/// The most orders carried out in one pass of the window.
const PER_PASS: usize = 16;
/// The longest name a step of the history takes from a request.
const LABEL_CHARS: usize = 60;

/// What the status bar shows of the AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// « Autoriser l'IA » unticked: nothing shown.
    Off,
    /// Allowed, nobody connected.
    Waiting,
    /// Allowed, this many connections.
    Connected(usize),
}

/// The bridge, owned by `DesignApp` (`ai`).
#[derive(Debug, Default)]
pub struct Bridge {
    /// The door, while allowed.
    open: Option<door::Open>,
    /// Doors closed, their threads ending (dropped once ended, never
    /// waited for under the lock).
    leaving: Vec<Worker>,
    /// Orders held while the user drags something.
    waiting: VecDeque<door::Order>,
}

impl Bridge {
    /// Whether « Autoriser l'IA » is ticked.
    #[must_use]
    pub const fn allowed(&self) -> bool {
        self.open.is_some()
    }

    /// Ticks or unticks « Autoriser l'IA »: the user's door opens or
    /// closes. An error says why it could not open, in French.
    pub fn allow(&mut self, allowed: bool) -> Result<(), String> {
        self.allow_at(allowed, &Place::of_user(), door::ANSWER_WITHIN)
    }

    /// The same at `place`, orders taken within `answer_within` (tests).
    fn allow_at(&mut self, allowed: bool, place: &Place, answer_within: Duration) -> Result<(), String> {
        if allowed == self.allowed() {
            return Ok(());
        }
        if !allowed {
            self.shut();
            return Ok(());
        }
        let open = door::open(place, answer_within).map_err(|e| format!("porte de l'IA impossible à ouvrir ({}) : {e}", place.describe()))?;
        self.open = Some(open);
        Ok(())
    }

    /// Closes the door: its threads are asked to stop, and the orders not
    /// yet taken are dropped (their connections answer that the door
    /// closed).
    fn shut(&mut self) {
        if let Some(open) = self.open.take() {
            open.worker.request_stop();
            self.leaving.push(open.worker);
        }
        self.waiting.clear();
    }

    /// What the status bar shows.
    #[must_use]
    pub fn status(&self) -> Status {
        match &self.open {
            None => Status::Off,
            Some(open) => match open.connected.load(Ordering::Acquire) {
                0 => Status::Waiting,
                n => Status::Connected(n),
            },
        }
    }

    /// Everything to wait for when softlight closes, the door shut: taken
    /// under the lock, dropped after it (each thread is given a moment).
    pub fn close(&mut self) -> Vec<Worker> {
        self.shut();
        std::mem::take(&mut self.leaving)
    }

    /// The orders to look at in this pass: those held first, then the new
    /// ones; at most `PER_PASS`.
    fn take_orders(&mut self) -> Vec<door::Order> {
        self.leaving.retain(|w| !w.has_ended());
        let mut orders: Vec<door::Order> = self.waiting.drain(..).collect();
        if let Some(open) = &self.open {
            while orders.len() < PER_PASS {
                let Ok(order) = open.orders.try_recv() else { break };
                orders.push(order);
            }
        }
        orders
    }
}

/// A setting of the AI's, carried out as one step of the history: what
/// the user changed before is noted first (their own step), then the
/// request, then its step, named after it.
pub fn carry_out_noted(show: &mut Show, patch: &mut sl_show::Show, history: &mut History, monitors: &[Monitor], request: Request) -> Outcome {
    history.look(show, patch, monitors);
    let outcome = orders::carry_out(show, history, request);
    if let Outcome::Done(text) = &outcome {
        history.look_named(show, patch, monitors, &step_label(text));
    }
    outcome
}

/// A step's name from what the AI was told.
fn step_label(text: &str) -> String {
    let mut label: String = format!("IA : {text}").chars().take(LABEL_CHARS).collect();
    if text.chars().count() + 5 > LABEL_CHARS {
        label.push('…');
    }
    label
}

/// What an undo or a redo did, as the AI is told.
fn undo_outcome(answer: Answer, way: Way) -> Outcome {
    let verb = if way == Way::Undo { "annulé" } else { "refait" };
    match answer {
        Answer::Nothing => Outcome::Refused(format!("rien à {}", if way == Way::Undo { "annuler" } else { "refaire" })),
        Answer::Done { label, .. } => Outcome::Done(format!("{verb} : {label}")),
        Answer::Refused(why) => Outcome::Refused(why),
    }
}

impl crate::DesignApp {
    /// The AI's orders waiting, carried out (see the module's header).
    pub(crate) fn serve_ai(&mut self) {
        let held = self.history.watch.held();
        for order in self.ai.take_orders() {
            if order.expired() {
                continue;
            }
            let kind = orders::kind(&order.request);
            if held && kind != Kind::Read {
                self.ai.waiting.push_back(order);
                continue;
            }
            let outcome = self.carry_out_ai(kind, order.request.clone());
            order.answer(outcome);
        }
    }

    fn carry_out_ai(&mut self, kind: Kind, request: Request) -> Outcome {
        let outcome = match kind {
            Kind::Read => {
                let state = request == Request::GetShowState;
                let outcome = orders::carry_out(&mut self.show, &self.history, request);
                return match outcome {
                    Outcome::Done(text) if state => Outcome::Done(text + &self.computer_state()),
                    other => other,
                };
            }
            Kind::Setting => carry_out_noted(&mut self.show, &mut self.patch, &mut self.history, &self.monitors, request),
            Kind::Playing => orders::carry_out(&mut self.show, &self.history, request),
            Kind::Computer => match self.carry_out_on_computer(request) {
                Ok(text) => Outcome::Done(text),
                Err(why) => Outcome::Refused(why),
            },
            Kind::History(way) => {
                if self.show.aids.pen.is_some() {
                    Outcome::Refused("un tracé point par point est en cours dans softlight : rien n'a été annulé.".to_owned())
                } else {
                    undo_outcome(self.step_history(way, "IA : "), way)
                }
            }
        };
        match (&outcome, kind) {
            // The history said it in the status bar already.
            (_, Kind::History(_)) => {}
            (Outcome::Done(text), _) => self.files.tell(format!("IA : {text}"), false),
            (Outcome::Refused(why), _) => self.files.tell(format!("IA, refusé : {why}"), false),
        }
        outcome
    }
}
