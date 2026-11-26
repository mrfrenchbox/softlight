//! Tests of the ramps (`ramps.rs`): growing, shrinking, turned round from
//! where they are, managed effects that come and go, blends.

use super::*;
use crate::fixtures::{Attribute, Wave};
use crate::state::Value;

const PAN: Setting = Setting::AttrFx(0, Attribute::Pan);

fn circle() -> AttributeEffect {
    AttributeEffect { wave: Wave::Sine, bars: 1.0, size: 0.4, phase: 0.0, adapt: true }
}

fn with(fx: AttributeEffect) -> State {
    let mut state = State::default();
    state.set(PAN, Value::Effect(fx));
    state
}

fn with_effect() -> State {
    with(circle())
}

/// The scale `PAN` plays at `now`, the effect playing or not.
fn scale(ramps: &mut Ramps, now: f64, out: &State) -> f32 {
    let scaled = ramps.tick(now, out);
    scaled.iter().find(|r| r.setting == PAN).map_or(1.0, |r| r.scale)
}

/// A ramps that played the circle last tick.
fn playing() -> Ramps {
    let mut ramps = Ramps::default();
    ramps.tick(0.0, &with_effect());
    ramps.remember([(PAN, circle(), circle())]);
    ramps
}

#[test]
fn a_started_movement_grows_from_nothing_to_its_size() {
    let mut ramps = Ramps::default();
    ramps.rise(PAN, 10.0);
    let out = with_effect();
    let scales: Vec<f32> = [10.0, 10.75, 11.4, 11.6].iter().map(|now| scale(&mut ramps, *now, &out)).collect();
    assert!(scales[0] < 1e-6 && (scales[1] - 0.5).abs() < 1e-6 && scales[2] > 0.9, "{scales:?}");
    assert!((scales[3] - 1.0).abs() < 1e-6 && ramps.is_empty(), "over: the effect plays whole");
}

#[test]
fn a_stopped_movement_plays_on_shrinking_then_is_gone() {
    let mut ramps = playing();
    ramps.fall(PAN, 0.0);
    let out = State::default();
    let now = ramps.tick(0.3, &out);
    assert_eq!(now[0].added, Some(circle()), "still played this tick");
    assert!(now[0].scale > 0.8 && now[0].scale < 1.0);
    assert!(ramps.tick(2.0, &out).is_empty() && ramps.is_empty());
}

#[test]
fn stopped_while_growing_it_shrinks_from_where_it_was() {
    let mut ramps = playing();
    ramps.rise(PAN, 1.0);
    assert!((scale(&mut ramps, 1.75, &with_effect()) - 0.5).abs() < 1e-6);
    ramps.fall(PAN, 1.75);
    let first = scale(&mut ramps, 1.75, &State::default());
    assert!((first - 0.5).abs() < 1e-6, "from half, not from full: {first}");
}

#[test]
fn an_undo_turns_a_ramp_round_from_where_it_was() {
    // Undo of a start: the effect vanishes while it grows.
    let mut ramps = playing();
    ramps.rise(PAN, 0.0);
    assert!((scale(&mut ramps, 0.75, &with_effect()) - 0.5).abs() < 1e-6);
    let turned = scale(&mut ramps, 0.75, &State::default());
    assert!((turned - 0.5).abs() < 1e-6, "shrinks from half: {turned}");
    // Undo of a stop: the effect is back while it shrinks.
    let back = scale(&mut ramps, 1.5, &with_effect());
    assert!(back > 0.0 && back < 0.5, "grows from where it was: {back}");
    assert!(scale(&mut ramps, 4.0, &with_effect()) > 0.999);
}

#[test]
fn a_managed_movement_released_later_shrinks() {
    let mut ramps = playing();
    ramps.rise(PAN, 0.0);
    for k in 0..30 {
        scale(&mut ramps, f64::from(k) * 0.1, &with_effect());
    }
    assert!(ramps.is_empty(), "grown");
    ramps.remember([(PAN, circle(), circle())]);
    // « Revenir à la scène » took it away.
    let released = ramps.tick(3.1, &State::default());
    assert_eq!(released.len(), 1, "it shrinks instead of stopping dead");
    assert_eq!(released[0].added, Some(circle()));
    assert!(released[0].scale > 0.99);
}

#[test]
fn a_changed_movement_blends_from_what_it_played() {
    let mut ramps = playing();
    let old = AttributeEffect { phase: 0.3, ..circle() };
    ramps.remember([(PAN, circle(), old)]);
    let new = AttributeEffect { wave: Wave::Double, ..circle() };
    ramps.cross(PAN, 5.0);
    let out = with(new);
    let at = |ramps: &mut Ramps, now: f64, beats: f64| {
        let scaled = ramps.tick(now, &out);
        value_of(&scaled, PAN, new, 0.5, beats)
    };
    let start = at(&mut ramps, 5.0, 2.2);
    assert!((start - old.apply(0.5, 2.2)).abs() < 1e-6, "starts where the old one was");
    let end = at(&mut ramps, 6.1, 2.2);
    assert!((end - new.apply(0.5, 2.2)).abs() < 1e-6, "ends on the new one");
}

#[test]
fn stopping_twice_does_not_start_the_shrinking_again() {
    let mut ramps = playing();
    ramps.fall(PAN, 0.0);
    ramps.fall(PAN, 1.0);
    let scale = scale(&mut ramps, 1.4, &State::default());
    assert!(scale < 0.1, "{scale}");
}

#[test]
fn a_silent_effect_does_not_cut_a_shrinking() {
    let mut ramps = playing();
    ramps.fall(PAN, 0.0);
    let silent = with(AttributeEffect { size: 0.0, ..circle() });
    assert_eq!(ramps.tick(0.5, &silent).len(), 1);
}
