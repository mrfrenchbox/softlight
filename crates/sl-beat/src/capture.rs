//! Capturing a sound, through cpal, for the threads that listen (the tempo,
//! `listener.rs`; a timecode, `timecode.rs`):
//! - « Son du PC » on Windows and macOS: an output device opened as an
//!   input, which cpal turns into a capture of what it plays (WASAPI
//!   loopback; on macOS 14.6 and later a process tap, which needs the
//!   permission « Enregistrement audio du système »). On Linux: the
//!   « Monitor of … » source of an output, as PulseAudio and PipeWire
//!   list it;
//! - « Entrée son »: an input device (line, microphone).
//!
//! The audio callback only mixes to one channel and queues (bounded,
//! dropped when full). A device that errors or disappears says so
//! (`Capture::broken`); opening it again is the caller's.

use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::{Choice, Devices, Problem, Source};

/// Room in the queue of captured pieces (about 10 ms each: a few seconds).
const PIECES: usize = 512;
/// How long opening a device may take.
const OPEN_WITHIN: Duration = Duration::from_secs(3);
/// On Linux, the end of a source's name that makes it a monitor of an
/// output (PulseAudio and PipeWire).
#[cfg(target_os = "linux")]
const MONITOR: &str = ".monitor";

/// A device open, its sound coming in.
pub struct Capture {
    /// Kept for as long as the sound is wanted (closed when dropped).
    _stream: cpal::Stream,
    pub device: String,
    /// Samples a second.
    pub rate: u32,
    /// The pieces captured, one channel, each with the instant it ended.
    pub pieces: Receiver<(Instant, Vec<f32>)>,
    /// Set by the stream's error callback when the device is gone.
    broken: Arc<Mutex<Option<String>>>,
}

