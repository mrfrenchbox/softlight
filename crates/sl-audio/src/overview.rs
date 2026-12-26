//! A sound file looked at as a whole: how long it is, and how loud it is
//! all along, to draw its waveform.
//!
//! `overview` reads the file from one end to the other with `ffmpeg`, far
//! faster than it plays (a song in a second or so), and keeps only a
//! hundred values a second. It is called on a thread of the caller's own,
//! which `stop` ends early.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::track::{CHANNELS, FRAME_BYTES, Failure, Source, open, read_frames};

/// Values kept for a second of sound.
pub const PEAKS_PER_SECOND: u32 = 100;
/// Frames a second the file is read at: enough to see it.
const RATE: u32 = 8_000;
const FRAMES_PER_PEAK: usize = (RATE / PEAKS_PER_SECOND) as usize;
/// The longest sound looked at, in seconds.
const LONGEST: f64 = 4.0 * 3600.0;

/// How long a file is and how loud, all along.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    pub seconds: f64,
    /// The loudest of each hundredth of a second, 0 to 255.
    pub peaks: Vec<u8>,
}

impl Overview {
    /// The loudest between two instants, 0 to 1.
    #[must_use]
    pub fn peak(&self, from: f64, to: f64) -> f32 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // never negative, a few hours
        let index = |at: f64| (at.max(0.0) * f64::from(PEAKS_PER_SECOND)) as usize;
        let first = index(from).min(self.peaks.len());
        let last = index(to).max(first.saturating_add(1)).min(self.peaks.len());
        self.peaks.get(first..last).unwrap_or_default().iter().max().map_or(0.0, |peak| f32::from(*peak) / 255.0)
    }
}

/// Reads the whole of `path` with the program `ffmpeg`; `None` when `stop`
/// was set meanwhile.
///
/// # Errors
/// A short reason in French: no sound in it, unreadable…
pub fn overview(ffmpeg: &Path, path: &Path, stop: &AtomicBool) -> Result<Option<Overview>, String> {
    let said = |failure: Failure| match failure {
        Failure::NoSound => "pas de son dans ce fichier".to_owned(),
        Failure::Because(why) => why,
    };
    let mut source = open(ffmpeg, path, 0.0, Some(LONGEST), RATE).map_err(said)?;
    let Some(overview) = look(&mut source, stop) else { return Ok(None) };
    if overview.peaks.is_empty() {
        return Err(source.trouble().map_or_else(|| "pas de son dans ce fichier".to_owned(), said));
    }
    Ok(Some(overview))
}

fn look(source: &mut impl std::io::Read, stop: &AtomicBool) -> Option<Overview> {
    let mut bytes = [0_u8; FRAMES_PER_PEAK * FRAME_BYTES];
    let mut peaks = Vec::new();
    let mut frames: u64 = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let read = read_frames(source, &mut bytes);
        if read == 0 {
            break;
        }
        frames += read as u64;
        let samples = bytes[..read * CHANNELS * size_of::<f32>()].as_chunks::<4>().0;
        // A value that is no number counts as silence.
        let peak = samples.iter().map(|raw| f32::from_le_bytes(*raw).abs()).fold(0.0, f32::max);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 255
        peaks.push((peak.min(1.0) * 255.0).round() as u8);
    }
    #[allow(clippy::cast_precision_loss)] // a few hours
    let seconds = frames as f64 / f64::from(RATE);
    Some(Overview { seconds, peaks })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `frames` of sound at `level`, as `ffmpeg` writes it.
    fn sound(frames: usize, level: f32) -> Vec<u8> {
        (0..frames * CHANNELS).flat_map(|i| (if i % 2 == 0 { level } else { -level / 2.0 }).to_le_bytes()).collect()
    }

    #[test]
    fn a_sound_is_measured_and_its_loudness_kept_all_along() {
        let bytes = [sound(8000, 0.25), sound(4040, 1.5)].concat();
        let seen = look(&mut bytes.as_slice(), &AtomicBool::new(false)).unwrap();
        assert!((seen.seconds - 1.505).abs() < 1e-9);
        assert_eq!(seen.peaks.len(), 151);
        assert!((seen.peak(0.0, 0.9) - 0.25).abs() < 0.01);
        assert_eq!(seen.peak(0.9, 1.2), 1.0, "the loudest of the part, never more than full");
        assert_eq!((seen.peak(50.0, 60.0), seen.peak(-5.0, -4.0) > 0.0), (0.0, true));
    }

    #[test]
    fn it_ends_when_told_to() {
        assert_eq!(look(&mut sound(8000, 1.0).as_slice(), &AtomicBool::new(true)), None);
    }

    #[test]
    fn a_real_file_is_read_by_ffmpeg_and_a_bad_one_says_why() {
        let Some(ffmpeg) = sl_video::find_ffmpeg(None, None, std::env::var_os("PATH")) else { return };
        let dir = tempfile::tempdir().unwrap();
        let (song, text) = (dir.path().join("ton.wav"), dir.path().join("texte.mp3"));
        let made = std::process::Command::new(&ffmpeg).args(["-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=2.5"]).arg(&song).status();
        assert!(made.unwrap().success());
        std::fs::write(&text, "rien à entendre").unwrap();
        let go_on = AtomicBool::new(false);
        let seen = overview(&ffmpeg, &song, &go_on).unwrap().unwrap();
        assert!((seen.seconds - 2.5).abs() < 0.05 && seen.peak(1.0, 2.0) > 0.05, "{} s", seen.seconds);
        assert!(overview(&ffmpeg, &text, &go_on).is_err());
        assert!(overview(&ffmpeg, &dir.path().join("absent.mp3"), &go_on).is_err());
    }
}
