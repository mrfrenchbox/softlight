//! What a video file is, read from what `ffmpeg -i` says of it (a program
//! next to softlight may be `ffmpeg` alone, without `ffprobe`): its length,
//! and of its first real video track the codec, size, rate, and how its
//! values are to be read. The text is meant for people and comes from a
//! file anyone made: every line and number is bounded, and what cannot be
//! understood is left unknown.
//!
//! Run on the thread that opens a video, or on the `Prober`'s.

use std::io::BufReader;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

use crate::clip::{ClipInfo, Rate, Reader};
use crate::colors::{Matrix, YuvColors};
use crate::decoder::Failure;
use crate::ffmpeg::pipe::{self, MAX_SIDE, Wire};
use crate::ffmpeg::program;

/// Longest wait for `ffmpeg` to describe a file (a slow network drive).
const PATIENCE: Duration = Duration::from_secs(20);
/// How often the wait looks.
const LOOK_EVERY: Duration = Duration::from_millis(5);
/// Longest video taken as true, in seconds.
const MAX_SECONDS: f64 = 7.0 * 86_400.0;
/// What is said of a file without a video track.
const NO_PICTURE: &str = "pas d'image dans ce fichier";

/// A file described, and how its pictures are to be asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Described {
    /// For the user, and to plan with.
    pub clip: ClipInfo,
    /// How to read the values of its YUV pictures.
    pub colors: YuvColors,
    /// How its pictures come down the pipe.
    pub wire: Wire,
}

