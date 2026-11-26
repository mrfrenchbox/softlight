//! Tests of what is read from an `ffmpeg` process, without `ffmpeg`.

use std::io::Cursor;

use super::*;

const COLORS: YuvColors = YuvColors {
    matrix: crate::colors::Matrix::Bt709,
    full_range: false,
    left_sited: false,
};

/// One PAM picture as `ffmpeg` writes it, filled with `value`.
fn pam(w: u32, h: u32, value: u8) -> Vec<u8> {
    let mut bytes = format!(
        "P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
    )
    .into_bytes();
    bytes.extend(std::iter::repeat_n(value, rgba_bytes((w, h)).unwrap()));
    bytes
}

/// A YUV4MPEG2 stream as `ffmpeg` writes it, one picture per value.
fn y4m(header: &str, (w, h): (u32, u32), values: &[u8]) -> Vec<u8> {
    let mut bytes = format!("YUV4MPEG2 W{w} H{h} {header}\n").into_bytes();
    for value in values {
        bytes.extend(b"FRAME\n");
        let count = Wire::Yuv.picture_bytes((w, h)).unwrap();
        bytes.extend(std::iter::repeat_n(*value, count));
    }
    bytes
}

fn reader(stream: Vec<u8>, wire: Wire) -> PictureReader<Cursor<Vec<u8>>> {
    PictureReader::new(Cursor::new(stream), wire, COLORS)
}

/// The error of the first picture of a stream.
fn refused(stream: &[u8], wire: Wire) -> PipeError {
    let mut pixels = Vec::new();
    reader(stream.to_vec(), wire)
        .next_into(&mut pixels)
        .unwrap_err()
}

#[test]
fn yuv_pictures_are_read_one_after_the_other_into_the_same_buffer() {
    let stream = y4m("F25:1 Ip A1:1 C420mpeg2 XYSCSS=420MPEG2", (6, 4), &[7, 9]);
    let mut reader = reader(stream, Wire::Yuv);
    let mut pixels = Vec::new();
    assert_eq!(reader.next_into(&mut pixels), Ok((6, 4)));
    assert_eq!(pixels, vec![7; 6 * 4 + 2 * 3 * 2]);
    let place = pixels.as_ptr();
    assert_eq!(reader.next_into(&mut pixels), Ok((6, 4)));
    assert!(pixels.iter().all(|b| *b == 9));
    assert_eq!(pixels.as_ptr(), place, "nothing allocated");
    assert_eq!(reader.next_into(&mut pixels), Err(PipeError::Ended));
}

#[test]
fn the_header_says_where_the_colours_sit_and_their_range() {
    let colors = |header: &str| {
        let mut reader = reader(y4m(header, (2, 2), &[0]), Wire::Yuv);
        reader.next_into(&mut Vec::new()).unwrap();
        reader.colors()
    };
    let left = YuvColors {
        left_sited: true,
        ..COLORS
    };
    let full = YuvColors {
        full_range: true,
        ..COLORS
    };
    assert_eq!(colors("C420mpeg2 XCOLORRANGE=LIMITED"), left);
    assert_eq!(colors("C420jpeg XCOLORRANGE=FULL"), full);
    assert_eq!(colors("C420jpeg"), COLORS, "what it does not say stays");
    // « 420jpeg » is also what ffmpeg writes for a place not known: the
    // file's own place, as the description said, stays.
    let mut reader = PictureReader::new(Cursor::new(y4m("C420jpeg", (2, 2), &[0])), Wire::Yuv, left);
    reader.next_into(&mut Vec::new()).unwrap();
    assert!(reader.colors().left_sited);
}

#[test]
fn a_stream_that_is_not_the_one_asked_for_is_refused() {
    for header in ["C422", "C444", "C420p10", "Cmono"] {
        assert_eq!(refused(&y4m(header, (2, 2), &[0]), Wire::Yuv), UNEXPECTED, "{header}");
    }
    assert_eq!(refused(&pam(2, 2, 0), Wire::Yuv), UNEXPECTED);
    assert_eq!(refused(&y4m("", (2, 2), &[0]), Wire::Rgba), UNEXPECTED);
    assert_eq!(refused(b"YUV4MPEG2 W2\nFRAME\n", Wire::Yuv), UNEXPECTED, "no height");
    assert_eq!(refused(b"YUV4MPEG2 W2 H2\nPLANES\n", Wire::Yuv), UNEXPECTED);
    let endless = format!("P7\n{}", "# comment\n".repeat(40));
    assert_eq!(refused(endless.as_bytes(), Wire::Rgba), UNEXPECTED);
    let long = format!("YUV4MPEG2 {}", "X".repeat(5000));
    assert_eq!(refused(long.as_bytes(), Wire::Yuv), UNEXPECTED);
    let rgb = b"P7\nWIDTH 2\nHEIGHT 2\nDEPTH 3\nMAXVAL 255\nENDHDR\n";
    assert_eq!(refused(rgb, Wire::Rgba), UNEXPECTED);
}

