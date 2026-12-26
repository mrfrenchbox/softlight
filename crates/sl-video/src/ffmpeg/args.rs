//! What an `ffmpeg` process that plays a run is told, as pure functions:
//! which pictures (`-ss` just before the first, at a constant rate, so the
//! n-th picture that comes is known to be the n-th of the run), how large,
//! and in which form. Called each time a run starts (`segment`), and to
//! know how heavy its pictures will be (`decoder`, `can_ping_pong`).

use std::ffi::OsString;
use std::path::Path;

use crate::clip::Rate;
use crate::ffmpeg::pipe::Wire;
use crate::ffmpeg::plan::Run;
use crate::ffmpeg::program;

/// How far before its first picture a run starts reading, in pictures: the
/// picture before is dropped, this one kept whatever the rounding of times.
const BEFORE_FIRST: f64 = 0.5;

/// What does not change from one run of a video to the next.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    /// The video's pictures per second.
    pub rate: Rate,
    /// How pictures come down the pipe.
    pub wire: Wire,
    /// Largest picture.
    pub limit: (u32, u32),
    /// Decoded and scaled on a single core.
    pub one_core: bool,
    /// Decoded by the graphics card, when `ffmpeg` finds one that can.
    pub on_card: bool,
}

/// The arguments of the process that gives `run` of the file `path`.
pub fn run_args(path: &Path, run: &Run, form: Form) -> Result<Vec<OsString>, String> {
    let mut args = program::input(path, &before_input(run, form))?;
    let filter = filter(run.stride, form);
    let count = run.count.to_string();
    let (format, pixels): (&[&str], &str) = match form.wire {
        Wire::Yuv => (&["-f", "yuv4mpegpipe"], "yuv420p"),
        Wire::Rgba => (&["-f", "image2pipe", "-c:v", "pam"], "rgba"),
    };
    let chosen = ["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &filter, "-frames:v", &count];
    let output = ["-pix_fmt", pixels, "-"];
    args.extend(chosen.iter().chain(format).chain(&output).map(OsString::from));
    Ok(args)
}

/// Where to start reading and what decodes (one core, the graphics card),
/// as options put before the input.
fn before_input(run: &Run, form: Form) -> Vec<OsString> {
    let mut options: Vec<OsString> = vec!["-loglevel".into(), "error".into()];
    if form.one_core {
        options.extend(["-filter_threads", "1", "-threads", "1"].map(OsString::from));
    }
    if form.on_card {
        // `auto`: with no card that reads this format, `ffmpeg` goes on
        // with the processor by itself. Pictures come back in memory, for
        // the same filters as the others.
        options.extend(["-hwaccel", "auto"].map(OsString::from));
    }
    if run.from > 0 {
        // Pictures are counted in millions at most: exact.
        let seconds = (run.from as f64 - BEFORE_FIRST) / form.rate.value();
        options.extend(["-ss".into(), format!("{seconds:.6}").into()]);
    }
    options
}

/// The pictures asked for: a constant rate first (so none is scaled for
/// nothing), square pixels (an anamorphic video gets its displayed shape),
/// then the largest size with that shape inside the limit, never larger
/// than the video, with even sides. `ffmpeg` has already turned a video
/// filmed upright.
fn filter(stride: u64, form: Form) -> String {
    let Rate { num, den } = form.rate;
    let den = u64::from(den).saturating_mul(stride.max(1));
    let (w, h) = form.limit;
    let (w, h) = (w.max(2), h.max(2));
    format!(
        "fps={num}/{den},setpts=N,scale=trunc(iw*sar/2)*2:ih,setsar=1,\
         scale='min({w},iw)':'min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
    )
}

/// The size `filter` gives a video of `size` pixels (as displayed).
pub fn fitted((w, h): (u32, u32), limit: (u32, u32)) -> (u32, u32) {
    let (limit_w, limit_h) = (f64::from(limit.0.max(2)), f64::from(limit.1.max(2)));
    let (w, h) = (f64::from(w.max(2)), f64::from(h.max(2)));
    let scale = (limit_w / w).min(limit_h / h).min(1.0);
    let even = |side: f64| {
        // At most a picture's side.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let half = ((side * scale) / 2.0).floor() as u32;
        (half * 2).max(2)
    };
    (even(w), even(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: Run = Run {
        from: 60,
        count: 240,
        stride: 1,
        keep: false,
    };
    const FORM: Form = Form {
        rate: Rate {
            num: 30_000,
            den: 1001,
        },
        wire: Wire::Yuv,
        limit: (1920, 1080),
        one_core: false,
        on_card: false,
    };

    fn args(run: Run, form: Form) -> Vec<String> {
        let args = run_args(Path::new("clip.mp4"), &run, form).unwrap();
        args.iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    fn after(args: &[String], option: &str) -> String {
        let at = args.iter().position(|a| a == option).unwrap_or_else(|| panic!("no {option}"));
        args[at + 1].clone()
    }

    #[test]
    fn a_run_reads_from_half_a_picture_before_its_first() {
        let args = args(RUN, FORM);
        let seek: f64 = after(&args, "-ss").parse().unwrap();
        assert!((seek - 59.5 * 1001.0 / 30_000.0).abs() < 1e-5, "{seek}");
        let place = |option: &str| args.iter().position(|a| a == option).unwrap();
        assert!(place("-ss") < place("-i"), "a seek, not pictures dropped one by one");
        assert_eq!(after(&args, "-frames:v"), "240");
        assert_eq!(args.last().unwrap(), "-");
    }

    #[test]
    fn a_single_core_is_said_before_the_input() {
        assert!(!args(RUN, FORM).contains(&"-threads".to_owned()));
        let args = args(RUN, Form { one_core: true, ..FORM });
        assert_eq!((after(&args, "-threads"), after(&args, "-filter_threads")), ("1".to_owned(), "1".to_owned()));
        let place = |option: &str| args.iter().position(|a| a == option).unwrap();
        assert!(place("-threads") < place("-i"), "the decoder's, not the output's");
    }

    #[test]
    fn the_graphics_card_is_asked_for_before_the_input() {
        assert!(!args(RUN, FORM).contains(&"-hwaccel".to_owned()));
        let args = args(RUN, Form { on_card: true, ..FORM });
        assert_eq!(after(&args, "-hwaccel"), "auto");
        let place = |option: &str| args.iter().position(|a| a == option).unwrap();
        assert!(place("-hwaccel") < place("-i"));
    }

    #[test]
    fn a_run_from_the_start_does_not_seek() {
        let start = Run { from: 0, ..RUN };
        assert!(!args(start, FORM).contains(&"-ss".to_owned()));
    }

    #[test]
    fn pictures_come_at_a_constant_rate_whatever_the_file_does() {
        let filter = after(&args(RUN, FORM), "-vf");
        assert!(filter.starts_with("fps=30000/1001,setpts=N,"), "{filter}");
        let fast = Run { stride: 4, ..RUN };
        let filter = after(&args(fast, FORM), "-vf");
        assert!(filter.starts_with("fps=30000/4004,"), "{filter}");
    }

    #[test]
    fn yuv_and_rgba_have_their_own_stream() {
        let yuv = args(RUN, FORM);
        assert_eq!(after(&yuv, "-f"), "yuv4mpegpipe");
        assert_eq!(after(&yuv, "-pix_fmt"), "yuv420p");
        let rgba = args(RUN, Form { wire: Wire::Rgba, ..FORM });
        assert_eq!((after(&rgba, "-f"), after(&rgba, "-c:v")), ("image2pipe".to_owned(), "pam".to_owned()));
        assert_eq!(after(&rgba, "-pix_fmt"), "rgba");
    }

    #[test]
    fn the_video_keeps_its_shape_inside_the_limit_and_is_never_enlarged() {
        let filter = after(&args(RUN, FORM), "-vf");
        assert!(filter.contains("scale='min(1920,iw)':'min(1080,ih)':force_original_aspect_ratio=decrease"), "{filter}");
        assert_eq!(fitted((3840, 2160), (1920, 1080)), (1920, 1080));
        assert_eq!(fitted((1280, 720), (1920, 1080)), (1280, 720));
        assert_eq!(fitted((384, 216), (3840, 2160)), (384, 216));
        assert_eq!(fitted((1080, 1920), (1920, 1080)), (606, 1080));
        assert_eq!(fitted((1440, 1080), (1280, 720)), (960, 720));
        assert_eq!(fitted((853, 481), (1920, 1080)), (852, 480));
        assert_eq!(fitted((1, 1), (0, 0)), (2, 2));
    }

    #[test]
    fn an_address_is_refused() {
        assert!(run_args(Path::new("http://x/clip.mp4"), &RUN, FORM).is_err());
    }
}
