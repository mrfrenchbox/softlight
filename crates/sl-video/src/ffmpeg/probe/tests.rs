//! Tests of the reading of `ffmpeg`'s description of a file, on lines it
//! really wrote (versions 4.3 to 9).

use super::*;

fn read(text: &str) -> (Option<Described>, Vec<String>) {
    let (mut description, mut errors) = (Description::default(), Vec::new());
    for line in text.lines() {
        description.read(line, &mut errors);
    }
    (description.described(), errors)
}

fn described(text: &str) -> Described {
    read(text).0.unwrap_or_else(|| panic!("not understood: {text}"))
}

/// A file whose only track is described by `video`.
fn with_track(video: &str) -> Described {
    described(&format!("  Duration: 00:00:10.00, start: 0.000000, bitrate: 9 kb/s\n  Stream #0:0: Video: {video}"))
}

const H264: &str = "\
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'file:clip.mp4':
  Metadata:
    major_brand     : isom
    Duration        : 99:99:99.99
  Duration: 00:01:12.50, start: 0.000000, bitrate: 928 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 925 kb/s, 29.97 fps, 30 tbr, 30k tbn (default)
    Metadata:
      handler_name    : VideoHandler
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 128 kb/s (default)
At least one output file must be specified";

#[test]
fn an_h264_file_is_understood() {
    let file = described(H264);
    assert_eq!((file.clip.reader, file.clip.codec.as_str()), (Reader::Ffmpeg, "H.264"));
    assert_eq!(file.clip.size, (1920, 1080));
    assert_eq!(file.clip.duration, Some(72.5), "not the one in the metadata");
    assert_eq!(file.clip.rate, Rate { num: 30_000, den: 1001 });
    assert_eq!(file.clip.frames, Some(2173));
    assert_eq!(file.wire, Wire::Yuv);
    let colors = YuvColors {
        matrix: Matrix::Bt709,
        full_range: false,
        left_sited: true,
    };
    assert_eq!(file.colors, colors);
    assert!(!file.clip.alpha);
}

#[test]
fn a_track_shown_inside_a_group_is_found() {
    // A loop with a time code track, as ffmpeg 9 describes it: its tracks
    // are two spaces further in, under their group.
    let file = described(
        "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'file:boucle.mov':
  Duration: 00:00:10.00, start: 0.000000, bitrate: 236239 kb/s
  Stream group #0:0[0x2]: Track Reference:
    Stream #0:0[0x1](eng): Video: mjpeg (Baseline) (jpeg / 0x6765706A), yuvj422p(pc, bt709), 1920x1080 [SAR 72:72 DAR 16:9], 236230 kb/s, 30 fps, 30 tbr, 30 tbn (default)
      Metadata:
        encoder         : Photo - JPEG
        timecode        : 00:00:00:00
    Stream #0:1[0x2](eng): Data: none (tmcd / 0x64636D74), 0 kb/s (default)
At least one output file must be specified",
    );
    assert_eq!((file.clip.codec.as_str(), file.clip.size, file.clip.frames), ("MJPEG", (1920, 1080), Some(300)));
}

#[test]
fn a_file_that_says_nothing_of_its_colours_gets_ffmpeg_s_own() {
    let file = with_track("h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 384x216 [SAR 1:1 DAR 16:9], 925 kb/s, 25 fps, 25 tbr, 12800 tbn (default)");
    assert_eq!(file.colors.matrix, Matrix::Bt601);
    assert!(!file.colors.full_range);
}

#[test]
fn an_untagged_hd_video_is_taken_as_bt709_and_a_smaller_one_as_bt601() {
    let matrix = |size: &str| with_track(&format!("h264 (High), yuv420p(progressive), {size}, 25 fps")).colors.matrix;
    assert_eq!(matrix("1920x1080"), Matrix::Bt709);
    assert_eq!(matrix("1280x720"), Matrix::Bt709);
    assert_eq!(matrix("1280x544"), Matrix::Bt709, "cinema shape, HD width");
    assert_eq!(matrix("960x720"), Matrix::Bt709);
    assert_eq!(matrix("720x576"), Matrix::Bt601);
    assert_eq!(matrix("1024x576"), Matrix::Bt601);
    // What the file says wins.
    let tagged = with_track("h264, yuv420p(tv, smpte170m), 1920x1080, 25 fps").colors.matrix;
    assert_eq!(tagged, Matrix::Bt601);
}