#[test]
fn a_size_that_cannot_be_is_refused_before_anything_is_allocated() {
    for (w, h) in [("0", "2"), ("2", "0"), ("8193", "2"), ("4294967295", "4294967295")] {
        let stream = format!("YUV4MPEG2 W{w} H{h} C420\nFRAME\n");
        assert_eq!(refused(stream.as_bytes(), Wire::Yuv), TOO_LARGE, "{w} × {h}");
        let stream = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nENDHDR\n");
        assert_eq!(refused(stream.as_bytes(), Wire::Rgba), TOO_LARGE, "{w} × {h}");
    }
    let beyond = "YUV4MPEG2 W99999999999 H2 C420\nFRAME\n";
    assert_eq!(refused(beyond.as_bytes(), Wire::Yuv), UNEXPECTED, "not a number it can hold");
}

#[test]
fn rgba_pictures_are_read_at_the_size_each_header_gives() {
    let mut stream = pam(4, 3, 7);
    stream.extend(pam(2, 6, 9));
    let mut reader = reader(stream, Wire::Rgba);
    let mut pixels = Vec::new();
    assert_eq!(reader.next_into(&mut pixels), Ok((4, 3)));
    assert_eq!(pixels, vec![7; 4 * 3 * 4]);
    assert_eq!(reader.next_into(&mut pixels), Ok((2, 6)));
    assert_eq!(pixels, vec![9; 2 * 6 * 4]);
    assert_eq!(reader.next_into(&mut pixels), Err(PipeError::Ended));
}

#[test]
fn a_stream_cut_inside_a_picture_has_ended() {
    let mut stream = y4m("C420", (4, 4), &[1]);
    stream.truncate(stream.len() - 5);
    assert_eq!(refused(&stream, Wire::Yuv), PipeError::Ended);
    let mut stream = pam(4, 3, 1);
    stream.truncate(stream.len() - 5);
    assert_eq!(refused(&stream, Wire::Rgba), PipeError::Ended);
    for wire in [Wire::Yuv, Wire::Rgba] {
        assert_eq!(refused(b"", wire), PipeError::Ended);
        assert_eq!(refused(b"YUV4MPEG2 W2", wire), PipeError::Ended);
    }
}

#[test]
fn pictures_are_counted_in_bytes() {
    assert_eq!(Wire::Yuv.picture_bytes((1920, 1080)), Some(3_110_400));
    assert_eq!(Wire::Rgba.picture_bytes((1920, 1080)), Some(8_294_400));
}

#[test]
fn error_lines_are_kept_first_and_bounded() {
    let mut text = String::from("\n[in#0 @ 0000016b] moov atom not found\n");
    for i in 0..50 {
        text.push_str(&format!("line {i}\n"));
    }
    let lines = first_lines(Cursor::new(text.into_bytes()));
    assert_eq!(lines.len(), MAX_ERROR_LINES);
    assert_eq!(lines[0], "[in#0 @ 0000016b] moov atom not found");
    let long = first_lines(Cursor::new(vec![b'x'; 5000]));
    assert!(long.iter().all(|l| l.len() as u64 <= MAX_LINE));
}

#[test]
fn an_over_long_error_line_counts_once() {
    let mut text = "x".repeat(5000);
    text.push_str("\r\nnext line\r\n");
    let lines = first_lines(Cursor::new(text.into_bytes()));
    assert_eq!(lines.len(), 2, "the rest of the long line is dropped");
    assert_eq!(lines[0].len() as u64, MAX_LINE);
    assert_eq!(lines[1], "next line");
}

#[test]
fn known_ffmpeg_errors_get_a_french_reason() {
    let lines = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let unreadable = lines(&[
        "[in#0 @ 0000016b384f5680] moov atom not found",
        "[in#0 @ 0000016b384f5500] Error opening input: Invalid data found when processing input",
    ]);
    assert_eq!(failure_reason(false, &unreadable), "fichier incomplet ou abîmé");
    let missing = lines(&["[in#0 @ 00] Error opening input: No such file or directory"]);
    assert_eq!(failure_reason(false, &missing), "fichier introuvable");
    let other = lines(&["[h264 @ 00ab] something odd happened"]);
    assert_eq!(failure_reason(true, &other), "something odd happened");
}

#[test]
fn a_silent_stop_is_explained_by_what_was_seen() {
    assert_eq!(failure_reason(false, &[]), "aucune image décodée");
    assert_eq!(failure_reason(true, &[]), "la lecture s'est arrêtée");
    let reason = failure_reason(false, &["é".repeat(200)]);
    assert_eq!(reason.chars().count(), MAX_REASON_CHARS + 1, "cut, with an ellipsis");
}