/// Asks `ffmpeg` (`program`) what `path` is. Waits for it.
pub fn describe(path: &Path, program: &Path) -> Result<Described, Failure> {
    let args = program::input(path, &[]).map_err(Failure::Because)?;
    let mut child = program::command(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .spawn()
        .map_err(|e| Failure::Because(format!("ffmpeg n'a pas démarré ({e})")))?;
    let Some(messages) = child.stderr.take() else {
        end(&mut child);
        return Err(Failure::Because("ffmpeg n'a pas démarré".to_owned()));
    };
    let reading = std::thread::spawn(move || {
        let (mut text, mut errors) = (Description::default(), Vec::new());
        pipe::each_line(BufReader::new(messages), |line| text.read(line, &mut errors));
        (text, errors)
    });
    let in_time = wait(&mut child, PATIENCE);
    end(&mut child);
    if !in_time {
        // The reading thread ends with the process.
        return Err(Failure::Because("ffmpeg ne répond pas".to_owned()));
    }
    let (text, errors) = reading.join().unwrap_or_default();
    // A file ffmpeg read, without a video track: sound only, say.
    let read = text.read;
    text.described().ok_or_else(|| Failure::Because(without_track(read, &errors)))
}

/// Why a file gives no video track: none in it, when ffmpeg `read` it; else
/// what ffmpeg said.
fn without_track(read: bool, errors: &[String]) -> String {
    if read { NO_PICTURE.to_owned() } else { pipe::failure_reason(false, errors) }
}

/// Waits for a process to end, at most `patience`; whether it did.
fn wait(child: &mut Child, patience: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < patience {
        match child.try_wait() {
            Ok(None) => std::thread::sleep(LOOK_EVERY),
            Ok(Some(_)) | Err(_) => return true,
        }
    }
    false
}

/// Ends a process. Best effort: it may already have.
fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// What `ffmpeg -i` said so far.
#[derive(Debug, Default)]
struct Description {
    duration: Option<f64>,
    track: Option<Track>,
    /// The last line was about the track kept: its rotation may follow.
    in_track: bool,
    /// ffmpeg read the file (« Input #0 … »).
    read: bool,
}

/// The first video track that is not a cover picture.
#[derive(Debug, Clone, PartialEq)]
struct Track {
    codec: String,
    format: String,
    colors: YuvColors,
    size: (u32, u32),
    /// Width of a pixel over its height.
    pixel_aspect: f64,
    rate: Option<f64>,
    /// Shown turned by a quarter: width and height exchanged.
    turned: bool,
}

impl Description {
    /// Takes one line into account; error lines (`[demuxer @ …] …`, or
    /// `ffmpeg`'s last words) go to `errors`.
    fn read(&mut self, line: &str, errors: &mut Vec<String>) {
        if line.starts_with("Input #") {
            self.read = true;
        } else if let Some(rest) = line.strip_prefix("  Duration: ") {
            self.duration = self.duration.or_else(|| duration(rest));
        } else if let Some(rest) = line.trim_start().strip_prefix("Stream #") {
            // Further in when its tracks are in a group (a time code track
            // next to the pictures, since ffmpeg 9).
            self.in_track = false;
            if self.track.is_none() {
                self.track = track(rest);
                self.in_track = self.track.is_some();
            }
        } else if self.in_track && line.contains("rotation of") {
            if let Some(track) = &mut self.track {
                track.turned = is_quarter_turn(line);
            }
        } else if !line.starts_with(' ') && errors.len() < 8 && !line.trim().is_empty() {
            errors.push(line.trim().to_owned());
        }
    }

    /// The file, if a video track was found.
    fn described(self) -> Option<Described> {
        let track = self.track?;
        let rate = track.rate.map_or(Rate::USUAL, Rate::per_second);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // bounded by MAX_SECONDS
        let frames = self
            .duration
            .map(|seconds| (seconds * rate.value()).round() as u64);
        let alpha = has_alpha(&track.format);
        let wire = if alpha || !is_yuv(&track.format) {
            Wire::Rgba
        } else {
            Wire::Yuv
        };
        Some(Described {
            clip: ClipInfo {
                reader: Reader::Ffmpeg,
                codec: track.codec.clone(),
                size: track.displayed(),
                duration: self.duration,
                frames,
                rate,
                missing_frames: 0,
                edit_list_ignored: false,
                alpha,
                rgba: wire == Wire::Rgba,
            },
            colors: track.colors,
            wire,
        })
    }
}

impl Track {
    /// Width and height as shown: square pixels, turned upright.
    fn displayed(&self) -> (u32, u32) {
        let (w, h) = self.size;
        let wide = (f64::from(w) * self.pixel_aspect).round();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
        let wide = wide.clamp(1.0, f64::from(MAX_SIDE)) as u32;
        if self.turned { (h, wide) } else { (wide, h) }
    }
}

/// "00:00:12.00, start: …" in seconds; `None` for "N/A".
fn duration(text: &str) -> Option<f64> {
    let clock = text.split(',').next()?.trim();
    let mut parts = clock.split(':');
    let mut next = || parts.next()?.parse::<f64>().ok();
    let seconds = next()? * 3600.0 + next()? * 60.0 + next()?;
    (seconds > 0.0 && seconds <= MAX_SECONDS).then_some(seconds)
}

/// A line "0:0[0x1](und): Video: h264 (High) …, yuv420p(tv, bt709), 1920x1080
/// [SAR 1:1 DAR 16:9], …, 25 fps, …" as a track; `None` for sound, a cover
/// picture, or a line not understood.
fn track(line: &str) -> Option<Track> {
    let (_, video) = line.split_once(": Video: ")?;
    if video.contains("(attached pic)") {
        return None;
    }
    let parts = split_outside_parentheses(video);
    let codec = codec_name(parts.first()?);
    let size_at = parts.iter().position(|part| size(part).is_some())?;
    let size_part = parts.get(size_at)?;
    let format = size_at
        .checked_sub(1)
        .filter(|at| *at > 0)
        .and_then(|at| parts.get(at))
        .map_or("", String::as_str);
    let rate = rate(&parts, " fps").or_else(|| rate(&parts, " tbr"));
    Some(Track {
        codec,
        format: format.split('(').next().unwrap_or_default().to_owned(),
        colors: colors(format, size(size_part)?),
        size: size(size_part)?,
        pixel_aspect: parts.iter().find_map(|p| pixel_aspect(p)).unwrap_or(1.0),
        rate,
        turned: false,
    })
}

/// The parts of a list written with commas, those inside parentheses or
/// brackets not counted.
fn split_outside_parentheses(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c == ',' && depth == 0 {
            parts.push(String::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(c);
        }
    }
    parts.iter().map(|p| p.trim().to_owned()).collect()
}

/// The codec's usual name: "h264 (High) (avc1 / 0x31637661)" is H.264.
fn codec_name(part: &str) -> String {
    /// Names longer than this are cut (a damaged file).
    const LONGEST: usize = 24;
    let code = part.split([' ', '(']).next().unwrap_or_default();
    let known = match code {
        "h264" => "H.264",
        "hevc" => "H.265",
        "av1" => "AV1",
        "vp8" => "VP8",
        "vp9" => "VP9",
        "prores" => "ProRes",
        "dnxhd" => "DNxHD",
        "mjpeg" => "MJPEG",
        "mpeg4" => "MPEG-4",
        "mpeg2video" => "MPEG-2",
        "qtrle" => "Animation",
        "hap" => "HAP",
        "cfhd" => "CineForm",
        other => return other.chars().take(LONGEST).collect::<String>().to_uppercase(),
    };
    known.to_owned()
}

/// "1920x1080 [SAR 1:1 DAR 16:9]" as a size that can be.
fn size(part: &str) -> Option<(u32, u32)> {
    let (w, h) = part.split(' ').next()?.split_once('x')?;
    let side = |text: &str| {
        let side = text.parse::<u32>().ok()?;
        (1..=MAX_SIDE).contains(&side).then_some(side)
    };
    Some((side(w)?, side(h)?))
}

/// The pixels' shape in "1920x1080 [SAR 4:3 DAR 16:9]" or "SAR 4:3 DAR …".
fn pixel_aspect(part: &str) -> Option<f64> {
    /// Beyond, the file is damaged.
    const MOST: f64 = 100.0;
    let (_, rest) = part.split_once("SAR ")?;
    let (num, den) = rest.split([' ', ']']).next()?.split_once(':')?;
    let (num, den) = (num.parse::<f64>().ok()?, den.parse::<f64>().ok()?);
    let aspect = num / den;
    (num > 0.0 && den > 0.0 && (1.0 / MOST..=MOST).contains(&aspect)).then_some(aspect)
}

/// "29.97 fps" or "90k tbn" among the parts, by its unit.
fn rate(parts: &[String], unit: &str) -> Option<f64> {
    let text = parts.iter().find_map(|p| p.strip_suffix(unit))?;
    let (number, factor) = match text.strip_suffix('k') {
        Some(thousands) => (thousands, 1000.0),
        None => (text, 1.0),
    };
    let rate = number.parse::<f64>().ok()? * factor;
    (rate > 0.0 && rate.is_finite()).then_some(rate)
}

/// Pictures at least this wide or tall whose file names no colour standard
/// are taken as HD: BT.709, as most players do; smaller ones as SD (BT.601).
const HD_SIZE: (u32, u32) = (1280, 720);

/// What "yuv420p(tv, bt709/bt709/unknown, progressive, left)" says of the
/// values of a picture of `size`. What it does not say: JPEG's own formats
/// use every value and put their colour samples between two pixels, the
/// others use the TV range with their colour samples on the left; the
/// standard follows the size (`HD_SIZE`).
fn colors(format: &str, (w, h): (u32, u32)) -> YuvColors {
    let (name, notes) = format.split_once('(').unwrap_or((format, ""));
    let jpeg = name.starts_with("yuvj");
    let hd = w >= HD_SIZE.0 || h >= HD_SIZE.1;
    let mut colors = YuvColors {
        matrix: if hd { Matrix::Bt709 } else { Matrix::Bt601 },
        full_range: jpeg,
        left_sited: !jpeg,
    };
    for note in notes.trim_end_matches(')').split(',').map(str::trim) {
        match note {
            "pc" => colors.full_range = true,
            "tv" => colors.full_range = false,
            "left" | "topleft" | "bottomleft" => colors.left_sited = true,
            "center" | "top" | "bottom" => colors.left_sited = false,
            other => {
                let space = other.split('/').next().unwrap_or_default();
                if let Some(matrix) = Matrix::named(space) {
                    colors.matrix = matrix;
                }
            }
        }
    }
    colors
}

/// Whether a pixel format carries transparency.
fn has_alpha(format: &str) -> bool {
    let with_alpha = ["yuva", "rgba", "bgra", "argb", "abgr", "gbrap", "ya8", "ya16", "ayuv", "vuya"];
    with_alpha.iter().any(|f| format.starts_with(f))
}

/// Whether a pixel format is YUV (or grey): its planes are what comes down
/// the pipe.
fn is_yuv(format: &str) -> bool {
    let yuv = ["yuv", "nv", "gray", "p0", "p2", "p4", "y2", "xyz", "uyvy", "yvyu"];
    format.is_empty() || yuv.iter().any(|f| format.starts_with(f))
}

/// "displaymatrix: rotation of -90.00 degrees": a quarter turn either way.
fn is_quarter_turn(line: &str) -> bool {
    let degrees = line
        .split_once("rotation of ")
        .and_then(|(_, rest)| rest.split(' ').next()?.parse::<f64>().ok());
    degrees.is_some_and(|d| ((d.abs() % 180.0) - 90.0).abs() < 1.0)
}

#[cfg(test)]
mod tests;