#[test]
fn where_the_colour_samples_sit_is_read_or_follows_the_format() {
    let sited = |format: &str| with_track(&format!("h264, {format}, 640x480, 25 fps")).colors.left_sited;
    assert!(sited("yuv420p(progressive)"), "video: on the left");
    assert!(!sited("yuvj420p(pc, bt470bg/unknown/unknown)"), "JPEG: between two pixels");
    assert!(!sited("yuv420p(tv, bt709, progressive, center)"));
    assert!(sited("yuv420p(tv, bt709, topleft)"));
    assert!(sited("yuv420p(tv, top first)"), "a field order is no place");
}

#[test]
fn a_file_without_a_video_track_says_so_in_french() {
    assert_eq!(without_track(true, &["At least one output file must be specified".to_owned()]), "pas d'image dans ce fichier");
    let unreadable = ["[in#0 @ 00] Error opening input: Invalid data found when processing input".to_owned()];
    assert_eq!(without_track(false, &unreadable), "fichier abîmé ou format inconnu");
    let mut sound = Description::default();
    sound.read("Input #0, mp3, from 'file:chanson.mp3':", &mut Vec::new());
    assert!(sound.read && sound.described().is_none());
}

#[test]
fn a_palette_is_not_transparency() {
    let gif = with_track("gif, pal8(pc), 320x240, 10 fps");
    assert!(!gif.clip.alpha);
    assert_eq!(gif.wire, Wire::Rgba, "not planes: RGBA all the same");
}

#[test]
fn colours_are_read_however_they_are_written() {
    let colors = |format: &str| with_track(&format!("h264, {format}, 64x48, 25 fps")).colors;
    assert_eq!(colors("yuv420p(tv, smpte170m/unknown/unknown, progressive)").matrix, Matrix::Bt601);
    assert_eq!(colors("yuv420p10le(tv, bt2020nc/bt2020/smpte2084)").matrix, Matrix::Bt2020);
    assert_eq!(colors("yuv420p(bt709)").matrix, Matrix::Bt709);
    assert!(colors("yuv420p(pc, bt709)").full_range);
    assert!(colors("yuvj420p(pc, bt470bg/unknown/unknown)").full_range);
    assert!(colors("yuvj422p").full_range);
}

#[test]
fn transparent_and_rgb_videos_come_as_rgba() {
    let prores = with_track("prores (4444) (ap4h / 0x68347061), yuva444p12le(tv, progressive), 1920x1080, 25 fps");
    assert_eq!((prores.wire, prores.clip.alpha, prores.clip.codec.as_str()), (Wire::Rgba, true, "ProRes"));
    let animation = with_track("qtrle (rle  / 0x20656C72), rgb24(progressive), 640x480, 25 fps");
    assert_eq!((animation.wire, animation.clip.alpha), (Wire::Rgba, false));
    let grey = with_track("rawvideo, gray(pc), 64x48, 25 fps");
    assert_eq!(grey.wire, Wire::Yuv);
    for yuv in ["yuv422p10le", "yuv444p", "nv12", "p010le", "yuvj420p"] {
        assert_eq!(with_track(&format!("hevc, {yuv}, 64x48, 25 fps")).wire, Wire::Yuv, "{yuv}");
    }
    for alpha in ["bgra", "gbrap10le", "ya8"] {
        assert!(with_track(&format!("png, {alpha}, 64x48, 25 fps")).clip.alpha, "{alpha}");
    }
}

