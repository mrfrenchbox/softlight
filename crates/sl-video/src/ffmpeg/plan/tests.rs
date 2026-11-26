//! Tests of the rule that says which `ffmpeg` processes run.

use super::*;

/// Full HD and 4K pictures, 4:2:0, in bytes.
const HD: usize = 1920 * 1080 * 3 / 2;
const UHD: usize = 4 * HD;

/// A one-minute Full HD video at 30 pictures per second, looping, at
/// picture `target`.
fn hd(target: u64) -> Need {
    Need {
        target,
        backwards: false,
        still: false,
        per_second: 30.0,
        range: (0, 1800),
        total: Some(1800),
        mode: Mode::Loop,
        picture_bytes: HD,
        rate: 30.0,
        shown: target.checked_sub(1),
    }
}

fn forward(from: u64) -> Run {
    Run {
        from,
        count: 1800 - from,
        stride: 1,
        keep: false,
    }
}

/// A run that plays: pictures up to `taken` shown, a few more ready.
fn playing(id: u64, run: Run, taken: u64) -> Seen {
    Seen {
        id,
        run,
        taken: Some(taken),
        newest: Some(taken + 6),
        ended: false,
        age: 10.0,
    }
}

/// A run that waits at its first pictures.
fn waiting(id: u64, run: Run) -> Seen {
    Seen {
        id,
        run,
        taken: None,
        newest: Some(run.from + 7 * run.stride),
        ended: false,
        age: 1.0,
    }
}

/// A run that just started: no picture yet.
fn starting(id: u64, run: Run) -> Seen {
    Seen {
        newest: None,
        age: 0.1,
        ..waiting(id, run)
    }
}

fn start(plan: &Plan) -> Run {
    plan.start.unwrap_or_else(|| panic!("nothing started: {plan:?}"))
}

#[test]
fn a_video_that_starts_starts_at_its_picture() {
    let plan = plan(&hd(120), &[]);
    assert_eq!(start(&plan), forward(120));
    assert_eq!((plan.primary, plan.keep), (None, vec![]));
}

#[test]
fn a_video_that_plays_keeps_its_one_run() {
    let plan = plan(&hd(500), &[playing(1, forward(120), 499)]);
    assert_eq!(plan, Plan { primary: Some(1), keep: vec![1], start: None });
}

#[test]
fn the_next_turn_of_a_loop_starts_before_the_end() {
    let seen = [playing(1, forward(120), 1699)];
    assert_eq!(plan(&hd(1700), &seen).start, None, "more than the lead");
    let near = [playing(1, forward(120), 1759)];
    let started = plan(&hd(1760), &near);
    assert_eq!(start(&started), forward(0));
    assert_eq!(started.keep, [1]);
    // Once started it waits, and is not started again.
    let ready = [playing(1, forward(120), 1779), waiting(2, forward(0))];
    assert_eq!(plan(&hd(1780), &ready), Plan { primary: Some(1), keep: vec![1, 2], start: None });
    // Round the loop: it plays, the first one is ended.
    let round = [playing(1, forward(120), 1799), waiting(2, forward(0))];
    assert_eq!(plan(&hd(0), &round), Plan { primary: Some(2), keep: vec![2], start: None });
    assert_eq!(plan(&hd(1), &[playing(2, forward(0), 0)]).keep, [2]);
}

#[test]
fn a_loop_shorter_than_the_lead_always_has_its_next_turn_ready() {
    // One second of 4K at 60 pictures per second: too big for memory.
    let need = |target| Need {
        per_second: 60.0,
        range: (300, 360),
        picture_bytes: UHD,
        rate: 60.0,
        ..hd(target)
    };
    let turn = Run {
        from: 300,
        count: 60,
        stride: 1,
        keep: false,
    };
    let alone = plan(&need(310), &[playing(1, turn, 309)]);
    assert_eq!(start(&alone), turn);
    let two = [playing(1, turn, 330), waiting(2, turn)];
    assert_eq!(plan(&need(331), &two), Plan { primary: Some(1), keep: vec![1, 2], start: None });
    let round = plan(&need(300), &[playing(1, turn, 359), waiting(2, turn)]);
    assert_eq!((round.primary, round.keep.as_slice()), (Some(2), [2].as_slice()));
    assert_eq!(start(&round), turn, "and the turn after");
}

#[test]
fn a_short_part_is_kept_in_memory_and_needs_no_process() {
    // Two seconds of Full HD fit.
    let need = |target| Need { range: (600, 660), ..hd(target) };
    let part = Run {
        from: 600,
        count: 60,
        stride: 1,
        keep: true,
    };
    assert_eq!(start(&plan(&need(630), &[])), part);
    // What played until then goes on until it has pictures.
    let before = [playing(1, forward(120), 629), starting(2, part)];
    assert_eq!(plan(&need(630), &before), Plan { primary: Some(1), keep: vec![1, 2], start: None });
    let after = [playing(1, forward(120), 629), Seen { newest: Some(659), ended: true, ..waiting(2, part) }];
    assert_eq!(plan(&need(630), &after), Plan { primary: Some(2), keep: vec![2], start: None });
    // Any direction, any speed: the same run.
    for backwards in [false, true] {
        let need = Need { backwards, mode: Mode::PingPong, per_second: 120.0, ..need(655) };
        assert_eq!(plan(&need, &after[1..]), Plan { primary: Some(2), keep: vec![2], start: None });
    }
}

