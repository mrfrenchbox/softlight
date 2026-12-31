//! What each system offers to reach its cameras through `ffmpeg`:
//! Video4Linux, DirectShow on Windows, AVFoundation on the Mac. Which
//! devices there are, what `ffmpeg` is told to open one, and what its
//! messages mean. All of it is pure but `System::devices`, and none of it
//! depends on the system it is compiled for, so every system's part is
//! tested on any of them.
//!
//! What `ffmpeg` is told to open always comes from the list the system gives,
//! never from a show file: a show only holds a name to look for in it.
//!
//! Called by a reader's thread (`live`), and by `live::devices`.

use std::ffi::OsString;
use std::io::BufReader;
use std::path::Path;

use super::{Wanted, Way};
use crate::ffmpeg::{pipe, program};

/// The size asked for when nobody chose one: every webcam has it, and it is
/// read in a few milliseconds.
const USUAL_SIZE: (u32, u32) = (1280, 720);
/// The largest picture kept, whatever the device gives.
const LARGEST: (u32, u32) = (1920, 1080);
/// Pictures per second asked for.
const RATE: &str = "30";
/// Where Linux lists its video devices.
const LINUX_DEVICES: &str = "/sys/class/video4linux";

/// A camera or a capture card of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// How it is reached.
    pub way: Way,
    /// Its name, as the system gives it.
    pub name: String,
    /// Where it is plugged in, in the system's own words; empty when it
    /// does not say.
    pub place: String,
    /// What `ffmpeg` opens it by, now.
    pub(super) opened_by: String,
}

impl Device {
    /// A device that is in no list, for tests: it can be named, not opened.
    #[doc(hidden)]
    #[must_use]
    pub fn made_up(name: &str, place: &str) -> Self {
        Self { way: Way::Plugged, name: name.to_owned(), place: place.to_owned(), opened_by: String::new() }
    }

    /// The source `name` of another program: known by its name alone, and
    /// never opened by a `LiveReader`.
    #[must_use]
    pub fn shared(way: Way, name: String) -> Self {
        Self { way, name, place: String::new(), opened_by: String::new() }
    }
}

/// A way of opening a device. Few take everything that is asked: when one
/// way is refused, the next one is tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    /// Compressed pictures: large ones do not fit otherwise in USB 2.
    pub jpeg: bool,
    /// The size asked for.
    pub sized: bool,
    /// The number of pictures per second.
    pub paced: bool,
}

/// As the device likes.
const AS_IT_IS: Attempt = Attempt { jpeg: false, sized: false, paced: false };
const SIZED: Attempt = Attempt { sized: true, paced: true, ..AS_IT_IS };
const COMPRESSED: Attempt = Attempt { jpeg: true, ..SIZED };

/// How a reader reaches the devices of a computer.
pub trait Reach: Send + 'static {
    /// The devices there are now. Waits for the system.
    fn devices(&self, ffmpeg: &Path) -> Vec<Device>;
    /// The ways of opening one, the best first.
    fn attempts(&self) -> &'static [Attempt];
    /// What opens `device` one way, up to the input itself.
    fn input(&self, device: &Device, attempt: Attempt, size: Option<(u32, u32)>) -> Vec<OsString>;
}

/// The systems whose cameras softlight reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    /// Video4Linux.
    Linux,
    /// DirectShow.
    Windows,
    /// AVFoundation.
    Mac,
}

impl System {
    /// The one softlight runs on; `None` for one it does not know.
    pub const fn here() -> Option<Self> {
        if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else if cfg!(windows) {
            Some(Self::Windows)
        } else if cfg!(target_os = "macos") {
            Some(Self::Mac)
        } else {
            None
        }
    }
}

impl Reach for System {
    fn devices(&self, ffmpeg: &Path) -> Vec<Device> {
        match self {
            Self::Linux => linux_devices(Path::new(LINUX_DEVICES)),
            Self::Windows => directshow_devices(&listed(ffmpeg, &["-list_devices", "true", "-f", "dshow", "-i", "dummy"])),
            Self::Mac => avfoundation_devices(&listed(ffmpeg, &["-f", "avfoundation", "-list_devices", "true", "-i", ""])),
        }
    }