#[test]
fn a_phone_video_is_shown_upright_and_an_anamorphic_one_wide() {
    let phone = described(
        "  Duration: 00:00:05.00, start: 0.000000, bitrate: 9 kb/s
  Stream #0:0[0x1](eng): Video: hevc (Main) (hvc1 / 0x31637668), yuv420p(tv, bt709), 1920x1080, 29.97 fps, 29.97 tbr, 600 tbn
    Metadata:
      rotate          : 90
    Side data:
      displaymatrix: rotation of -90.00 degrees",
    );
    assert_eq!(phone.clip.size, (1080, 1920));
    let half_turn = described("  Stream #0:0: Video: h264, yuv420p, 640x480, 25 fps\n    Side data:\n      displaymatrix: rotation of 180.00 degrees");
    assert_eq!(half_turn.clip.size, (640, 480));
    let dv = with_track("dvvideo, yuv420p, 720x576 [SAR 64:45 DAR 16:9], 25 fps");
    assert_eq!(dv.clip.size, (1024, 576));
    let apart = with_track("hap (Hap1 / 0x31706148), rgb0(progressive), 64x48, 49 kb/s, SAR 2:1 DAR 8:3, 10 fps");
    assert_eq!(apart.clip.size, (128, 48));
}

#[test]
fn a_cover_picture_is_not_the_video() {
    let music = "  Stream #0:0: Video: mjpeg (Baseline), yuvj420p(pc, bt470bg/unknown/unknown), 600x600 [SAR 1:1 DAR 1:1], 90k tbr, 90k tbn (attached pic)\n";
    assert_eq!(read(music).0, None);
    let both = format!("{music}  Stream #0:1: Video: vp9 (Profile 0), yuv420p(tv), 320x240, SAR 1:1 DAR 4:3, 30 fps, 30 tbr, 1k tbn (default)");
    let file = described(&both);
    assert_eq!((file.clip.size, file.clip.codec.as_str()), ((320, 240), "VP9"));
    assert_eq!(file.clip.rate, Rate { num: 30, den: 1 });
}

#[test]
fn what_is_not_said_is_left_unknown() {
    let file = described("  Duration: N/A, start: 0.000000, bitrate: N/A\n  Stream #0:0: Video: mystere, 640x480");
    assert_eq!((file.clip.duration, file.clip.frames), (None, None));
    assert_eq!(file.clip.rate, Rate::USUAL);
    assert_eq!(file.clip.codec, "MYSTERE");
    assert_eq!(file.wire, Wire::Yuv);
    let by_base = with_track("theora, yuv420p, 64x48, 1k tbr, 1k tbn");
    assert_eq!(by_base.clip.rate.num, 120, "a rate no screen shows");
}

#[test]
fn impossible_numbers_are_left_out() {
    for wrong in ["-3x20", "0x480", "99999x99999", "640x", "x480", "axb"] {
        let text = format!("  Stream #0:0: Video: h264, yuv420p, {wrong}, 25 fps");
        assert_eq!(read(&text).0, None, "{wrong}");
    }
    assert_eq!(duration("99999999:00:00.00, start: 0"), None);
    assert_eq!(duration("-1:00:00"), None);
    assert_eq!(duration("aa:bb:cc"), None);
    assert_eq!(duration("00:00"), None);
    let shape = with_track("h264, yuv420p, 640x480 [SAR 1:999999 DAR 1:9], 25 fps");
    assert_eq!(shape.clip.size, (640, 480));
    assert_eq!(with_track("h264, yuv420p, 640x480, nan fps, inf tbr").clip.rate, Rate::USUAL);
    let long = with_track(&format!("{}, yuv420p, 640x480", "c".repeat(300)));
    assert!(long.clip.codec.len() < 40);
}

#[test]
fn a_file_without_video_gives_ffmpeg_s_reason() {
    let sound = "  Duration: 00:03:00.00\n  Stream #0:0: Audio: mp3, 44100 Hz, stereo\nAt least one output file must be specified";
    assert_eq!(read(sound).0, None);
    let (file, errors) = read("[in#0 @ 000001] Error opening input: Invalid data found when processing input\nError opening input file file:x.mp4.");
    assert_eq!(file, None);
    assert_eq!(pipe::failure_reason(false, &errors), "fichier abîmé ou format inconnu");
}
