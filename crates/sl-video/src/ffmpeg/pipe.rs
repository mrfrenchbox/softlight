//! What an `ffmpeg` process sends back, read without `ffmpeg` itself so
//! tests can feed it: its pictures, one after the other, and its error
//! messages.
//!
//! Pictures come as YUV4MPEG2 (one text header, then each picture's three
//! planes): a Full HD picture is 3 MB instead of 8 MB of RGBA, and nothing
//! is converted on the way. Videos with transparency, and those that are
//! RGB to begin with, come as RGBA in PAM images, each with a small text
//! header. Every size is checked before anything is allocated.
//!
//! Used by a run's reader threads (`segment`) and by `probe`.

use std::io::{BufRead, Read};

use crate::colors::YuvColors;
use crate::picture::{rgba_bytes, yuv420_bytes};

/// Largest width or height accepted.
pub const MAX_SIDE: u32 = 8192;
/// Most bytes a line of a header may have.
const MAX_HEADER_LINE: u64 = 256;
/// Most lines a PAM header may have, its first and last included.
const MAX_HEADER_LINES: usize = 16;
/// Error lines of `ffmpeg` kept to explain a failure; the rest is read
/// and dropped so the process never waits on a full pipe.
const MAX_ERROR_LINES: usize = 8;
/// Most bytes kept of one error line.
pub const MAX_LINE: u64 = 400;
/// Most characters of a reason shown to the user.
const MAX_REASON_CHARS: usize = 80;

/// How pictures come down the pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    /// YUV4MPEG2, 4:2:0, 8 bits.
    Yuv,
    /// PAM images, RGBA, 8 bits.
    Rgba,
}

impl Wire {
    /// Bytes of a picture of `size`, if they can be counted.
    pub fn picture_bytes(self, size: (u32, u32)) -> Option<usize> {
        match self {
            Self::Yuv => {
                let (luma, chroma) = yuv420_bytes(size)?;
                luma.checked_add(chroma.checked_mul(2)?)
            }
            Self::Rgba => rgba_bytes(size),
        }
    }
}

/// Why no more pictures can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipeError {
    /// The stream ended or broke: `ffmpeg` stopped (its error messages
    /// say why).
    Ended,
    /// The stream is not what was asked for (a short reason in French);
    /// `ffmpeg` may still be running.
    Unexpected(&'static str),
}

/// The stream is not in the format asked for.
const UNEXPECTED: PipeError = PipeError::Unexpected("format d'image inattendu");
/// A picture is larger than what was asked for.
const TOO_LARGE: PipeError = PipeError::Unexpected("image trop grande");

/// What the pictures of a YUV4MPEG2 stream are, from its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct YuvHeader {
    size: (u32, u32),
    colors: YuvColors,
}

/// Reads the pictures of a stream one at a time.
#[derive(Debug)]
pub struct PictureReader<R> {
    reader: R,
    wire: Wire,
    /// How to read the values, but for what the stream itself says.
    colors: YuvColors,
    /// Read before the first picture of a YUV stream.
    header: Option<YuvHeader>,
    /// The header line being read.
    line: Vec<u8>,
}

impl<R: BufRead> PictureReader<R> {
    /// A reader of `reader`; `colors` is how to read YUV values, except
    /// what the stream says itself (range, place of the colour samples).
    pub fn new(reader: R, wire: Wire, colors: YuvColors) -> Self {
        Self {
            reader,
            wire,
            colors,
            header: None,
            line: Vec::new(),
        }
    }

    /// Reads the next picture into `pixels` (its buffer is reused); gives
    /// its width and height. Blocks until it has come whole.
    pub fn next_into(&mut self, pixels: &mut Vec<u8>) -> Result<(u32, u32), PipeError> {
        let size = match self.wire {
            Wire::Yuv => self.next_yuv()?,
            Wire::Rgba => self.next_pam()?,
        };
        let bytes = self.wire.picture_bytes(size).ok_or(TOO_LARGE)?;
        pixels.resize(bytes, 0);
        self.reader
            .read_exact(pixels)
            .map_err(|_| PipeError::Ended)?;
        Ok(size)
    }