#[test]
fn a_small_video_is_kept_whole_so_moving_its_points_costs_nothing() {
    // Twelve seconds of 384 × 216 at 25 pictures per second.
    let need = |range| Need { range, total: Some(300), picture_bytes: 384 * 216 * 3 / 2, rate: 25.0, ..hd(120) };
    let all = Run {
        from: 0,
        count: 300,
        stride: 1,
        keep: true,
    };
    assert_eq!(start(&plan(&need((100, 200)), &[])), all);
    let done = [Seen { newest: Some(299), ended: true, ..waiting(1, all) }];
    for range in [(0, 300), (100, 200), (120, 121)] {
        assert_eq!(plan(&need(range), &done), Plan { primary: Some(1), keep: vec![1], start: None });
    }
}

#[test]
fn the_way_back_is_made_of_runs_shown_backwards() {
    let need = |target| Need { backwards: true, mode: Mode::PingPong, ..hd(target) };
    let chunk = need(0).chunk();
    assert_eq!(chunk, 43, "128 MiB of Full HD");
    let run = |rank: u64| Run {
        from: 1800 - (rank + 1) * chunk,
        count: chunk,
        stride: 1,
        keep: true,
    };
    // Coming to the end on the way out: the first run back is made ready.
    let out = Need { mode: Mode::PingPong, ..hd(1760) };
    let turning = plan(&out, &[playing(1, forward(0), 1759)]);
    assert_eq!(start(&turning), run(0));
    // On the way back, the next one starts once the first is complete.
    let half = [Seen { newest: Some(1790), ..waiting(2, run(0)) }];
    assert_eq!(plan(&need(1795), &half), Plan { primary: Some(2), keep: vec![2], start: None });
    let complete = [Seen { newest: Some(1799), ended: true, ..waiting(2, run(0)) }];
    assert_eq!(start(&plan(&need(1795), &complete)), run(1));
    let two = [complete[0], starting(3, run(1))];
    assert_eq!(plan(&need(1770), &two), Plan { primary: Some(2), keep: vec![2, 3], start: None });
    // Passed: let go.
    let passed = [complete[0], Seen { newest: Some(1756), ended: true, ..waiting(3, run(1)) }];
    let lower = plan(&need(1750), &passed);
    assert_eq!((lower.primary, lower.keep.as_slice()), (Some(3), [3].as_slice()));
    assert_eq!(start(&lower), run(2));
}

#[test]
fn the_last_run_back_is_cut_at_the_in_point_and_the_way_out_made_ready() {
    let need = |target| Need { backwards: true, mode: Mode::PingPong, range: (1000, 1800), ..hd(target) };
    let last = need(1000).back_run(1001);
    assert_eq!(last.from, 1000);
    assert!(last.count < 43 && last.holds(1001) && !last.holds(1000 + last.count));
    let seen = [Seen { newest: Some(1000 + last.count - 1), ended: true, ..waiting(1, last) }];
    let turning = plan(&need(1010), &seen);
    assert_eq!(turning.primary, Some(1));
    assert_eq!(start(&turning), Run { from: 1000, count: 800, stride: 1, keep: false });
    // Turned: the way out plays from its own run as soon as it can.
    let out = Need { mode: Mode::PingPong, range: (1000, 1800), ..hd(1002) };
    let ready = [seen[0], waiting(2, Run { from: 1000, count: 800, stride: 1, keep: false })];
    assert_eq!(plan(&out, &ready).primary, Some(2));
    let not_yet = [seen[0], starting(2, Run { from: 1000, count: 800, stride: 1, keep: false })];
    assert_eq!(plan(&out, &not_yet).primary, Some(1), "the run back helps out");
}

#[test]
fn a_ping_pong_needs_the_memory_for_the_way_back() {
    assert!(can_go_back(HD, 30.0, (0, 100_000)));
    assert!(can_go_back(HD, 60.0, (0, 100_000)));
    assert!(!can_go_back(UHD, 60.0, (0, 100_000)), "a fraction of a second at a time");
    assert!(!can_go_back(UHD, 30.0, (0, 100_000)));
    assert!(can_go_back(UHD, 30.0, (300, 312)), "a part that fits whole");
}

#[test]
fn a_video_played_once_stops_its_process_at_the_end() {
    let need = Need { mode: Mode::Once, still: true, shown: Some(1799), ..hd(1799) };
    assert_eq!(plan(&need, &[]), Plan::default(), "the last picture is shown: nothing to do");
    let opened_after_the_end = Need { shown: None, ..need };
    assert_eq!(start(&plan(&opened_after_the_end, &[])), Run { count: 1, ..forward(1799) });
    let near = Need { mode: Mode::Once, ..hd(1790) };
    assert_eq!(plan(&near, &[playing(1, forward(0), 1789)]).start, None, "nothing comes after");
}

