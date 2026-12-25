//! What a phone's order does to the show, as a controller's button or
//! fader would: a setting is held by hand over the cues
//! (`Show::set_from_controller`), nothing is a step of the undo history.
//!
//! `carry_out` is called by `Remote::apply` at the start of a tick, under
//! the application's lock.

use std::collections::BTreeSet;

use sl_remote::{LinkId, Order, Target};

use super::screen::Lists;
use crate::fixtures::Attribute;
use crate::model::{Show, TriggerMode, attr_setting};
use crate::state::{Setting, Value};
use crate::{fixture_palettes, joystick, pads, tiles};

/// An order, and who gives it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asked {
    pub link: LinkId,
    /// The phone is lent to a guest.
    pub guest: bool,
    pub order: Order,
}

/// Does what a phone asks, if it may and if the lists it saw are still
/// those of the show; returns a line for the status bar. `held`: the cues
/// under a finger.
pub(super) fn carry_out(show: &mut Show, lists: &Lists, held: &mut Vec<(LinkId, usize)>, asked: Asked, now: f64) -> Option<&'static str> {
    let Asked { link, guest, order } = asked;
    if guest && !guest_may(order) {
        return Some("Réservé à la régie : téléphone en mode invité");
    }
    // A finger lifted lets go whatever became of the lists.
    if let Order::Cue { index, down: false, .. } = order {
        lift(show, held, link, index);
        return None;
    }
    if seen(order).is_some_and(|number| number != lists.number()) {
        return None;
    }
    let line = play(show, order, now).or_else(|| light(show, order));
    if let Order::Cue { index, .. } = order {
        press(show, held, link, index);
    }
    // As a gamepad in guest mode: the rotation waits for the guest's
    // delay, after the action (a scene launched sets the longer wait).
    if guest {
        show.guest_taken_over(show.guest_auto_resume_seconds);
    }
    line
}

/// What a guest's phone may ask: neither the blackout, nor what amounts to
/// one (the master), nor the rotation, nor cutting the lasers (like the
/// blackout, it would stop the operator's show).
const fn guest_may(order: Order) -> bool {
    !matches!(order, Order::Blackout(_) | Order::Master(_) | Order::Auto(_) | Order::LaserCut)
}

/// The number of the lists an order's places refer to, if it has places.
const fn seen(order: Order) -> Option<u32> {
    match order {
        Order::Scene { lists, .. }
        | Order::Cue { lists, .. }
        | Order::Intensity { lists, .. }
        | Order::Color { lists, .. }
        | Order::Palette { lists, .. }
        | Order::Turn { lists, .. }
        | Order::Release { lists, .. } => Some(lists),
        Order::Go | Order::Previous | Order::Master(_) | Order::Tap | Order::Auto(_) | Order::Blackout(_) | Order::LaserCut => None,
    }
}

/// Scenes, tempo, master, blackout and cutting the lasers (never turning
/// them on: only the screen's question does).
fn play(show: &mut Show, order: Order, now: f64) -> Option<&'static str> {
    match order {
        Order::Go => show.go(),
        Order::Previous => show.previous_scene(),
        Order::Scene { index, .. } => show.launch_scene(index),
        Order::Master(level) => show.master = level,
        Order::Tap => show.tap(now),
        // Asked again, it would start the rotation over.
        Order::Auto(on) if on != show.auto.on => show.set_auto(on),
        Order::Blackout(on) if on != show.blackout => {
            show.blackout = on;
            return Some(if on { "Noir (téléphone)" } else { "Noir retiré (téléphone)" });
        }
        Order::LaserCut if show.laser_on => {
            show.cut_lasers();
            return Some("Lasers coupés (téléphone)");
        }
        _ => {}
    }
    None
}

/// A finger on a cue: held, it plays until the finger lifts; otherwise it
/// starts, or stops.
fn press(show: &mut Show, held: &mut Vec<(LinkId, usize)>, link: LinkId, index: usize) {
    match show.cues.get(index).map(|cue| cue.trigger) {
        Some(TriggerMode::Held) => {
            show.start_cue(index);
            if !held.contains(&(link, index)) {
                held.push((link, index));
            }
        }
        Some(TriggerMode::Toggle) => show.toggle_cue(index),
        None => {}
    }
}

/// The finger leaves a cue: it stops if this phone held it and no other
/// phone does.
fn lift(show: &mut Show, held: &mut Vec<(LinkId, usize)>, link: LinkId, index: usize) {
    let before = held.len();
    held.retain(|h| *h != (link, index));
    if held.len() < before && !held.iter().any(|(_, other)| *other == index) {
        show.stop_cue(index);
    }
}

/// Settings of fixtures.
fn light(show: &mut Show, order: Order) -> Option<&'static str> {
    match order {
        Order::Intensity { target, level, .. } => {
            for fixture in fixtures(show, target) {
                if show.has_attribute(fixture, Attribute::Dimmer) {
                    show.set_from_controller(attr_setting(fixture, Attribute::Dimmer), Value::Number(level));
                }
            }
        }
        Order::Color { target, rgb, .. } => {
            let settings: Vec<(Setting, Value)> = fixtures(show, target).into_iter().flat_map(|i| tiles::colors::color_on(show, i, rgb)).collect();
            give(show, settings);
        }
        Order::Palette { target, index, .. } => {
            if let Some(palette) = show.palettes.get(index) {
                let settings = fixture_palettes::apply(show, &fixtures(show, target), palette);
                give(show, settings);
            }
        }
        Order::Turn { target, delta, .. } => {
            let heads = joystick::heads(show, &fixtures(show, target));
            let [pan, tilt] = joystick::spans(&heads);
            // Up on the pad is up on the plan's joystick: tilt goes down.
            let moves = joystick::relative(&heads, [delta[0] * pan, -delta[1] * tilt]);
            joystick::set_from_controller(show, &moves);
        }
        Order::Release { target, .. } => {
            let fixtures: BTreeSet<usize> = fixtures(show, target).into_iter().collect();
            pads::actions::revert_these(show, &fixtures);
        }
        _ => {}
    }
    None
}

fn give(show: &mut Show, settings: Vec<(Setting, Value)>) {
    for (setting, value) in settings {
        show.set_from_controller(setting, value);
    }
}

/// The fixtures an order is about: the phone has a choice of its own, the
/// selection on the computer's screen is never touched.
fn fixtures(show: &Show, target: Target) -> Vec<usize> {
    match target {
        Target::All => (0..show.elements.len()).collect(),
        Target::Group(group) => show.group_members(group).collect(),
    }
}