    fn attempts(&self) -> &'static [Attempt] {
        match self {
            // The driver brings a size or a pace it lacks to the nearest.
            Self::Linux => &[COMPRESSED, SIZED, AS_IT_IS],
            // DirectShow refuses what the device does not have as asked.
            Self::Windows => &[COMPRESSED, SIZED, Attempt { sized: true, ..AS_IT_IS }, AS_IT_IS],
            // The Mac unpacks compressed pictures itself, and refuses the
            // pace `ffmpeg` asks for by itself (29.97).
            Self::Mac => &[SIZED, Attempt { paced: true, ..AS_IT_IS }, AS_IT_IS],
        }
    }

    fn input(&self, device: &Device, attempt: Attempt, size: Option<(u32, u32)>) -> Vec<OsString> {
        let (format, own, jpeg): (_, &[&str], [&str; 2]) = match self {
            Self::Linux => ("v4l2", &[], ["-input_format", "mjpeg"]),
            // Its usual buffer holds less than a large picture.
            Self::Windows => ("dshow", &["-rtbufsize", "128M"], ["-vcodec", "mjpeg"]),
            Self::Mac => ("avfoundation", &[], ["", ""]),
        };
        let mut args: Vec<OsString> = beginning();
        args.extend(["-f", format].into_iter().chain(own.iter().copied()).map(OsString::from));
        if attempt.jpeg {
            args.extend(jpeg.map(OsString::from));
        }
        if attempt.sized {
            let (w, h) = size.unwrap_or(USUAL_SIZE);
            args.extend(["-video_size".into(), format!("{w}x{h}").into()]);
        }
        if attempt.paced {
            args.extend(["-framerate", RATE].map(OsString::from));
        }
        args.push("-i".into());
        args.push(match self {
            Self::Linux => device.opened_by.clone().into(),
            Self::Windows => format!("video={}", device.opened_by).into(),
            Self::Mac => format!("{}:none", device.opened_by).into(),
        });
        args
    }
}

/// What every process is told first: say only what goes wrong, and give each
/// picture as soon as it comes.
pub(super) fn beginning() -> Vec<OsString> {
    ["-hide_banner", "-nostdin", "-loglevel", "error", "-fflags", "nobuffer", "-flags", "low_delay", "-analyzeduration", "100000"].map(OsString::from).to_vec()
}

/// What follows the input: its pictures as they come, never one more nor
/// one less (each is given its own thirtieth of a second, whatever the
/// device's pace), inside `LARGEST`, in the colours of HD video, each
/// handed over whole at once.
pub(super) fn output() -> Vec<OsString> {
    let (w, h) = LARGEST;
    let filter = format!(
        "scale='min({w},iw)':'min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2:out_color_matrix=bt709:out_range=tv,\
         setsar=1,format=yuv420p,setpts=N/({RATE}*TB)"
    );
    ["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &filter, "-r", RATE, "-f", "yuv4mpegpipe", "-flush_packets", "1", "-"].map(OsString::from).to_vec()
}

/// The device a show means: of those of that name, the one plugged in at
/// the same place, else the first.
pub(super) fn pick(devices: Vec<Device>, wanted: &Wanted) -> Option<Device> {
    let mut alike: Vec<Device> = devices.into_iter().filter(|d| d.name == wanted.name).collect();
    if alike.is_empty() {
        return None;
    }
    let same = alike.iter().position(|d| d.place == wanted.place).unwrap_or(0);
    Some(alike.swap_remove(same))
}

/// What `ffmpeg` writes when asked for its devices (it ends with an error:
/// there is no input).
fn listed(ffmpeg: &Path, args: &[&str]) -> Vec<String> {
    let Ok(mut child) = program::command(ffmpeg).arg("-hide_banner").args(args).stdout(std::process::Stdio::null()).spawn() else { return Vec::new() };
    let mut lines = Vec::new();
    if let Some(messages) = child.stderr.take() {
        pipe::each_line(BufReader::new(messages), |line| {
            if lines.len() < MOST_LINES {
                lines.push(line.to_owned());
            }
        });
    }
    // It has closed its messages: it is over, or about to be.
    let _ = child.wait();
    lines
}

/// More than any computer's devices take.
const MOST_LINES: usize = 400;

/// The devices Linux lists in `root`, in the order of their numbers.
fn linux_devices(root: &Path) -> Vec<Device> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    let mut found: Vec<(u32, Device)> = entries.flatten().filter_map(|entry| linux_device(&entry.path())).collect();
    found.sort_by_key(|(number, _)| *number);
    found.into_iter().map(|(_, device)| device).collect()
}