#[test]
fn a_stopped_video_keeps_its_run_to_go_on_at_once() {
    let need = Need { still: true, per_second: 0.0, shown: Some(500), ..hd(500) };
    let seen = [playing(1, forward(0), 500)];
    assert_eq!(plan(&need, &seen), Plan { primary: Some(1), keep: vec![1], start: None });
    let cold = Need { shown: None, ..need };
    assert_eq!(start(&plan(&cold, &[])).count, 1, "one picture is enough");
}

#[test]
fn a_still_picture_is_one_picture_even_of_a_video_that_fits_in_memory() {
    // A thumbnail, or a stopped playhead, of a small clip that would be
    // kept whole if it played.
    let small = |target| Need { still: true, per_second: 0.0, shown: None, range: (0, 300), total: Some(300), picture_bytes: 384 * 216 * 3 / 2, ..hd(target) };
    assert!(small(120).whole().is_some(), "it would fit");
    let one = Run { from: 120, count: 1, stride: 1, keep: false };
    assert_eq!(plan(&small(120), &[]), Plan { primary: None, keep: vec![], start: Some(one) });
    // Once shown, nothing more.
    assert_eq!(plan(&Need { shown: Some(120), ..small(120) }, &[]), Plan::default());
    // A run kept whole while it played serves it.
    let all = Run { from: 0, count: 300, stride: 1, keep: true };
    let done = [Seen { newest: Some(299), ended: true, ..waiting(1, all) }];
    assert_eq!(plan(&small(120), &done), Plan { primary: Some(1), keep: vec![1], start: None });
}

#[test]
fn a_video_found_shorter_keeps_the_part_already_in_memory() {
    // Kept whole as 300 pictures; the file ended at 297: the run kept
    // still holds them all, no second one is decoded.
    let need = |total| Need { range: (0, total), total: Some(total), picture_bytes: 384 * 216 * 3 / 2, ..hd(120) };
    let all = Run { from: 0, count: 300, stride: 1, keep: true };
    let done = [Seen { newest: Some(296), ended: true, ..waiting(1, all) }];
    assert_eq!(plan(&need(297), &done), Plan { primary: Some(1), keep: vec![1], start: None });
}

#[test]
fn a_fast_playback_skips_pictures_in_ffmpeg() {
    let need = |per_second: f64| Need { per_second, rate: 60.0, ..hd(0) };
    for (per_second, stride) in [(15.0, 1), (60.0, 1), (119.0, 1), (120.0, 2), (240.0, 4)] {
        assert_eq!(need(per_second).stride(), stride, "{per_second}");
    }
    let fast = plan(&need(240.0), &[]);
    assert_eq!(start(&fast), Run { from: 0, count: 450, stride: 4, keep: false });
}

#[test]
fn another_speed_is_taken_over_without_a_gap() {
    // From normal speed to four times: every other picture is enough.
    let need = |target| Need { per_second: 120.0, ..hd(target) };
    let seen = [playing(1, forward(0), 299)];
    let change = plan(&need(300), &seen);
    let other = Run { from: 336, count: 732, stride: 2, keep: false };
    assert_eq!((change.primary, start(&change)), (Some(1), other));
    let both = [playing(1, forward(0), 309), starting(2, other)];
    assert_eq!(plan(&need(310), &both), Plan { primary: Some(1), keep: vec![1, 2], start: None });
    let reached = [playing(1, forward(0), 335), waiting(2, other)];
    assert_eq!(plan(&need(336), &reached), Plan { primary: Some(2), keep: vec![2], start: None });
}

#[test]
fn a_jump_starts_at_the_new_place() {
    // Backwards: nothing leads there.
    let back = plan(&hd(100), &[playing(1, forward(0), 900)]);
    assert_eq!((start(&back), back.keep.as_slice()), (forward(100), [].as_slice()));
    // Far ahead: too far behind to catch up; what plays goes on meanwhile.
    let ahead = plan(&hd(1000), &[playing(1, forward(0), 200)]);
    assert_eq!((ahead.primary, start(&ahead)), (Some(1), forward(1009)));
    // A little ahead: caught up.
    assert_eq!(plan(&hd(230), &[playing(1, forward(0), 200)]).start, None);
}

#[test]
fn a_point_being_dragged_does_not_start_a_process_per_frame() {
    // Each frame asks for another place, before the first has answered.
    let first = starting(1, forward(700));
    let dragged = plan(&hd(650), &[first]);
    assert_eq!(dragged, Plan { primary: None, keep: vec![1], start: None });
    // It answered, or took its time: the place wanted now.
    for seen in [waiting(1, forward(700)), Seen { age: 0.3, ..first }] {
        assert_eq!(start(&plan(&hd(650), &[seen])), forward(650));
    }
}

#[test]
fn a_run_that_could_give_nothing_is_not_waited_for() {
    // It ended without one picture: another may start at once.
    let dead = Seen { ended: true, ..starting(1, forward(700)) };
    assert_eq!(start(&plan(&hd(650), &[dead])), forward(650));
}
