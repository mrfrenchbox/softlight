//! What a video's `ffmpeg` process sends back, read without `ffmpeg`
//! itself so tests can feed it: its pictures (PAM images one after the
//! other, each with a small text header giving its size), its error
//! messages, and the player's state they lead to (starting, playing, or
//! failed with a short reason in French).
//!
//! Used by the parent `assets` module: `FrameReader` and `first_lines`
//! run on a video's reader threads, `VideoState` is shared with the
//! window's thread, which shows its reason in the media inspector.

use std::io::{BufRead, Read};

/// Most bytes a line of a picture's header may have.
const MAX_HEADER_LINE: u64 = 64;
/// Most lines a picture's header may have, its first and last included.
const MAX_HEADER_LINES: usize = 16;
/// Bytes per RGBA pixel.
const BYTES_PER_PIXEL: usize = 4;
/// Error lines of `ffmpeg` kept to explain a failure; the rest is read
/// and dropped so the process never waits on a full pipe.
const MAX_ERROR_LINES: usize = 8;
/// Most bytes kept of one error line.
const MAX_ERROR_LINE: u64 = 400;
/// Most characters of a reason shown to the user.
const MAX_REASON_CHARS: usize = 80;

/// Why no more pictures can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// The stream ended or broke: `ffmpeg` stopped (its error messages
    /// say why).
    Ended,
    /// The stream is not what was asked for (a short reason in French);
    /// `ffmpeg` may still be running.
    Unexpected(&'static str),
}

/// Reads the pictures of an `ffmpeg … -f image2pipe -c:v pam -pix_fmt
/// rgba -` stream, one at a time, into buffers it keeps between them.
#[derive(Debug)]
pub struct FrameReader<R> {
    reader: R,
    /// The header line being read.
    line: Vec<u8>,
    /// The last picture's pixels, RGBA, top row first.
    pixels: Vec<u8>,
    /// Largest width and height accepted.
    max: (u32, u32),
}

impl<R: BufRead> FrameReader<R> {
    /// A reader of `reader` that refuses pictures larger than `max`.
    pub fn new(reader: R, max: (u32, u32)) -> Self {
        Self { reader, line: Vec::new(), pixels: Vec::new(), max }
    }

    /// The next picture: its RGBA pixels and its width and height. Blocks
    /// until it has come whole.
    pub fn next_frame(&mut self) -> Result<(&[u8], (u32, u32)), FrameError> {
        let size = self.read_header()?;
        let bytes = frame_bytes(size).ok_or(FrameError::Unexpected("image trop grande"))?;
        self.pixels.resize(bytes, 0);
        self.reader.read_exact(&mut self.pixels).map_err(|_| FrameError::Ended)?;
        Ok((&self.pixels, size))
    }

    /// Reads one header, from "P7" to "ENDHDR", and checks it describes
    /// 8-bit RGBA no larger than `max`.
    fn read_header(&mut self) -> Result<(u32, u32), FrameError> {
        if self.read_line()? != "P7" {
            return Err(FrameError::Unexpected("format d'image inattendu"));
        }
        let mut header = Header::default();
        for _ in 1..MAX_HEADER_LINES {
            let line = self.read_line()?;
            if line == "ENDHDR" {
                return header.size(self.max);
            }
            header = header.with_line(line);
        }
        Err(FrameError::Unexpected("format d'image inattendu"))
    }

    /// One header line, without its end and surrounding spaces.
    fn read_line(&mut self) -> Result<&str, FrameError> {
        self.line.clear();
        let read = (&mut self.reader).take(MAX_HEADER_LINE).read_until(b'\n', &mut self.line).map_err(|_| FrameError::Ended)?;
        if read == 0 {
            return Err(FrameError::Ended);
        }
        if self.line.last() != Some(&b'\n') {
            // Cut short: either the stream ended or the line is too long.
            let too_long = u64::try_from(read).is_ok_and(|r| r >= MAX_HEADER_LINE);
            return Err(if too_long { FrameError::Unexpected("format d'image inattendu") } else { FrameError::Ended });
        }
        std::str::from_utf8(&self.line).map(str::trim).map_err(|_| FrameError::Unexpected("format d'image inattendu"))
    }
}

/// What a picture's header said so far.
#[derive(Debug, Default, Clone, Copy)]
struct Header {
    width: Option<u32>,
    height: Option<u32>,
    depth: Option<u32>,
    maxval: Option<u32>,
}

impl Header {
    /// The header with one more line taken into account; comments and
    /// unknown lines (`TUPLTYPE`) change nothing.
    fn with_line(self, line: &str) -> Self {
        let mut words = line.split_ascii_whitespace();
        let (Some(key), Some(value)) = (words.next(), words.next().and_then(|v| v.parse().ok())) else { return self };
        match key {
            "WIDTH" => Self { width: Some(value), ..self },
            "HEIGHT" => Self { height: Some(value), ..self },
            "DEPTH" => Self { depth: Some(value), ..self },
            "MAXVAL" => Self { maxval: Some(value), ..self },
            _ => self,
        }
    }