/// The device of one folder of the list, with its number. A webcam has a
/// second one, that gives facts about its pictures and no picture: left out.
fn linux_device(folder: &Path) -> Option<(u32, Device)> {
    let number = folder.file_name()?.to_str()?.strip_prefix("video")?.parse().ok()?;
    let line = |file: &str| std::fs::read_to_string(folder.join(file)).ok().map(|text| text.trim().to_owned());
    let last_name = |path: std::io::Result<std::path::PathBuf>| path.ok()?.file_name().map(|name| name.to_string_lossy().into_owned());
    let webcam = last_name(std::fs::read_link(folder.join("device/driver"))).is_some_and(|driver| driver == "uvcvideo");
    if webcam && line("index").is_some_and(|index| index != "0") {
        return None;
    }
    let name = line("name").filter(|name| !name.is_empty())?;
    // The USB port, such as « 1-4:1.0 »; nothing for a made-up camera.
    let place = last_name(std::fs::canonicalize(folder.join("device"))).unwrap_or_default();
    Some((number, Device { way: Way::Plugged, name, place, opened_by: format!("/dev/video{number}") }))
}

/// `line` without the « [dshow @ 0x…] » it starts with.
fn without_origin(line: &str) -> &str {
    line.strip_prefix('[').and_then(|rest| rest.split_once("] ")).map_or(line, |(_, message)| message).trim()
}

/// The devices in what `ffmpeg` says of DirectShow. Each is a name between
/// quotes, then a line with its « alternative name », which holds the
/// place it is plugged in. What it gives follows the name (« (video) »;
/// « (none) » for a made-up camera at rest); an older `ffmpeg` has a title
/// before the cameras and another before the microphones instead.
fn directshow_devices(lines: &[String]) -> Vec<Device> {
    let mut found: Vec<Device> = Vec::new();
    // Under the title of the cameras; and whether the last name was one.
    let (mut cameras, mut kept) = (false, false);
    for line in lines.iter().map(|line| without_origin(line)) {
        if line.starts_with("DirectShow ") {
            cameras = line.contains("video devices");
        } else if let Some(other) = line.strip_prefix("Alternative name ") {
            if let Some(device) = found.last_mut().filter(|_| kept) {
                device.place = other.trim_matches('"').to_owned();
                device.opened_by.clone_from(&device.place);
            }
        } else if let Some((name, gives)) = line.strip_prefix('"').and_then(|rest| rest.rsplit_once('"')) {
            let gives = gives.trim();
            kept = if gives.is_empty() { cameras } else { gives.contains("video") || gives.contains("none") };
            if kept {
                // A « : » would start the name of a microphone.
                found.push(Device { way: Way::Plugged, name: name.to_owned(), place: String::new(), opened_by: name.replace(':', "_") });
            }
        }
    }
    found
}

/// The devices in what `ffmpeg` says of AVFoundation: a number between
/// brackets, then a name, under the title of the cameras. The screens it
/// also lists are left out.
fn avfoundation_devices(lines: &[String]) -> Vec<Device> {
    let mut cameras = false;
    let mut found = Vec::new();
    for line in lines.iter().map(|line| without_origin(line)) {
        if line.contains("AVFoundation ") && line.ends_with("devices:") {
            cameras = line.contains("video");
        } else if let Some((number, name)) = line.strip_prefix('[').and_then(|rest| rest.split_once("] "))
            && cameras
            && number.parse::<u32>().is_ok()
            && !name.starts_with("Capture screen")
        {
            found.push(Device { way: Way::Plugged, name: name.trim().to_owned(), place: String::new(), opened_by: number.to_owned() });
        }
    }
    found
}

/// Why a device gave no picture, in a few French words, from `ffmpeg`'s
/// first messages.
pub(super) fn reason(errors: &[String]) -> String {
    /// What the messages of each system hold, in the order looked for.
    const KNOWN: [(&str, &str); 12] = [
        ("busy", "déjà utilisée par un autre logiciel"),
        ("already in use", "déjà utilisée par un autre logiciel"),
        ("Could not run graph", "déjà utilisée par un autre logiciel"),
        ("Permission denied", "accès refusé par le système"),
        ("not permitted", "accès refusé par le système : autorise l'appareil photo dans ses réglages"),
        ("not authorized", "accès refusé par le système : autorise l'appareil photo dans ses réglages"),
        ("No such device", "débranchée"),
        ("No such file or directory", "débranchée"),
        ("Unknown input format", "ce programme ffmpeg ne sait pas lire les caméras"),
        ("Input/output error", "elle ne répond pas"),
        ("Cannot find a proper format", "elle donne des images que softlight ne connaît pas"),
        ("Invalid data found", "elle donne des images que softlight ne connaît pas"),
    ];
    let known = KNOWN.iter().find(|(words, _)| errors.iter().any(|line| line.contains(words)));
    known.map_or_else(|| pipe::failure_reason(false, errors), |(_, reason)| (*reason).to_owned())
}

#[cfg(test)]
mod tests;