    /// How to read the values of the pictures read so far.
    pub fn colors(&self) -> YuvColors {
        self.header.map_or(self.colors, |header| header.colors)
    }

    /// Up to the planes of a YUV picture.
    fn next_yuv(&mut self) -> Result<(u32, u32), PipeError> {
        let header = match self.header {
            Some(header) => header,
            None => {
                let colors = self.colors;
                let header = yuv_header(self.read_line()?, colors)?;
                self.header = Some(header);
                header
            }
        };
        let line = self.read_line()?;
        if line == "FRAME" || line.starts_with("FRAME ") {
            Ok(header.size)
        } else {
            Err(UNEXPECTED)
        }
    }

    /// Reads one PAM header, from "P7" to "ENDHDR", and checks it
    /// describes 8-bit RGBA.
    fn next_pam(&mut self) -> Result<(u32, u32), PipeError> {
        if self.read_line()? != "P7" {
            return Err(UNEXPECTED);
        }
        let mut header = PamHeader::default();
        for _ in 1..MAX_HEADER_LINES {
            let line = self.read_line()?;
            if line == "ENDHDR" {
                return header.size();
            }
            header = header.with_line(line);
        }
        Err(UNEXPECTED)
    }

    /// One header line, without its end and surrounding spaces.
    fn read_line(&mut self) -> Result<&str, PipeError> {
        self.line.clear();
        let read = (&mut self.reader)
            .take(MAX_HEADER_LINE)
            .read_until(b'\n', &mut self.line)
            .map_err(|_| PipeError::Ended)?;
        if read == 0 {
            return Err(PipeError::Ended);
        }
        if self.line.last() != Some(&b'\n') {
            // Cut short: either the stream ended or the line is too long.
            let too_long = u64::try_from(read).is_ok_and(|r| r >= MAX_HEADER_LINE);
            return Err(if too_long {
                UNEXPECTED
            } else {
                PipeError::Ended
            });
        }
        std::str::from_utf8(&self.line)
            .map(str::trim)
            .map_err(|_| UNEXPECTED)
    }
}

/// A YUV4MPEG2 header: its size, and what it says of the values; `colors`
/// gives what it does not say.
fn yuv_header(line: &str, colors: YuvColors) -> Result<YuvHeader, PipeError> {
    let mut words = line.split_ascii_whitespace();
    if words.next() != Some("YUV4MPEG2") {
        return Err(UNEXPECTED);
    }
    let (mut width, mut height, mut colors) = (None, None, colors);
    for word in words {
        let mut letters = word.chars();
        let tag = letters.next();
        let rest = letters.as_str();
        match tag {
            Some('W') => width = rest.parse().ok(),
            Some('H') => height = rest.parse().ok(),
            Some('C') => {
                if !matches!(rest, "420" | "420jpeg" | "420mpeg2" | "420paldv") {
                    return Err(UNEXPECTED);
                }
                // ffmpeg writes « 420jpeg » also when the place is not known:
                // only a place on the left is news.
                colors.left_sited |= matches!(rest, "420mpeg2" | "420paldv");
            }
            Some('X') if rest == "COLORRANGE=FULL" => colors.full_range = true,
            Some('X') if rest == "COLORRANGE=LIMITED" => colors.full_range = false,
            _ => {}
        }
    }
    match (width, height) {
        (Some(w), Some(h)) => checked((w, h)).map(|size| YuvHeader { size, colors }),
        _ => Err(UNEXPECTED),
    }
}

/// A size within what is accepted.
fn checked((w, h): (u32, u32)) -> Result<(u32, u32), PipeError> {
    let fits = |side: u32| (1..=MAX_SIDE).contains(&side);
    if fits(w) && fits(h) {
        Ok((w, h))
    } else {
        Err(TOO_LARGE)
    }
}

