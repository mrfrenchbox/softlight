//! The movement rules tick by tick: no jump when the cycle changes, no
//! back and forth near a limit, the speed channel, the simulated motors.

use super::*;
use crate::fixtures::{SPOT, WASH};
use crate::motion::limits::AxisLimits;
use crate::motion::testing::{show_of, sine};

/// One tick: 20 ms, as the playback thread.
const TICK: f64 = 0.02;

/// The pan sent out.
fn pan(show: &Show, fixture: usize) -> f32 {
    show.output.number(Setting::Attr(fixture, Attribute::Pan), -1.0)
}

/// Runs `ticks` ticks from `start` seconds, calling `each` before each;
/// returns the largest change of fixture 0's pan from one tick to the next.
fn largest_step(show: &mut Show, start: f64, ticks: u32, mut each: impl FnMut(&mut Show, u32)) -> f32 {
    let mut before: Option<f32> = None;
    let mut largest = 0.0_f32;
    for tick in 0..ticks {
        each(show, tick);
        show.update(start + f64::from(tick) * TICK);
        let now = pan(show, 0);
        if let Some(b) = before {
            largest = largest.max((now - b).abs());
        }
        before = Some(now);
    }
    largest
}

#[test]
fn a_tempo_wavering_near_a_limit_does_not_make_the_effect_jump() {
    // Half the pan (275°): 4 s for a sine, 8 beats at 120 BPM: the need
    // wavers around 8 beats as the clock wavers by 1 BPM.
    let mut show = show_of(&[SPOT]);
    let fx = AttributeEffect { size: 4.0 / (std::f32::consts::PI * 2.5), ..sine(1.0) };
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(fx));
    let mut cycles = Vec::new();
    let largest = largest_step(&mut show, 0.0, 400, |show, tick| {
        show.bpm = if tick % 2 == 0 { 119.0 } else { 121.0 };
        if let Some(f) = show.effect_fit(0, Attribute::Pan, &show.output) {
            cycles.push(f.beats);
        }
    });
    cycles.dedup();
    assert!(cycles.len() <= 2, "the cycle switched back and forth: {cycles:?}");
    // At 16 beats (8 s) the pan moves at most 0.4 % of its travel a tick.
    assert!(largest < 0.01, "a jump of {largest}");
}

#[test]
fn a_cycle_changed_by_new_limits_or_the_switch_keeps_the_value_continuous() {
    let mut show = show_of(&[SPOT]);
    let mut fast = Limits::PRUDENT;
    fast.pan = AxisLimits { degrees: 540.0, speed: 2000.0 };
    show.motion.set("", SPOT.name, fast);
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(AttributeEffect { size: 0.5, ..sine(4.0) }));
    let calm = largest_step(&mut show, 0.0, 50, |_, _| {});
    // Mid-swing, the type turns out slower: the cycle goes from 4 beats to
    // 8 (270° at 216 °/s: 3.9 s, 7.85 beats).
    let after_limits = largest_step(&mut show, 1.0, 50, |show, tick| {
        if tick == 10 {
            show.motion.set("", SPOT.name, Limits::PRUDENT);
        }
    });
    assert_eq!(show.effect_fit(0, Attribute::Pan, &show.output).map(|f| f.beats), Some(8.0));
    // Then « Adapter à la lyre » switched off: back to 4 beats at once.
    let after_switch = largest_step(&mut show, 2.0, 50, |show, tick| {
        if tick == 10 {
            show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(AttributeEffect { size: 0.5, adapt: false, ..sine(4.0) }));
        }
    });
    assert_eq!(show.effect_fit(0, Attribute::Pan, &show.output).map(|f| f.beats), Some(4.0));
    // No step larger than the effect's own at its fastest (4 beats, 2 s).
    for largest in [after_limits, after_switch] {
        assert!(largest <= calm * 1.05 + 1e-4, "{largest} against {calm}");
    }
}

#[test]
fn an_effect_started_again_starts_on_the_beat() {
    let mut show = show_of(&[SPOT]);
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(sine(1.0)));
    largest_step(&mut show, 0.0, 10, |_, _| {});
    show.live.remove(Setting::AttrFx(0, Attribute::Pan));
    show.update(0.5);
    assert!(show.motion_live.cycles.cycle((show.motion_live.keys[0], Attribute::Pan)).is_none(), "forgotten");
}

#[test]
fn the_limits_of_each_fixture_are_worked_out_for_the_tick() {
    let mut show = show_of(&[SPOT, WASH, SPOT]);
    let mut slow = Limits::PRUDENT;
    slow.tilt.speed = 60.0;
    show.motion.set("", WASH.name, slow);
    show.update(0.0);
    assert_eq!(show.motion_live.limits, [Limits::PRUDENT, slow, Limits::PRUDENT]);
    assert_eq!(show.tick_limits(1), slow);
}

