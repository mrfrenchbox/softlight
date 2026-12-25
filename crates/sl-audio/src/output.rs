//! The sound outputs of the computer (cpal): their names, and the one in
//! use, fed by the mixer from the sound card's own callback. Called by the
//! speaker's thread.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cpal::SampleFormat as Format;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::mix::Mixer;
use crate::track::CHANNELS;

/// How long opening a device may take.
const OPEN_WITHIN: Duration = Duration::from_secs(3);
/// Longest time believed between a callback and the sound it gives.
const MOST_LATENCY: Duration = Duration::from_millis(500);
/// Frames the callback has room for from the start: more than any card
/// asks at once.
const ROOM: usize = 16_384;

/// An output open.
pub struct Open {
    /// Kept for as long as sound is wanted (closed when dropped).
    _stream: cpal::Stream,
    pub device: String,
    /// Frames per second.
    pub rate: u32,
    /// Set by the error callback when the device is gone.
    broken: Arc<Mutex<Option<String>>>,
    /// Calls so far.
    calls: Arc<AtomicU64>,
}

impl Open {
    /// Why the device is gone, if it is.
    pub fn broken(&self) -> Option<String> {
        self.broken.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// How many times the card asked for sound.
    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }
}

/// The outputs of this computer, by name.
pub fn names(host: &cpal::Host) -> Vec<String> {
    host.output_devices().map(|devices| devices.map(|d| name_of(&d)).collect()).unwrap_or_default()
}

fn name_of(device: &cpal::Device) -> String {
    device.description().map_or_else(|_| device.to_string(), |d| d.name().to_owned())
}

/// Opens the output named `wanted` (`None`: the system's default) for what
/// `mixer` gives. An error says why, in French.
pub fn open(host: &cpal::Host, wanted: Option<&str>, mut mixer: Mixer) -> Result<Open, String> {
    let device = match wanted {
        Some(name) => host.output_devices().ok().and_then(|mut devices| devices.find(|d| name_of(d) == name)).ok_or_else(|| format!("sortie son « {name} » introuvable"))?,
        None => host.default_output_device().ok_or("aucune sortie son sur cet ordinateur")?,
    };
    let refused = |e: cpal::Error| format!("sortie son refusée ({e})");
    let config = device.default_output_config().map_err(refused)?;
    let format = if writable(config.sample_format()) { config.sample_format() } else { Format::F32 };
    let channels = usize::from(config.channels().max(1));
    let broken = Arc::new(Mutex::new(None));
    let calls = Arc::new(AtomicU64::new(0));
    let (broken_in, calls_in) = (Arc::clone(&broken), Arc::clone(&calls));
    let mut stereo: Vec<f32> = Vec::with_capacity(ROOM * CHANNELS);
    let stream = device
        .build_output_stream_raw(
            config.config(),
            format,
            move |data: &mut cpal::Data, info: &cpal::OutputCallbackInfo| {
                let stamp = info.timestamp();
                let latency = stamp.playback.saturating_duration_since(stamp.callback).min(MOST_LATENCY);
                stereo.resize(data.len() / channels * CHANNELS, 0.0);
                mixer.fill(&mut stereo, Instant::now() + latency);
                write(data, &stereo, channels);
                calls_in.fetch_add(1, Ordering::Relaxed);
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
    Ok(Open { _stream: stream, device: name_of(&device), rate: config.sample_rate(), broken, calls })
}

/// Whether a stream error means the device is gone: an underrun, a real
/// time priority refused or a change of the default device (cpal follows
/// it by itself) is not.
fn breaks(kind: cpal::ErrorKind) -> bool {
    !matches!(kind, cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged)
}

/// Whether `write` knows this kind of sample.
const fn writable(format: Format) -> bool {
    matches!(format, Format::F32 | Format::F64 | Format::I8 | Format::I16 | Format::I32 | Format::U8 | Format::U16)
}

/// The mixer's stereo in the card's own samples and channels.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // within -1..1, scaled to fit
fn write(data: &mut cpal::Data, stereo: &[f32], channels: usize) {
    match data.sample_format() {
        Format::F32 => spread(data.as_slice_mut::<f32>(), stereo, channels, |x| x),
        Format::F64 => spread(data.as_slice_mut::<f64>(), stereo, channels, f64::from),
        Format::I8 => spread(data.as_slice_mut::<i8>(), stereo, channels, |x| (x * 127.0) as i8),
        Format::I16 => spread(data.as_slice_mut::<i16>(), stereo, channels, |x| (x * 32_767.0) as i16),
        Format::I32 => spread(data.as_slice_mut::<i32>(), stereo, channels, |x| (f64::from(x) * 2_147_483_647.0) as i32),
        Format::U8 => spread(data.as_slice_mut::<u8>(), stereo, channels, |x| (x * 127.0 + 128.0) as u8),
        Format::U16 => spread(data.as_slice_mut::<u16>(), stereo, channels, |x| (x * 32_767.0 + 32_768.0) as u16),
        _ => {}
    }
}

/// Left and right on the first two channels, silence on the others; both
/// together on a card with a single one.
fn spread<T>(out: Option<&mut [T]>, stereo: &[f32], channels: usize, sample: impl Fn(f32) -> T) {
    let Some(out) = out else { return };
    for (frame, sides) in out.chunks_mut(channels.max(1)).zip(stereo.as_chunks::<CHANNELS>().0) {
        if let [only] = frame {
            *only = sample(0.5 * (sides[0] + sides[1]));
            continue;
        }
        for (index, value) in frame.iter_mut().enumerate() {
            *value = sample(sides.get(index).copied().unwrap_or(0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spread_on(channels: usize, frames: usize) -> Vec<f32> {
        let mut out = vec![9.0; channels * frames];
        spread(Some(&mut out), &[0.5, -0.25, 1.0, 0.0], channels, |x| x);
        out
    }

    #[test]
    fn stereo_goes_to_the_first_two_channels_or_to_the_only_one() {
        assert_eq!(spread_on(2, 2), [0.5, -0.25, 1.0, 0.0]);
        assert_eq!(spread_on(4, 2), [0.5, -0.25, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(spread_on(1, 2), [0.125, 0.5]);
    }

    #[test]
    fn only_a_lost_device_breaks_the_stream() {
        assert!(breaks(cpal::ErrorKind::DeviceNotAvailable));
        assert!(!breaks(cpal::ErrorKind::Xrun));
    }
}
