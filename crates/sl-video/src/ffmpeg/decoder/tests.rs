//! Tests of what does not need `ffmpeg`; `tests/ffmpeg_play.rs` plays real
//! files through it.

use super::*;
use crate::clip::{Rate, Reader};
use crate::playhead::{Mode, Playhead, Span};

fn clip(size: (u32, u32), rate: f64, seconds: f64) -> ClipInfo {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small
    let frames = (rate * seconds) as u64;
    ClipInfo {
        reader: Reader::Ffmpeg,
        codec: "H.264".to_owned(),
        size,
        duration: Some(seconds),
        frames: Some(frames),
        rate: Rate::per_second(rate),
        missing_frames: 0,
        edit_list_ignored: false,
        alpha: false,
        rgba: false,
    }
}

fn want(span: Span, time: f64) -> Want {
    Want {
        head: Playhead {
            time,
            backwards: false,
        },
        span,
        mode: Mode::Loop,
        rate: 1.0,
        limit: (1920, 1080),
    }
}

#[test]
fn a_part_is_a_range_of_pictures() {
    let span = Span::of(Some(10.0), 0.2, 0.6);
    assert_eq!(range(&want(span, 2.0), 25.0, Some(250)), (50, 150));
    let whole = Span::of(Some(10.0), 0.0, 1.0);
    assert_eq!(range(&want(whole, 0.0), 25.0, Some(250)), (0, 250));
    assert_eq!(range(&want(whole, 0.0), 25.0, Some(248)), (0, 248), "the real end");
    // 29.97 pictures per second: no picture lost to rounding.
    let ntsc = Rate::per_second(29.97).value();
    let span = Span::of(Some(300.0 / ntsc), 0.0, 1.0);
    assert_eq!(range(&want(span, 0.0), ntsc, Some(300)), (0, 300));
    // Nothing between the two points: one picture.
    let point = Span::of(Some(10.0), 0.5, 0.5);
    assert_eq!(range(&want(point, 5.0), 25.0, Some(250)), (125, 126));
    let end = Span::of(Some(10.0), 1.0, 1.0);
    assert_eq!(range(&want(end, 10.0), 25.0, Some(250)), (249, 250));
    assert_eq!(range(&want(Span::OPEN, 0.0), 25.0, None).0, 0);
}

#[test]
fn an_instant_is_a_picture_of_the_part() {
    let ntsc = Rate::per_second(29.97).value();
    for picture in [0u64, 1, 7, 299, 17_982] {
        let time = picture as f64 / ntsc;
        assert_eq!(picture_at(time, ntsc, (0, 20_000)), picture);
        assert_eq!(picture_at(time + 0.5 / ntsc, ntsc, (0, 20_000)), picture);
    }
    assert_eq!(picture_at(99.0, 25.0, (50, 150)), 149);
    assert_eq!(picture_at(0.0, 25.0, (50, 150)), 50);
}

const RUN: Run = Run {
    from: 200,
    count: 50,
    stride: 1,
    keep: false,
};

fn seen(newest: Option<u64>) -> Seen {
    Seen {
        id: 1,
        run: RUN,
        taken: None,
        newest,
        ended: true,
        age: 5.0,
    }
}

#[test]
fn a_run_that_gave_everything_says_nothing() {
    let complete = verdict(&seen(Some(249)), &Ending::Quiet, Some(250), 25.0);
    assert_eq!(complete, Verdict::Fine);
}

#[test]
fn a_run_that_stops_early_without_error_shows_the_real_end() {
    let early = verdict(&seen(Some(246)), &Ending::Quiet, Some(250), 25.0);
    assert_eq!(early, Verdict::EndsAt(247));
    // Started past the real end, close to the one the file gave.
    let past = Seen {
        run: Run { from: 249, count: 1, ..RUN },
        ..seen(None)
    };
    assert_eq!(verdict(&past, &Ending::Quiet, Some(250), 25.0), Verdict::EndsAt(249));
}

#[test]
fn a_run_that_gives_nothing_far_from_the_end_is_a_failure() {
    let nothing = verdict(&seen(None), &Ending::Quiet, Some(9000), 25.0);
    assert!(matches!(nothing, Verdict::Failed(_)));
    let from_the_start = Seen {
        run: Run { from: 0, count: 5, ..RUN },
        ..seen(None)
    };
    assert!(matches!(verdict(&from_the_start, &Ending::Quiet, Some(5), 25.0), Verdict::Failed(_)));
    let error = Ending::Error("fichier introuvable".to_owned());
    let failed = verdict(&seen(None), &error, Some(250), 25.0);
    assert_eq!(failed, Verdict::Failed("fichier introuvable".to_owned()));
    // Damaged further on: not the end of the video.
    assert_eq!(verdict(&seen(Some(220)), &error, Some(250), 25.0), Verdict::Fine);
}

#[test]
fn any_error_before_the_last_picture_may_be_the_graphics_cards() {
    let failed = |newest, ending: &Ending| card_failed(&seen(newest), ending, Some(250), 25.0);
    let error = Ending::Error("périphérique perdu".to_owned());
    assert!(failed(None, &error) && failed(Some(220), &error));
    assert!(failed(None, &Ending::Quiet), "no picture at all, without a word");
    assert!(!failed(Some(249), &error), "it gave everything: a warning on the way");
    assert!(!failed(Some(220), &Ending::Quiet), "the video's real end");
}

#[test]
fn only_heavy_opaque_pictures_are_worth_the_graphics_card() {
    let described = |size, wire| Described { clip: clip(size, 25.0, 10.0), wire, colors: crate::colors::YuvColors::default() };
    assert!(worth_the_card(&described((3840, 2160), Wire::Yuv)));
    assert!(worth_the_card(&described((2160, 3840), Wire::Yuv)), "filmed upright");
    assert!(!worth_the_card(&described((1920, 1088), Wire::Yuv)));
    assert!(!worth_the_card(&described((3840, 2160), Wire::Rgba)));
}

#[test]
fn a_ping_pong_is_played_when_the_memory_allows() {
    let long = Span::of(Some(60.0), 0.0, 1.0);
    let hd = clip((1920, 1080), 30.0, 60.0);
    let uhd = clip((3840, 2160), 60.0, 60.0);
    assert!(can_ping_pong(&hd, long, (1920, 1080)));
    assert!(!can_ping_pong(&uhd, long, (3840, 2160)));
    assert!(can_ping_pong(&uhd, long, (1920, 1080)), "shown smaller");
    assert!(can_ping_pong(&uhd, Span::of(Some(60.0), 0.0, 0.004), (3840, 2160)), "a short part");
    let rgba = ClipInfo { rgba: true, ..clip((1920, 1080), 60.0, 60.0) };
    assert!(!can_ping_pong(&rgba, long, (1920, 1080)), "heavier pictures");
    let hap = ClipInfo { reader: Reader::Hap, ..uhd };
    assert!(can_ping_pong(&hap, long, (3840, 2160)));
}