#[test]
fn the_speed_channel_is_at_its_fastest_during_an_effect_unless_set() {
    let mut show = show_of(&[SPOT, SPOT]);
    let speed = |show: &Show, i: usize| show.output.get(Setting::Attr(i, Attribute::PanTiltSpeed)).cloned();
    show.update(0.0);
    assert_eq!(speed(&show, 0), None, "no effect: nothing held");
    show.set_attr_effect(&[0, 1], Attribute::Tilt, Some(sine(4.0)), 0.0);
    show.live.set(Setting::Attr(1, Attribute::PanTiltSpeed), Value::Number(0.6));
    show.update(0.02);
    assert_eq!(speed(&show, 0), Some(Value::Number(0.0)), "fastest: 0 on most moving heads");
    assert_eq!(speed(&show, 1), Some(Value::Number(0.6)), "the user's value stays");
    // A type whose speed channel is fastest at the top.
    let mut upside = Limits::PRUDENT;
    upside.speed_fast_end = 1.0;
    show.motion.set("", SPOT.name, upside);
    show.update(0.04);
    assert_eq!(speed(&show, 0), Some(Value::Number(1.0)));
}

#[test]
fn after_an_effect_the_speed_channel_waits_for_the_head_to_arrive() {
    let mut show = show_of(&[SPOT]);
    let speed = |show: &Show| show.output.get(Setting::Attr(0, Attribute::PanTiltSpeed)).cloned();
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(AttributeEffect { adapt: false, ..sine(16.0) }));
    // A quarter of the cycle (4 beats, 2 s): the pan at its far end.
    for tick in 0..=100 {
        show.update(f64::from(tick) * TICK);
    }
    assert!(pan(&show, 0) > 0.95);
    show.live.remove(Setting::AttrFx(0, Attribute::Pan));
    show.update(2.02);
    assert_eq!(speed(&show), Some(Value::Number(0.0)), "the head goes back to the middle at full speed");
    // Half the travel at 40 % a second: there in 1.25 s.
    for tick in 1..=100 {
        show.update(2.02 + f64::from(tick) * TICK);
    }
    assert_eq!(show.drawn_attr(0, Attribute::Pan), 0.5);
    show.update(4.1);
    assert_eq!(speed(&show), None, "arrived: the channel rests");
    // An effect with no swing does not move: nothing held.
    show.set_attr_effect(&[0], Attribute::Tilt, Some(AttributeEffect { size: 0.0, ..sine(4.0) }), 0.0);
    show.update(4.2);
    assert_eq!(speed(&show), None);
}

#[test]
fn the_plan_shows_the_head_on_its_way_after_a_jump() {
    let mut show = show_of(&[SPOT]);
    show.live.set(Setting::Attr(0, Attribute::Pan), Value::Number(0.0));
    show.update(0.0);
    assert_eq!(show.drawn_attr(0, Attribute::Pan), 0.0, "opened where it is");
    // A jump to the other end: the prudent pan crosses in 2.5 s.
    show.live.set(Setting::Attr(0, Attribute::Pan), Value::Number(1.0));
    show.update(1.0);
    assert_eq!(show.attr(0, Attribute::Pan), 1.0, "the DMX asks for the end at once");
    assert!((show.drawn_attr(0, Attribute::Pan) - 0.4).abs() < 1e-4, "{}", show.drawn_attr(0, Attribute::Pan));
    show.update(3.0);
    assert_eq!(show.drawn_attr(0, Attribute::Pan), 1.0);
    // Not a pan or tilt: drawn as sent.
    assert_eq!(show.drawn_attr(0, Attribute::Zoom), show.attr(0, Attribute::Zoom));
}

#[test]
fn deleting_a_fixture_leaves_the_other_heads_where_they_are() {
    let mut show = show_of(&[SPOT, SPOT]);
    for i in 0..2 {
        show.live.set(Setting::Attr(i, Attribute::Pan), Value::Number(0.0));
    }
    show.update(0.0);
    for i in 0..2 {
        show.live.set(Setting::Attr(i, Attribute::Pan), Value::Number(1.0));
    }
    show.update(1.0);
    show.delete_fixtures([0]);
    show.update(1.0);
    assert!((show.drawn_attr(0, Attribute::Pan) - 0.4).abs() < 1e-4, "still on its way: {}", show.drawn_attr(0, Attribute::Pan));
}

#[test]
fn a_too_fast_effect_shows_a_smaller_swing_on_the_plan() {
    let mut show = show_of(&[SPOT]);
    let fast = AttributeEffect { adapt: false, ..sine(1.0) };
    show.live.set(Setting::AttrFx(0, Attribute::Pan), Value::Effect(fast));
    let (mut lowest, mut highest) = (1.0_f32, 0.0_f32);
    for tick in 0..200 {
        show.update(f64::from(tick) * TICK);
        lowest = lowest.min(show.drawn_attr(0, Attribute::Pan));
        highest = highest.max(show.drawn_attr(0, Attribute::Pan));
    }
    // A 0.5 s cycle at 40 % a second: a fifth of the travel at most.
    assert!(highest - lowest < 0.25, "{lowest}..{highest}");
}