/// What a PAM header said so far.
#[derive(Debug, Default, Clone, Copy)]
struct PamHeader {
    width: Option<u32>,
    height: Option<u32>,
    depth: Option<u32>,
    maxval: Option<u32>,
}

impl PamHeader {
    /// The header with one more line taken into account; comments and
    /// unknown lines (`TUPLTYPE`) change nothing.
    fn with_line(self, line: &str) -> Self {
        let mut words = line.split_ascii_whitespace();
        let key = words.next();
        let value = words.next().and_then(|v| v.parse().ok());
        let (Some(key), Some(value)) = (key, value) else {
            return self;
        };
        let value = Some(value);
        match key {
            "WIDTH" => Self {
                width: value,
                ..self
            },
            "HEIGHT" => Self {
                height: value,
                ..self
            },
            "DEPTH" => Self {
                depth: value,
                ..self
            },
            "MAXVAL" => Self {
                maxval: value,
                ..self
            },
            _ => self,
        }
    }

    /// The picture's size, if the header describes 8-bit RGBA.
    fn size(self) -> Result<(u32, u32), PipeError> {
        if self.depth != Some(4) || self.maxval != Some(255) {
            return Err(UNEXPECTED);
        }
        match (self.width, self.height) {
            (Some(w), Some(h)) => checked((w, h)),
            _ => Err(UNEXPECTED),
        }
    }
}

/// Reads `ffmpeg`'s messages to their end; returns the first non-empty
/// lines (at most `MAX_ERROR_LINES`, each cut to `MAX_LINE` bytes; the
/// rest of a longer line is dropped), without surrounding spaces.
pub fn first_lines<R: BufRead>(reader: R) -> Vec<String> {
    let mut kept = Vec::new();
    each_line(reader, |line| {
        let line = line.trim();
        if !line.is_empty() && kept.len() < MAX_ERROR_LINES {
            kept.push(line.to_owned());
        }
    });
    kept
}

/// Gives each line of `reader` to `take`, cut to `MAX_LINE` bytes and
/// without its end, until the stream ends or breaks.
pub fn each_line<R: BufRead>(mut reader: R, mut take: impl FnMut(&str)) {
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let whole = line.last() == Some(&b'\n');
        if !whole && skip_rest_of_line(&mut reader).is_err() {
            return;
        }
        let text = String::from_utf8_lossy(&line);
        take(text.trim_end_matches(['\r', '\n']));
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
pub fn failure_reason(had_pictures: bool, errors: &[String]) -> String {
    /// Known `ffmpeg` messages, in the order they are looked for.
    const KNOWN: [(&str, &str); 5] = [
        ("No such file or directory", "fichier introuvable"),
        ("Permission denied", "accès refusé"),
        ("moov atom not found", "fichier incomplet ou abîmé"),
        ("Invalid data found", "fichier abîmé ou format inconnu"),
        ("does not contain any stream", "pas d'image dans ce fichier"),
    ];
    let seen = |needle: &str| errors.iter().any(|line| line.contains(needle));
    if let Some((_, reason)) = KNOWN.iter().find(|(needle, _)| seen(needle)) {
        return (*reason).to_owned();
    }
    match errors.first() {
        Some(line) => shorten(line),
        None if had_pictures => "la lecture s'est arrêtée".to_owned(),
        None => "aucune image décodée".to_owned(),
    }
}

/// An `ffmpeg` line without the "[demuxer @ address] " it may start with,
/// cut to `MAX_REASON_CHARS` characters.
fn shorten(line: &str) -> String {
    let text = match line
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
    {
        Some((_, message)) => message,
        None => line,
    };
    let text = text.trim();
    match text.char_indices().nth(MAX_REASON_CHARS) {
        Some((cut, _)) => format!("{}…", text.get(..cut).unwrap_or(text)),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests;
