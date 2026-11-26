//! Tests of the playhead maths.

use super::*;

/// A ten-second video, whole.
fn whole() -> Span {
    Span::of(Some(10.0), 0.0, 1.0)
}

/// Seconds 2 to 6 of it.
fn part() -> Span {
    Span::of(Some(10.0), 0.2, 0.6)
}

fn at(time: f64) -> Playhead {
    Playhead {
        time,
        backwards: false,
    }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} instead of {b}");
}

const MODES: [Mode; 3] = [Mode::Loop, Mode::Once, Mode::PingPong];

#[test]
fn a_part_is_between_two_fractions_whatever_their_order() {
    close(part().start(), 2.0);
    close(part().end(), 6.0);
    assert_eq!(Span::of(Some(10.0), 0.6, 0.2), part());
    assert_eq!(Span::of(Some(10.0), -3.0, 40.0), whole(), "out of range");
    assert_eq!(
        Span::of(Some(10.0), f64::NAN, f64::NAN),
        whole(),
        "not numbers"
    );
    for unknown in [
        None,
        Some(0.0),
        Some(f64::INFINITY),
        Some(f64::NAN),
        Some(-1.0),
    ] {
        assert!(Span::of(unknown, 0.2, 0.6).is_open(), "{unknown:?}");
    }
}

#[test]
fn a_loop_goes_back_to_the_in_point_and_keeps_what_is_beyond() {
    close(at(5.5).advance(0.25, part(), Mode::Loop).time, 5.75);
    close(at(5.5).advance(0.75, part(), Mode::Loop).time, 2.25);
    close(at(2.0).advance(4.0, part(), Mode::Loop).time, 2.0);
    let far = at(2.0).advance(4.0 * 1000.0 + 1.0, part(), Mode::Loop);
    close(far.time, 3.0);
    assert!(!at(5.5).advance(0.75, part(), Mode::Loop).backwards);
}

#[test]
fn once_stops_on_the_out_point() {
    let end = at(5.5).advance(0.75, part(), Mode::Once);
    close(end.time, 6.0);
    assert!(end.ended(part(), Mode::Once));
    assert_eq!(end.advance(100.0, part(), Mode::Once), end);
    assert!(!end.ended(part(), Mode::Loop), "a loop never ends");
    assert!(!at(5.9).ended(part(), Mode::Once));
    // The out point moved further: it plays on.
    close(end.advance(1.0, whole(), Mode::Once).time, 7.0);
    // Back to a loop: it starts again.
    close(end.advance(0.5, part(), Mode::Loop).time, 2.5);
}

#[test]
fn ping_pong_comes_back_then_goes_again() {
    let back = at(5.5).advance(1.0, part(), Mode::PingPong);
    close(back.time, 5.5);
    assert!(back.backwards);
    let lower = back.advance(3.0, part(), Mode::PingPong);
    close(lower.time, 2.5);
    assert!(lower.backwards);
    let again = lower.advance(1.0, part(), Mode::PingPong);
    close(again.time, 2.5);
    assert!(!again.backwards);
    // A whole way out and back is twice the part.
    let round = at(3.0).advance(8.0, part(), Mode::PingPong);
    close(round.time, 3.0);
    assert!(!round.backwards);
}

#[test]
fn a_mode_changed_on_the_way_back_goes_on_from_there() {
    let back = Playhead {
        time: 4.0,
        backwards: true,
    };
    for mode in [Mode::Loop, Mode::Once] {
        let forward = back.advance(0.5, part(), mode);
        close(forward.time, 4.5);
        assert!(!forward.backwards);
    }
}

#[test]
fn many_small_steps_lead_where_one_big_step_does() {
    for mode in MODES {
        let mut head = at(2.3);
        for _ in 0..1000 {
            head = head.advance(0.017, part(), mode);
        }
        let big = at(2.3).advance(17.0, part(), mode);
        assert!(
            (head.time - big.time).abs() < 1e-6,
            "{mode:?}: {} and {}",
            head.time,
            big.time
        );
        assert_eq!(head.backwards, big.backwards, "{mode:?}");
    }
}

#[test]
fn a_position_left_outside_by_a_moved_point_comes_back_inside() {
    for mode in MODES {
        for time in [-4.0, 0.0, 1.9, 6.1, 9.0, f64::NAN, f64::INFINITY] {
            let head = at(time).advance(0.0, part(), mode);
            assert!(
                (2.0..=6.0).contains(&head.time),
                "{mode:?} from {time}: {}",
                head.time
            );
        }
    }
    close(at(9.0).advance(0.1, part(), Mode::Loop).time, 2.1);
    close(at(1.0).advance(0.1, part(), Mode::Loop).time, 2.1);
    close(at(9.0).advance(0.1, part(), Mode::Once).time, 6.0);
    // Inside, nothing moves by itself.
    for mode in MODES {
        close(at(4.2).advance(0.0, part(), mode).time, 4.2);
    }
}

#[test]
fn in_and_out_at_the_same_place_stay_on_one_picture() {
    let point = Span::of(Some(10.0), 0.4, 0.4);
    assert!(point.is_empty());
    for mode in MODES {
        close(at(7.0).advance(3.0, point, mode).time, 4.0);
    }
    close(at(4.0).shown(point), 4.0);
}