impl Capture {
    /// Why the device is gone, said once.
    pub fn broken(&self) -> Option<String> {
        self.broken.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Opens the device of `choice` and starts capturing it.
pub fn open(host: &cpal::Host, choice: &Choice) -> Result<Capture, Problem> {
    let device = find(host, choice)?;
    let name = name_of(&device);
    // Outside Linux, « Son du PC » is an output opened as an input.
    let loopback = choice.source == Source::Computer && !cfg!(target_os = "linux");
    let refused = |e: cpal::Error| if loopback { Problem::NoComputerSound(e.to_string()) } else { Problem::Failed(e.to_string()) };
    let config = if loopback { device.default_output_config() } else { device.default_input_config() }.map_err(refused)?;
    let format = if mixable(config.sample_format()) { config.sample_format() } else { cpal::SampleFormat::F32 };
    let channels = usize::from(config.channels().max(1));
    let (pieces_in, pieces) = sync_channel(PIECES);
    let broken = Arc::new(Mutex::new(None));
    let broken_in = Arc::clone(&broken);
    let stream = device
        .build_input_stream_raw(
            config.config(),
            format,
            move |data: &cpal::Data, _: &cpal::InputCallbackInfo| {
                if let Some(mono) = mono(data, channels) {
                    // Full: the thread is behind; this piece is dropped.
                    let _ = pieces_in.try_send((Instant::now(), mono));
                }
            },
            move |error: cpal::Error| {
                if breaks(error.kind()) {
                    *broken_in.lock().unwrap_or_else(PoisonError::into_inner) = Some(error.to_string());
                }
            },
            Some(OPEN_WITHIN),
        )
        .map_err(refused)?;
    stream.play().map_err(refused)?;
    Ok(Capture { _stream: stream, device: name, rate: config.sample_rate(), pieces, broken })
}

/// Whether a stream error means the device is gone: an overrun, a real
/// time priority refused or a change of the default device (cpal follows
/// it by itself) is not.
fn breaks(kind: cpal::ErrorKind) -> bool {
    !matches!(kind, cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged)
}

/// The device of `choice`: the one named, or the system's default.
fn find(host: &cpal::Host, choice: &Choice) -> Result<cpal::Device, Problem> {
    let candidates = candidates(host, choice.source);
    if let Some(wanted) = &choice.device {
        return candidates.into_iter().find(|d| &name_of(d) == wanted).ok_or_else(|| Problem::Missing(wanted.clone()));
    }
    let default = default_device(host, choice.source, &candidates);
    default.or_else(|| candidates.into_iter().next()).ok_or_else(|| match choice.source {
        Source::Computer => Problem::NoComputerSound("aucune sortie son à écouter".to_owned()),
        _ => Problem::Missing("entrée son par défaut".to_owned()),
    })
}

/// The devices offered for `source`.
fn candidates(host: &cpal::Host, source: Source) -> Vec<cpal::Device> {
    let inputs = || host.input_devices().map(Iterator::collect::<Vec<_>>).unwrap_or_default();
    match source {
        Source::Manual => Vec::new(),
        #[cfg(target_os = "linux")]
        Source::Computer => inputs().into_iter().filter(is_monitor).collect(),
        #[cfg(not(target_os = "linux"))]
        Source::Computer => host.output_devices().map(Iterator::collect::<Vec<_>>).unwrap_or_default(),
        #[cfg(target_os = "linux")]
        Source::Input => inputs().into_iter().filter(|d| !is_monitor(d)).collect(),
        #[cfg(not(target_os = "linux"))]
        Source::Input => inputs(),
    }
}

/// The system's default device for `source`, among `candidates`.
fn default_device(host: &cpal::Host, source: Source, candidates: &[cpal::Device]) -> Option<cpal::Device> {
    match source {
        Source::Manual => None,
        // The monitor of the default output.
        #[cfg(target_os = "linux")]
        Source::Computer => {
            let output = host.default_output_device()?.id().ok()?;
            let monitor = format!("{}{MONITOR}", output.id());
            candidates.iter().find(|d| d.id().is_ok_and(|id| id.id() == monitor)).cloned()
        }
        #[cfg(not(target_os = "linux"))]
        Source::Computer => {
            let _ = candidates;
            host.default_output_device()
        }
        Source::Input => {
            let device = host.default_input_device()?;
            let name = name_of(&device);
            // On Linux the default source may be a monitor: not an input.
            candidates.iter().any(|d| name_of(d) == name).then_some(device)
        }
    }
}

/// Whether a Linux source is the monitor of an output.
#[cfg(target_os = "linux")]
fn is_monitor(device: &cpal::Device) -> bool {
    device.id().is_ok_and(|id| id.id().ends_with(MONITOR))
}

/// The devices of this computer, by source.
pub fn devices(host: &cpal::Host) -> Devices {
    let names = |source| candidates(host, source).iter().map(name_of).collect();
    Devices { computer: names(Source::Computer), inputs: names(Source::Input) }
}

/// A device's name as the system shows it.
fn name_of(device: &cpal::Device) -> String {
    device.description().map_or_else(|_| device.to_string(), |d| d.name().to_owned())
}

/// Whether `mono` reads samples of this format.
const fn mixable(format: cpal::SampleFormat) -> bool {
    use cpal::SampleFormat as F;
    matches!(format, F::F32 | F::F64 | F::I8 | F::I16 | F::I32 | F::U8 | F::U16)
}

/// The captured samples mixed to one channel, -1 to 1.
#[allow(clippy::cast_possible_truncation)] // f64 samples to f32: plenty for a tempo
fn mono(data: &cpal::Data, channels: usize) -> Option<Vec<f32>> {
    use cpal::SampleFormat as F;
    match data.sample_format() {
        F::F32 => data.as_slice::<f32>().map(|s| mix(s, channels, |x| x)),
        F::F64 => data.as_slice::<f64>().map(|s| mix(s, channels, |x| x as f32)),
        F::I8 => data.as_slice::<i8>().map(|s| mix(s, channels, |x| f32::from(x) / 128.0)),
        F::I16 => data.as_slice::<i16>().map(|s| mix(s, channels, |x| f32::from(x) / 32_768.0)),
        F::I32 => data.as_slice::<i32>().map(|s| mix(s, channels, |x| (f64::from(x) / 2_147_483_648.0) as f32)),
        F::U8 => data.as_slice::<u8>().map(|s| mix(s, channels, |x| (f32::from(x) - 128.0) / 128.0)),
        F::U16 => data.as_slice::<u16>().map(|s| mix(s, channels, |x| (f32::from(x) - 32_768.0) / 32_768.0)),
        _ => None,
    }
}

/// Interleaved `samples` of `channels` channels, averaged into one.
fn mix<T: Copy>(samples: &[T], channels: usize, to_f32: impl Fn(T) -> f32) -> Vec<f32> {
    let channels = channels.max(1);
    #[allow(clippy::cast_precision_loss)] // a handful of channels
    let scale = 1.0 / channels as f32;
    samples.chunks(channels).map(|frame| frame.iter().map(|&x| to_f32(x)).sum::<f32>() * scale).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaved_channels_are_averaged_and_scaled() {
        assert_eq!(mix(&[1.0f32, 0.0, 0.5, 0.5], 2, |x| x), vec![0.5, 0.5]);
        assert_eq!(mix(&[i16::MIN, i16::MIN], 2, |x| f32::from(x) / 32_768.0), vec![-1.0]);
        // A last frame cut short still counts for one sample.
        assert_eq!(mix(&[0.2f32, 0.2, 0.4], 2, |x| x).len(), 2);
        assert_eq!(mix(&[0.3f32], 0, |x| x), vec![0.3]);
    }

    #[test]
    fn only_a_lost_device_breaks_the_stream() {
        assert!(breaks(cpal::ErrorKind::DeviceNotAvailable));
        assert!(breaks(cpal::ErrorKind::StreamInvalidated));
        assert!(!breaks(cpal::ErrorKind::Xrun));
        assert!(!breaks(cpal::ErrorKind::DeviceChanged));
    }
}