    /// The picture's size, if the header describes 8-bit RGBA no larger
    /// than `max`.
    fn size(self, max: (u32, u32)) -> Result<(u32, u32), FrameError> {
        if self.depth != Some(4) || self.maxval != Some(255) {
            return Err(FrameError::Unexpected("format d'image inattendu"));
        }
        let (Some(w), Some(h)) = (self.width, self.height) else { return Err(FrameError::Unexpected("format d'image inattendu")) };
        if w == 0 || h == 0 || w > max.0 || h > max.1 {
            return Err(FrameError::Unexpected("image trop grande"));
        }
        Ok((w, h))
    }
}

/// Bytes of an RGBA picture of `size`, if they can be counted.
#[must_use]
pub fn frame_bytes((w, h): (u32, u32)) -> Option<usize> {
    usize::try_from(w).ok()?.checked_mul(usize::try_from(h).ok()?)?.checked_mul(BYTES_PER_PIXEL)
}

/// Reads `ffmpeg`'s error messages to their end; returns the first
/// non-empty lines (at most `MAX_ERROR_LINES`, each cut to
/// `MAX_ERROR_LINE` bytes; the rest of a longer line is dropped).
pub fn first_lines<R: BufRead>(mut reader: R) -> Vec<String> {
    let mut kept = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader).take(MAX_ERROR_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return kept,
            Ok(_) => {}
        }
        if line.last() != Some(&b'\n') && skip_rest_of_line(&mut reader).is_err() {
            return kept;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if !text.is_empty() && kept.len() < MAX_ERROR_LINES {
            kept.push(text.to_owned());
        }
    }
}

/// Reads and drops bytes up to and including the next line end (or the
/// end of the stream), without keeping them.
fn skip_rest_of_line<R: BufRead>(reader: &mut R) -> std::io::Result<()> {
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(());
        }
        if let Some(end) = buffer.iter().position(|b| *b == b'\n') {
            reader.consume(end + 1);
            return Ok(());
        }
        let all = buffer.len();
        reader.consume(all);
    }
}

/// Why a video stopped, in a few French words, from whether it showed
/// pictures and `ffmpeg`'s first error lines.
#[must_use]
pub fn failure_reason(had_frames: bool, errors: &[String]) -> String {
    /// Known `ffmpeg` messages, in the order they are looked for.
    const KNOWN: [(&str, &str); 5] = [
        ("No such file or directory", "fichier introuvable"),
        ("Permission denied", "accès refusé"),
        ("moov atom not found", "fichier incomplet ou abîmé"),
        ("Invalid data found", "fichier abîmé ou format inconnu"),
        ("does not contain any stream", "pas d'image dans ce fichier"),
    ];
    let known = KNOWN.iter().find(|(needle, _)| errors.iter().any(|line| line.contains(needle)));
    if let Some((_, reason)) = known {
        return (*reason).to_owned();
    }
    match errors.first() {
        Some(line) => shorten(line),
        None if had_frames => "la lecture s'est arrêtée".to_owned(),
        None => "aucune image décodée".to_owned(),
    }
}

/// An `ffmpeg` line without the "[demuxer @ address] " it may start with,
/// cut to `MAX_REASON_CHARS` characters.
fn shorten(line: &str) -> String {
    let text = match line.strip_prefix('[').and_then(|rest| rest.split_once("] ")) {
        Some((_, message)) => message,
        None => line,
    };
    let text = text.trim();
    match text.char_indices().nth(MAX_REASON_CHARS) {
        Some((cut, _)) => format!("{}…", text.get(..cut).unwrap_or(text)),
        None => text.to_owned(),
    }
}

/// Where a video player stands, as its reader thread saw it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum VideoState {
    /// `ffmpeg` runs; no picture yet.
    #[default]
    Starting,
    /// Pictures come.
    Playing,
    /// `ffmpeg` stopped or sent something unreadable: why, in French.
    Failed(String),
}

impl VideoState {
    /// The state once a picture has come (a failure stays).
    #[must_use]
    pub fn after_frame(self) -> Self {
        match self {
            Self::Failed(reason) => Self::Failed(reason),
            Self::Starting | Self::Playing => Self::Playing,
        }
    }

    /// The state once the stream ended for `reason` (the first failure
    /// stays).
    #[must_use]
    pub fn after_end(self, reason: String) -> Self {
        match self {
            Self::Failed(first) => Self::Failed(first),
            Self::Starting | Self::Playing => Self::Failed(reason),
        }
    }

    /// Why the video cannot play, once it failed.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        match self {
            Self::Failed(reason) => Some(reason),
            Self::Starting | Self::Playing => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// One PAM picture as `ffmpeg` writes it, filled with `value`.
    fn pam(w: u32, h: u32, value: u8) -> Vec<u8> {
        let mut bytes = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        bytes.extend(std::iter::repeat_n(value, frame_bytes((w, h)).unwrap()));
        bytes
    }

