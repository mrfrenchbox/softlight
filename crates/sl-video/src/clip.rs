//! What a video file is, to show and to plan with: which reader plays it,
//! its codec, its size, its length, what is wrong with it. Found once per
//! file, by a decoder that opens it or by the `Prober` (`probe`), both on
//! their own threads; then plain data, copied where it is needed.

/// Which part of softlight reads a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// softlight itself (`sl-hap`).
    Hap,
    /// The `ffmpeg` program.
    Ffmpeg,
}

impl Reader {
    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hap => "HAP",
            Self::Ffmpeg => "ffmpeg",
        }
    }
}

/// A frame rate, as a fraction: 30000/1001 for 29.97 pictures per second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    /// Pictures…
    pub num: u32,
    /// …in this many seconds. Never 0.
    pub den: u32,
}

/// Rates whose text (two decimals) hides an exact fraction of 1001.
const NTSC: [(f64, u32); 5] = [
    (11.99, 12_000),
    (23.976, 24_000),
    (29.97, 30_000),
    (59.94, 60_000),
    (119.88, 120_000),
];
/// How far from such a rate a number read as text may be.
const NTSC_TOLERANCE: f64 = 0.011;
/// Pictures per second beyond which a rate is taken as this: no screen
/// shows more, and a damaged file may say anything.
const FASTEST: f64 = 120.0;
/// Slowest rate, in pictures per second.
const SLOWEST: f64 = 0.1;
/// Denominator of a rate that is no whole number.
const THOUSANDTHS: f64 = 1000.0;

impl Rate {
    /// The rate taken when a file does not say.
    pub const USUAL: Self = Self { num: 25, den: 1 };

    /// The rate written `pictures` per second, put within what can be
    /// played; `USUAL` when it is no rate.
    #[must_use]
    pub fn per_second(pictures: f64) -> Self {
        if !pictures.is_finite() || pictures <= 0.0 {
            return Self::USUAL;
        }
        let pictures = pictures.clamp(SLOWEST, FASTEST);
        if let Some((_, num)) = NTSC.iter().find(|(rate, _)| (rate - pictures).abs() < NTSC_TOLERANCE) {
            return Self {
                num: *num,
                den: 1001,
            };
        }
        // Within 0.1..=120 × 1000: fits.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = |v: f64| v.round().max(1.0) as u32;
        if (pictures - pictures.round()).abs() < 1e-6 {
            Self {
                num: whole(pictures),
                den: 1,
            }
        } else {
            Self {
                num: whole(pictures * THOUSANDTHS),
                den: whole(THOUSANDTHS),
            }
        }
    }

    /// Pictures per second.
    #[must_use]
    pub fn value(self) -> f64 {
        f64::from(self.num) / f64::from(self.den.max(1))
    }
}

/// What a video file is.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipInfo {
    /// Which part of softlight reads it.
    pub reader: Reader,
    /// The codec's name, as shown to the user ("HAP Q", "H.264").
    pub codec: String,
    /// Width and height as displayed, in pixels.
    pub size: (u32, u32),
    /// Length in seconds, when the file says.
    pub duration: Option<f64>,
    /// Number of pictures; about, with ffmpeg.
    pub frames: Option<u64>,
    /// Average pictures per second.
    pub rate: Rate,
    /// Pictures lost at the end of a file cut short (HAP).
    pub missing_frames: u64,
    /// The file asks for cuts or speeds that softlight does not follow
    /// (HAP): the whole video plays.
    pub edit_list_ignored: bool,
    /// Some pixels may be transparent.
    pub alpha: bool,
    /// Its pictures come as RGBA through `ffmpeg` (transparent, or RGB to
    /// begin with): heavier than the usual planes.
    pub rgba: bool,
}

impl ClipInfo {
    /// What a HAP file is, from its index.
    #[must_use]
    pub fn of_hap(info: &sl_hap::VideoInfo) -> Self {
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        Self {
            reader: Reader::Hap,
            codec: info.codec.name().to_owned(),
            size: (info.width, info.height),
            duration: Some(info.duration.as_secs_f64()).filter(|d| *d > 0.0),
            frames: Some(count(info.frame_count)),
            rate: Rate::per_second(info.frame_rate()),
            missing_frames: count(info.missing_frames),
            edit_list_ignored: info.edit_list_ignored,
            alpha: info.codec.has_alpha(),
            rgba: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_read_as_text_gets_its_exact_fraction_back() {
        let rate = |num, den| Rate { num, den };
        assert_eq!(Rate::per_second(25.0), rate(25, 1));
        assert_eq!(Rate::per_second(60.0), rate(60, 1));
        assert_eq!(Rate::per_second(29.97), rate(30_000, 1001));
        assert_eq!(Rate::per_second(23.98), rate(24_000, 1001));
        assert_eq!(Rate::per_second(59.94), rate(60_000, 1001));
        assert_eq!(Rate::per_second(12.5), rate(12_500, 1000));
        assert!((Rate::per_second(29.97).value() - 29.970_029_97).abs() < 1e-6);
    }

    #[test]
    fn a_rate_that_cannot_be_is_put_within_what_can_play() {
        for wrong in [0.0, -3.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Rate::per_second(wrong), Rate::USUAL, "{wrong}");
        }
        assert_eq!(Rate::per_second(90_000.0).num, 120);
        assert!(Rate::per_second(0.000_1).value() >= SLOWEST);
    }

    #[test]
    fn a_hap_file_is_described_from_its_index() {
        let info = sl_hap::VideoInfo {
            codec: sl_hap::Codec::HapQ,
            width: 1920,
            height: 1080,
            frame_count: 250,
            duration: std::time::Duration::from_secs(10),
            missing_frames: 3,
            edit_list_ignored: false,
        };
        let clip = ClipInfo::of_hap(&info);
        assert_eq!((clip.reader, clip.codec.as_str()), (Reader::Hap, "HAP Q"));
        assert_eq!((clip.size, clip.frames), ((1920, 1080), Some(250)));
        assert_eq!(clip.duration, Some(10.0));
        assert_eq!(clip.rate, Rate { num: 25, den: 1 });
        assert_eq!((clip.missing_frames, clip.alpha), (3, false));
    }
}
