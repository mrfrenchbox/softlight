//! Tests of the HAP decoder, on the small clips of `sl-hap` (four
//! pictures, 10 per second).

use std::path::PathBuf;
use std::time::Instant;

use super::*;
use crate::playhead::{Mode, Playhead, Span};

fn clip(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sl-hap/tests/data")
        .join(name)
}

fn opened(name: &str, blocks: bool) -> HapDecoder {
    match HapDecoder::open(&clip(name), blocks) {
        Ok(decoder) => decoder,
        Err(_) => panic!("{name} does not open"),
    }
}

/// A playhead at `time` of the whole of a 0.4 s clip.
fn want(time: f64, rate: f64, mode: Mode) -> Want {
    Want {
        head: Playhead {
            time,
            backwards: false,
        },
        span: Span::of(Some(0.4), 0.0, 1.0),
        mode,
        rate,
        limit: (1920, 1080),
    }
}

/// Asks for `want` until `enough`, at most 20 s.
fn ask(decoder: &mut HapDecoder, want: &Want, enough: impl Fn(&HapDecoder, &Picture) -> bool) -> Arc<Picture> {
    let give_up = Instant::now() + Duration::from_secs(20);
    loop {
        let picture = decoder.request(want);
        if let Some(picture) = picture.filter(|p| enough(decoder, p)) {
            return picture;
        }
        assert!(Instant::now() < give_up, "no picture came for {want:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The picture of the frame `want` falls on, for sure.
fn settled(decoder: &mut HapDecoder, want: &Want) -> Arc<Picture> {
    let target = frame_at(&decoder.index, want.time());
    let ready = |decoder: &HapDecoder, picture: &Picture| {
        let state = decoder.shared.lock();
        let slot = state.slots.iter().find(|s| s.index == target);
        slot.and_then(|s| s.picture.as_ref())
            .is_some_and(|p| p.serial() == picture.serial())
    };
    ask(decoder, want, ready)
}

fn rgba(picture: &Picture) -> Vec<u8> {
    match picture.pixels() {
        Pixels::Blocks(frame) => frame.to_rgba(),
        Pixels::Rgba { data, .. } => data.clone(),
        Pixels::Yuv420 { .. } => panic!("not a HAP picture"),
    }
}

/// Frame `n` of a clip, read straight.
fn straight(name: &str, n: usize) -> Vec<u8> {
    HapReader::open(clip(name)).unwrap().read_frame(n).unwrap().to_rgba()
}

#[test]
fn each_instant_shows_its_frame_in_any_order() {
    for blocks in [true, false] {
        let mut decoder = opened("hap-q.mov", blocks);
        for (time, frame) in [(0.0, 0), (0.25, 2), (0.05, 0), (0.39, 3), (0.1, 1)] {
            let picture = settled(&mut decoder, &want(time, 1.0, Mode::Loop));
            assert_eq!(picture.size(), (64, 48));
            assert_eq!(rgba(&picture), straight("hap-q.mov", frame), "{time} s");
        }
        assert_eq!(decoder.status(), Status::Playing);
    }
}

#[test]
fn the_end_of_a_video_played_once_shows_its_last_frame() {
    let mut decoder = opened("hap-snappy.mov", true);
    let picture = settled(&mut decoder, &want(0.4, 1.0, Mode::Once));
    assert_eq!(rgba(&picture), straight("hap-snappy.mov", 3));
}

#[test]
fn the_frames_made_ready_follow_the_loop_and_the_way_back() {
    let decoder = opened("hap-snappy.mov", true);
    let frames = |w: &Want| upcoming(&decoder.index, w);
    assert_eq!(frames(&want(0.05, 1.0, Mode::Loop)), [0, 1]);
    assert_eq!(frames(&want(0.05, 4.0, Mode::Loop)), [0, 1, 2, 3]);
    assert_eq!(frames(&want(0.38, 1.0, Mode::Loop)), [3, 0], "round the loop");
    assert_eq!(frames(&want(0.38, 4.0, Mode::PingPong)), [3, 2, 1], "back from the end");
    assert_eq!(frames(&want(0.38, 4.0, Mode::Once)), [3], "nothing after the end");
    assert_eq!(frames(&want(0.15, 0.0, Mode::Loop)), [1], "stopped");
}

#[test]
fn a_frame_made_ready_is_not_shown_before_its_time() {
    let pool = Arc::new(Pool::default());
    let picture = || {
        let data = vec![0; 4];
        Some(Arc::new(Picture::new((1, 1), Pixels::Rgba { data, opaque: true }, &pool)))
    };
    let slot = |index, wanted| Slot {
        index,
        picture: picture(),
        wanted,
    };
    let serial = |p: Option<Arc<Picture>>| p.map(|p| p.serial());
    let slots = [slot(4, 7), slot(5, 0), slot(6, 0)];
    let [late, next, _] = &slots;
    assert_eq!(serial(best(&slots, 5)), serial(next.picture.clone()));
    // Frame 9 is not there yet: the last one that was wanted, not 5 nor 6.
    assert_eq!(serial(best(&slots, 9)), serial(late.picture.clone()));
    assert!(best(&slots[1..], 9).is_none(), "keep the one shown");
    // Made ready ahead, then shown: never back to an older one.
    let slots = [slot(4, 7), slot(5, 8), slot(6, 0)];
    assert_eq!(serial(best(&slots, 9)), serial(slots[1].picture.clone()));
    let unreadable = [
        slot(4, 7),
        Slot {
            index: 5,
            picture: None,
            wanted: 8,
        },
    ];
    assert!(best(&unreadable, 5).is_none(), "cannot be read: keep the one shown");
}

#[test]
fn a_still_video_stops_reading() {
    let mut decoder = opened("hap-snappy.mov", true);
    let still = want(0.15, 0.0, Mode::Loop);
    let first = settled(&mut decoder, &still);
    for _ in 0..20 {
        let again = ask(&mut decoder, &still, |_, _| true);
        assert_eq!(again.serial(), first.serial(), "the same picture, not read again");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(decoder.shared.lock().slots.len(), 1);
}

#[test]
fn a_file_that_is_not_hap_is_left_to_ffmpeg() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mov");
    std::fs::write(&path, b"pas une video, mais assez long pour un en-tete").unwrap();
    assert!(matches!(HapDecoder::open(&path, true), Err(OpenError::NotMine)));
    // Fragmented: HAP, but laid out in a way only ffmpeg follows.
    let fragmented = clip("hap-fragmented.mov");
    assert!(matches!(HapDecoder::open(&fragmented, true), Err(OpenError::NotMine)));
}

#[test]
fn a_damaged_frame_keeps_the_one_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("abime.mov");
    let mut bytes = std::fs::read(clip("hap-snappy.mov")).unwrap();
    let mut reader = HapReader::open(clip("hap-snappy.mov")).unwrap();
    let packet = reader.read_packet(1).unwrap().to_vec();
    let at = bytes.windows(packet.len()).position(|w| w == packet).unwrap();
    bytes[at..at + packet.len()].fill(0xEE);
    std::fs::write(&path, bytes).unwrap();
    let Ok(mut decoder) = HapDecoder::open(&path, true) else { panic!("it does not open") };
    let first = settled(&mut decoder, &want(0.05, 1.0, Mode::Loop));
    for _ in 0..20 {
        let kept = ask(&mut decoder, &want(0.15, 0.0, Mode::Loop), |_, _| true);
        assert_eq!(kept.serial(), first.serial());
        std::thread::sleep(Duration::from_millis(2));
    }
    let third = settled(&mut decoder, &want(0.25, 1.0, Mode::Loop));
    assert_eq!(rgba(&third), straight("hap-snappy.mov", 2));
    assert_eq!(decoder.status(), Status::Playing);
}

#[test]
fn a_video_without_one_readable_frame_is_given_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("abime.mov");
    let mut bytes = std::fs::read(clip("hap-faststart.mov")).unwrap();
    let mut reader = HapReader::open(clip("hap-faststart.mov")).unwrap();
    for frame in 0..4 {
        let packet = reader.read_packet(frame).unwrap().to_vec();
        let at = bytes.windows(packet.len()).position(|w| w == packet).unwrap();
        bytes[at..at + packet.len()].fill(0xEE);
    }
    std::fs::write(&path, bytes).unwrap();
    let Ok(mut decoder) = HapDecoder::open(&path, true) else { panic!("it does not open") };
    let give_up = Instant::now() + Duration::from_secs(20);
    let mut time = 0.0;
    while !matches!(decoder.status(), Status::Failed(_)) {
        assert!(Instant::now() < give_up, "never given up");
        assert!(decoder.request(&want(time % 0.4, 1.0, Mode::Loop)).is_none());
        time += 0.05;
        std::thread::sleep(Duration::from_millis(2));
    }
}