    #[test]
    fn a_frame_is_read_at_the_size_its_header_gives() {
        let mut stream = pam(4, 3, 7);
        stream.extend(pam(2, 6, 9));
        let mut reader = FrameReader::new(Cursor::new(stream), (1280, 720));
        let (pixels, size) = reader.next_frame().unwrap();
        assert_eq!(size, (4, 3));
        assert_eq!(pixels.len(), 4 * 3 * 4);
        assert!(pixels.iter().all(|b| *b == 7));
        let (pixels, size) = reader.next_frame().unwrap();
        assert_eq!(size, (2, 6), "a second picture may have another size");
        assert!(pixels.iter().all(|b| *b == 9));
        assert_eq!(reader.next_frame().unwrap_err(), FrameError::Ended);
    }

    #[test]
    fn frame_bytes_count_four_per_pixel() {
        assert_eq!(frame_bytes((960, 720)), Some(960 * 720 * 4));
        assert_eq!(frame_bytes((1280, 720)), Some(3_686_400));
        assert_eq!(frame_bytes((0, 720)), Some(0));
    }

    #[test]
    fn a_stream_cut_inside_a_frame_has_ended() {
        let mut stream = pam(4, 3, 1);
        stream.truncate(stream.len() - 5);
        let mut reader = FrameReader::new(Cursor::new(stream), (1280, 720));
        assert_eq!(reader.next_frame().unwrap_err(), FrameError::Ended);
        let mut empty = FrameReader::new(Cursor::new(Vec::new()), (1280, 720));
        assert_eq!(empty.next_frame().unwrap_err(), FrameError::Ended);
    }

    #[test]
    fn a_picture_larger_than_asked_is_refused() {
        let mut reader = FrameReader::new(Cursor::new(pam(1282, 720, 0)), (1280, 720));
        assert_eq!(reader.next_frame().unwrap_err(), FrameError::Unexpected("image trop grande"));
    }

    #[test]
    fn a_stream_that_is_not_rgba_pam_is_refused() {
        let rgb = b"P7\nWIDTH 2\nHEIGHT 2\nDEPTH 3\nMAXVAL 255\nENDHDR\n".to_vec();
        let mut reader = FrameReader::new(Cursor::new(rgb), (1280, 720));
        assert!(matches!(reader.next_frame(), Err(FrameError::Unexpected(_))));
        let mut raw = FrameReader::new(Cursor::new(vec![0u8; 500]), (1280, 720));
        assert!(matches!(raw.next_frame(), Err(FrameError::Unexpected(_))), "raw bytes, no header");
        let endless = format!("P7\n{}", "# comment\n".repeat(40));
        let mut reader = FrameReader::new(Cursor::new(endless.into_bytes()), (1280, 720));
        assert!(matches!(reader.next_frame(), Err(FrameError::Unexpected(_))), "a header never ending");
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
        assert!(long.iter().all(|l| l.len() as u64 <= MAX_ERROR_LINE));
    }

    #[test]
    fn an_over_long_error_line_counts_once() {
        let mut text = "x".repeat(5000);
        text.push_str("\nnext line\n");
        let lines = first_lines(Cursor::new(text.into_bytes()));
        assert_eq!(lines.len(), 2, "the rest of the long line is dropped, not kept as fragments");
        assert_eq!(lines[0].len() as u64, MAX_ERROR_LINE);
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
        let missing = lines(&["[in#0 @ 0000026147323cc0] Error opening input: No such file or directory"]);
        assert_eq!(failure_reason(false, &missing), "fichier introuvable");
        let other = lines(&["[h264 @ 00ab] something odd happened"]);
        assert_eq!(failure_reason(true, &other), "something odd happened");
    }

    #[test]
    fn a_silent_stop_is_explained_by_what_was_seen() {
        assert_eq!(failure_reason(false, &[]), "aucune image décodée");
        assert_eq!(failure_reason(true, &[]), "la lecture s'est arrêtée");
        let long = "é".repeat(200);
        let reason = failure_reason(false, &[long]);
        assert_eq!(reason.chars().count(), MAX_REASON_CHARS + 1, "cut, with an ellipsis");
    }

    #[test]
    fn a_player_starts_plays_then_fails_once() {
        let state = VideoState::default();
        assert_eq!(state, VideoState::Starting);
        assert_eq!(state.failure(), None);
        let state = state.after_frame();
        assert_eq!(state, VideoState::Playing);
        let state = state.after_end("fichier introuvable".to_owned());
        assert_eq!(state.failure(), Some("fichier introuvable"));
        let state = state.after_end("autre chose".to_owned()).after_frame();
        assert_eq!(state.failure(), Some("fichier introuvable"), "the first failure stays");
        assert_eq!(VideoState::Starting.after_end("aucune image décodée".to_owned()).failure(), Some("aucune image décodée"));
    }
}