#[test]
fn an_unknown_length_plays_on_until_it_is_known() {
    let head = at(0.0).advance(25.0, Span::OPEN, Mode::PingPong);
    close(head.time, 25.0);
    assert!(!head.ended(Span::OPEN, Mode::Once));
    close(head.shown(Span::OPEN), 25.0);
    // Known at last: back inside.
    close(head.advance(0.5, whole(), Mode::Loop).time, 0.5);
}

#[test]
fn the_picture_shown_at_the_out_point_is_the_last_one() {
    let end = at(6.0).shown(part());
    assert!(end < 6.0 && end > 5.999);
    close(at(3.0).shown(part()), 3.0);
    close(at(0.0).shown(part()), 2.0);
}

#[test]
fn a_speed_is_a_factor_of_the_time() {
    close(Pace::Speed(1.0).step(part(), Mode::Loop, 0.02, 0.04), 0.02);
    close(Pace::Speed(0.0).step(part(), Mode::Loop, 0.02, 0.04), 0.0);
    close(Pace::Speed(4.0).step(part(), Mode::Loop, 0.02, 0.04), 0.08);
    close(Pace::Speed(40.0).step(part(), Mode::Loop, 0.02, 0.04), 0.08);
    close(Pace::Speed(-1.0).step(part(), Mode::Loop, 0.02, 0.04), 0.0);
    close(Pace::Speed(f64::NAN).step(part(), Mode::Loop, 0.02, 0.04), 0.0);
    close(Pace::Speed(1.0).step(part(), Mode::Loop, f64::NAN, 0.0), 0.0);
    close(Pace::Speed(1.0).step(part(), Mode::Loop, -5.0, 0.0), 0.0);
}

#[test]
fn held_to_the_tempo_the_part_lasts_its_beats() {
    // Four seconds in eight beats: half a second per beat.
    let pace = Pace::Beats(8.0);
    close(pace.step(part(), Mode::Loop, 123.0, 1.0), 0.5);
    close(pace.step(part(), Mode::Loop, 0.0, 8.0), 4.0);
    // At 120 BPM eight beats last four seconds: normal speed.
    close(pace.rate(part(), Mode::Loop, 120.0), 1.0);
    close(pace.rate(part(), Mode::Loop, 60.0), 0.5);
    close(Pace::Speed(2.0).rate(part(), Mode::Loop, 60.0), 2.0);
    // Nothing to divide by, or a length not known yet: normal speed.
    close(Pace::Beats(0.0).step(part(), Mode::Loop, 0.02, 1.0), 0.02);
    close(pace.step(Span::OPEN, Mode::Loop, 0.02, 1.0), 0.02);
}

#[test]
fn held_to_the_tempo_a_ping_pong_comes_back_in_its_beats() {
    // Four seconds out, four back, in eight beats: one second per beat.
    let pace = Pace::Beats(8.0);
    close(pace.step(part(), Mode::PingPong, 0.0, 1.0), 1.0);
    close(pace.rate(part(), Mode::PingPong, 60.0), 1.0);
    let mut head = at(2.0);
    for _ in 0..8 {
        head = head.advance(pace.step(part(), Mode::PingPong, 0.5, 1.0), part(), Mode::PingPong);
    }
    close(head.time, 2.0);
    assert!(!head.backwards, "a whole cycle in eight beats");
    // The speed is not changed by the mode.
    close(Pace::Speed(1.0).step(part(), Mode::PingPong, 0.5, 1.0), 0.5);
}

#[test]
fn eight_beats_later_the_loop_is_where_it_was_whatever_the_tempo_did() {
    let pace = Pace::Beats(8.0);
    let mut head = at(3.1);
    // Beats come unevenly: the tempo changes all the time.
    let mut beats = 0.0;
    let mut turn = 0u32;
    while beats < 8.0 {
        let step = (0.01 + 0.03 * f64::from(turn % 5)).min(8.0 - beats);
        head = head.advance(pace.step(part(), Mode::Loop, 0.02, step), part(), Mode::Loop);
        beats += step;
        turn += 1;
    }
    assert!((head.time - 3.1).abs() < 1e-9, "{}", head.time);
}

#[test]
fn changing_speed_or_tempo_never_jumps() {
    let mut head = at(2.5);
    let paces = [
        Pace::Speed(1.0),
        Pace::Speed(4.0),
        Pace::Beats(1.0),
        Pace::Beats(64.0),
        Pace::Speed(0.0),
        Pace::Beats(3.0),
    ];
    for (turn, pace) in paces.into_iter().cycle().take(60).enumerate() {
        let step = pace.step(whole(), Mode::Loop, 0.02, 0.04);
        assert!(step <= 0.4 + 1e-9, "turn {turn}");
        let next = head.advance(step, whole(), Mode::PingPong);
        assert!(
            (next.time - head.time).abs() <= step + 1e-9,
            "turn {turn}: {} to {}",
            head.time,
            next.time
        );
        head = next;
    }
}

#[test]
fn a_very_long_wait_is_one_step_like_any_other() {
    // The computer slept for a week.
    let week = 7.0 * 86_400.0;
    let head = at(2.5).advance(week, part(), Mode::Loop);
    assert!((2.0..6.0).contains(&head.time));
    let head = at(2.5).advance(week, part(), Mode::PingPong);
    assert!((2.0..=6.0).contains(&head.time));
}
