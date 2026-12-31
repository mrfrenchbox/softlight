//! The NDI runtime as softlight calls it: looked for, loaded, and the few
//! functions used, each behind a type that cannot misuse it (`Finder`,
//! `Receiver`, `Sender`).
//!
//! The C types and signatures come from the headers of the NDI SDK, whose
//! own licence (MIT, those files only) allows it: see `THIRD_PARTY.md`.
//!
//! What the runtime hands over is not trusted: a picture's size, line
//! length and pointer are checked before a byte of it is read, and C
//! enumerations are kept as plain numbers.
//!
//! An instance is used by the thread that made it, and by no other: none of
//! these types can be sent to another thread.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use libloading::Library;

use crate::port::{Heard, Inlet, Order, Outlet, Received, Sent, layout};

/// Most sources listed.
const MAX_SOURCES: u32 = 256;

const FRAME_VIDEO: c_int = 1;
const FRAME_ERROR: c_int = 4;
const PROGRESSIVE: c_int = 1;
/// « RGBX when there is no alpha channel, RGBA when there is ».
const COLOR_RGBX_RGBA: c_int = 2;
const BANDWIDTH_HIGHEST: c_int = 100;
/// The runtime writes the time of each picture itself.
const TIMECODE_BY_NDI: i64 = i64::MAX;

const fn four(code: [u8; 4]) -> u32 {
    u32::from_le_bytes(code)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Source {
    name: *const c_char,
    address: *const c_char,
}

#[repr(C)]
struct FindCreate {
    show_local: bool,
    groups: *const c_char,
    extra_ips: *const c_char,
}

#[repr(C)]
struct RecvCreate {
    source: Source,
    color: c_int,
    bandwidth: c_int,
    fields: bool,
    name: *const c_char,
}

#[repr(C)]
struct SendCreate {
    name: *const c_char,
    groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Video {
    width: c_int,
    height: c_int,
    four_cc: u32,
    rate_n: c_int,
    rate_d: c_int,
    aspect: c_float,
    format: c_int,
    timecode: i64,
    data: *mut u8,
    stride: c_int,
    metadata: *const c_char,
    timestamp: i64,
}

impl Video {
    const NONE: Self = Self {
        width: 0,
        height: 0,
        four_cc: 0,
        rate_n: 60,
        rate_d: 1,
        aspect: 0.0,
        format: PROGRESSIVE,
        timecode: TIMECODE_BY_NDI,
        data: std::ptr::null_mut(),
        stride: 0,
        metadata: null(),
        timestamp: 0,
    };
}

type Instance = *mut c_void;

/// Declares the functions of the runtime and how they are found in it.
macro_rules! functions {
    ($($field:ident = $symbol:literal: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Functions { $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }

        impl Functions {
            /// Every function, or the name of the first one that lacks.
            fn of(library: &Library) -> Result<Self, &'static str> {
                Ok(Self { $($field: {
                    // SAFETY: the signature is the one the SDK's header
                    // gives for this name, unchanged since NDI 4; the
                    // pointer is kept with the library (`Runtime`).
                    let found = unsafe { library.get::<unsafe extern "C" fn($($arg),*) $(-> $ret)?>(concat!($symbol, "\0").as_bytes()) };
                    *found.map_err(|_| $symbol)?
                },)* })
            }
        }
    };
}

functions! {
    initialize = "NDIlib_initialize": fn() -> bool;
    find_create = "NDIlib_find_create_v2": fn(*const FindCreate) -> Instance;
    find_destroy = "NDIlib_find_destroy": fn(Instance);
    find_wait = "NDIlib_find_wait_for_sources": fn(Instance, u32) -> bool;
    find_sources = "NDIlib_find_get_current_sources": fn(Instance, *mut u32) -> *const Source;
    recv_create = "NDIlib_recv_create_v3": fn(*const RecvCreate) -> Instance;
    recv_destroy = "NDIlib_recv_destroy": fn(Instance);
    recv_capture = "NDIlib_recv_capture_v2": fn(Instance, *mut Video, *mut c_void, *mut c_void, u32) -> c_int;
    recv_free_video = "NDIlib_recv_free_video_v2": fn(Instance, *const Video);
    recv_connections = "NDIlib_recv_get_no_connections": fn(Instance) -> c_int;
    send_create = "NDIlib_send_create": fn(*const SendCreate) -> Instance;
    send_destroy = "NDIlib_send_destroy": fn(Instance);
    send_video = "NDIlib_send_send_video_v2": fn(Instance, *const Video);
    send_connections = "NDIlib_send_get_no_connections": fn(Instance, u32) -> c_int;
    send_source = "NDIlib_send_get_source_name": fn(Instance) -> *const Source;
}

/// The functions, and the library they live in: dropped after them.
struct Runtime {
    call: Functions,
    _library: Library,
}

/// The NDI runtime of this computer.
#[derive(Clone)]
pub struct Ndi(Arc<Runtime>);

impl std::fmt::Debug for Ndi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ndi")
    }
}

/// The file names of the runtime, the newest first.
const FILES: &[&str] = if cfg!(windows) {
    &["Processing.NDI.Lib.x64.dll"]
} else if cfg!(target_os = "macos") {
    &["libndi.dylib"]
} else {
    &["libndi.so.6", "libndi.so.5"]
};
/// Where NDI's installers say they put it.
const TOLD_BY: [&str; 2] = ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5"];
/// Where it is otherwise. None on Windows: its installer always tells, and
/// a library is never looked for by name alone there (the folder softlight
/// is started from would count).
const USUAL: &[&str] = if cfg!(windows) {
    &[]
} else if cfg!(target_os = "macos") {
    &["/usr/local/lib", "/Library/NDI SDK for Apple/lib/macOS"]
} else {
    &["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/local/lib"]
};

/// Every place where the runtime may be, the best first. Whole paths only.
fn places(told: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let told = TOLD_BY.iter().filter_map(|name| told(name)).map(PathBuf::from);
    let folders = told.chain(USUAL.iter().map(PathBuf::from)).filter(|folder| folder.is_absolute());
    folders.flat_map(|folder| FILES.iter().map(move |file| folder.join(file))).collect()
}

impl Ndi {
    /// The runtime of this computer, loaded the first time it is found and
    /// kept until softlight ends; else why not, in a few French words.
    /// Installed while softlight runs, it is found the next time. The first
    /// time reads a library from the disk: not on the window's thread.
    ///
    /// # Errors
    /// It is not installed, or cannot be used.
    pub fn here() -> Result<Self, String> {
        static FOUND: OnceLock<Ndi> = OnceLock::new();
        if let Some(found) = FOUND.get() {
            return Ok(found.clone());
        }
        let file = places(|name| std::env::var_os(name)).into_iter().find(|file| file.is_file()).ok_or_else(|| format!("NDI n'est pas installé sur cet ordinateur ({})", crate::WHERE))?;
        let loaded = Self::load(&file)?;
        Ok(FOUND.get_or_init(|| loaded).clone())
    }

    /// The runtime in `file`.
    ///
    /// # Errors
    /// It cannot be loaded, is too old, or refuses this processor.
    pub fn load(file: &Path) -> Result<Self, String> {
        // SAFETY: loading a library runs its start-up code: this is NDI's
        // own, installed by the user, at a whole path (`places`).
        let library = unsafe { Library::new(file) }.map_err(|e| format!("NDI est installé mais ne se charge pas ({e})"))?;
        let call = Functions::of(&library).map_err(|name| format!("la version de NDI installée est trop ancienne (« {name} » manque)"))?;
        // SAFETY: no argument; may be called several times.
        if !unsafe { (call.initialize)() } {
            return Err("NDI ne marche pas sur ce processeur".to_owned());
        }
        Ok(Self(Arc::new(Runtime { call, _library: library })))
    }
}

/// Softlight as a source of the network named `name`.
pub fn outlet(ndi: &Ndi, name: &str) -> Result<Box<dyn Outlet>, String> {
    let sender = Sender::new(ndi, name).ok_or("NDI refuse ce nom : une autre source de cet ordinateur l'a peut-être déjà")?;
    Ok(Box::new(sender))
}

/// What reads the source of the network of that name.
pub fn inlet(ndi: &Ndi, source: &str) -> Result<Box<dyn Inlet>, String> {
    let receiver = Receiver::new(ndi, source).ok_or("NDI refuse de lire cette source")?;
    Ok(Box::new(receiver))
}

/// The text of a C string, whatever is in it; empty for none.
///
/// # Safety
/// `text` is null, or a string ended by a zero that lives during the call.
unsafe fn text_of(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: not null, and the caller's promise.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

/// A name as C takes it: cut at a zero, which no name holds.
fn c_name(name: &str) -> CString {
    CString::new(name.split('\0').next().unwrap_or_default()).unwrap_or_default()
}

fn milliseconds(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

/// Looks for the sources of the network while it lives.
pub struct Finder {
    ndi: Ndi,
    instance: NonNull<c_void>,
}

impl Finder {
    pub fn new(ndi: &Ndi) -> Option<Self> {
        let wish = FindCreate { show_local: true, groups: null(), extra_ips: null() };
        // SAFETY: `wish` lives during the call; null texts mean « usual ».
        let instance = NonNull::new(unsafe { (ndi.0.call.find_create)(&raw const wish) })?;
        Some(Self { ndi: ndi.clone(), instance })
    }

    /// Waits for the list to change, `time` at most; whether it did.
    pub fn wait(&self, time: Duration) -> bool {
        // SAFETY: the instance lives as long as `self`.
        unsafe { (self.ndi.0.call.find_wait)(self.instance.as_ptr(), milliseconds(time)) }
    }

    /// The names of the sources there are now.
    pub fn names(&self) -> Vec<String> {
        let mut count = 0;
        // SAFETY: the instance lives; `count` is written during the call.
        let first = unsafe { (self.ndi.0.call.find_sources)(self.instance.as_ptr(), &raw mut count) };
        if first.is_null() {
            return Vec::new();
        }
        let count = usize::try_from(count.min(MAX_SOURCES)).unwrap_or(0);
        // SAFETY: the runtime gives `count` sources at least, which live
        // until the next call on this instance: they are copied before.
        let sources = unsafe { std::slice::from_raw_parts(first, count) };
        // SAFETY: each name is null or a C string that lives as long.
        sources.iter().map(|source| unsafe { text_of(source.name) }).filter(|name| !name.is_empty()).collect()
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        // SAFETY: made by `find_create`, destroyed once.
        unsafe { (self.ndi.0.call.find_destroy)(self.instance.as_ptr()) }
    }
}

/// Reads one source, found by its name and found again when it comes back.
struct Receiver {
    ndi: Ndi,
    instance: NonNull<c_void>,
}

impl Receiver {
    fn new(ndi: &Ndi, source: &str) -> Option<Self> {
        let (source, own) = (c_name(source), c_name("softlight"));
        let wish = RecvCreate {
            // No address: the runtime looks for the name by itself.
            source: Source { name: source.as_ptr(), address: null() },
            color: COLOR_RGBX_RGBA,
            bandwidth: BANDWIDTH_HIGHEST,
            fields: false,
            name: own.as_ptr(),
        };
        // SAFETY: `wish` and its texts live during the call, which copies
        // them.
        let instance = NonNull::new(unsafe { (ndi.0.call.recv_create)(&raw const wish) })?;
        Some(Self { ndi: ndi.clone(), instance })
    }

}

impl Inlet for Receiver {
    fn connected(&self) -> bool {
        // SAFETY: the instance lives as long as `self`.
        unsafe { (self.ndi.0.call.recv_connections)(self.instance.as_ptr()) > 0 }
    }

    fn next(&mut self, time: Duration, take: &mut dyn FnMut(&Received<'_>)) -> Heard {
        let mut video = Video::NONE;
        let none = std::ptr::null_mut();
        // SAFETY: the instance lives; `video` is written during the call;
        // null means that sound and texts are not wanted.
        let kind = unsafe { (self.ndi.0.call.recv_capture)(self.instance.as_ptr(), &raw mut video, none, none, milliseconds(time)) };
        match kind {
            FRAME_VIDEO => {}
            FRAME_ERROR => return Heard::Broken,
            // Nothing, or news of the source (its settings changed).
            _ => return Heard::Nothing,
        }
        // Given back whatever happens, a panic of `take` included.
        let video = Lent { receiver: self, video };
        match video.checked() {
            Ok(picture) => {
                take(&picture);
                Heard::Picture
            }
            Err(why) => Heard::Refused(why),
        }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        // SAFETY: made by `recv_create`, destroyed once; nothing it lent is
        // still held (`Lent` borrows the receiver).
        unsafe { (self.ndi.0.call.recv_destroy)(self.instance.as_ptr()) }
    }
}

/// A picture that belongs to the runtime, given back when dropped.
struct Lent<'a> {
    receiver: &'a Receiver,
    video: Video,
}

impl Lent<'_> {
    /// The picture, once its size and its lines make sense.
    fn checked(&self) -> Result<Received<'_>, String> {
        let video = &self.video;
        let opaque = match video.four_cc {
            code if code == four(*b"RGBX") => true,
            code if code == four(*b"RGBA") => false,
            _ => return Err("l'image reçue a un format que softlight ne lit pas".to_owned()),
        };
        let size = size_of(video.width, video.height);
        // A line length under zero makes no sense: refused by `layout`.
        let (stride, bytes) = layout(size, usize::try_from(video.stride).unwrap_or(usize::MAX))?;
        if video.data.is_null() {
            return Err("l'image reçue est vide".to_owned());
        }
        // SAFETY: not null, and the runtime gives lines of `stride` bytes,
        // the last one up to its last pixel at least (`layout`); they live
        // until the picture is given back, when `self` is dropped.
        let data = unsafe { std::slice::from_raw_parts(video.data, bytes) };
        Ok(Received { size, stride, order: Order::Rgbx, data, opaque, from_below: false })
    }
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        // SAFETY: this very picture came from this instance's capture, and
        // is given back once.
        unsafe { (self.receiver.ndi.0.call.recv_free_video)(self.receiver.instance.as_ptr(), &raw const self.video) }
    }
}

/// Two numbers of C as a picture's size; what is under zero makes no sense.
fn size_of(width: c_int, height: c_int) -> (u32, u32) {
    (u32::try_from(width).unwrap_or(0), u32::try_from(height).unwrap_or(0))
}

/// Softlight as a source of the network.
struct Sender {
    ndi: Ndi,
    instance: NonNull<c_void>,
}

impl Sender {
    /// A source named `name`; `None` when the runtime refuses (another one
    /// of this computer has that name, for instance).
    fn new(ndi: &Ndi, name: &str) -> Option<Self> {
        let name = c_name(name);
        // softlight keeps its own pace: a call must not wait for NDI's.
        let wish = SendCreate { name: name.as_ptr(), groups: null(), clock_video: false, clock_audio: false };
        // SAFETY: `wish` and its text live during the call, which copies them.
        let instance = NonNull::new(unsafe { (ndi.0.call.send_create)(&raw const wish) })?;
        Some(Self { ndi: ndi.clone(), instance })
    }

}

impl Outlet for Sender {
    fn send(&mut self, picture: &Sent<'_>) -> bool {
        let (Ok(width), Ok(height), Ok(stride)) = (c_int::try_from(picture.size.0), c_int::try_from(picture.size.1), c_int::try_from(picture.stride)) else { return false };
        // The whole last line too: how much of it the runtime reads is not
        // written anywhere.
        if !picture.is_whole() {
            return false;
        }
        let four_cc = match picture.order {
            Order::Rgbx => four(*b"RGBX"),
            Order::Bgrx => four(*b"BGRX"),
        };
        let video = Video { width, height, stride, four_cc, data: picture.data.as_ptr().cast_mut(), ..Video::NONE };
        // SAFETY: the instance lives; the picture has all its lines (just
        // checked), is only read, and this call is the one that does not
        // return before it is done with it.
        unsafe { (self.ndi.0.call.send_video)(self.instance.as_ptr(), &raw const video) };
        true
    }

    fn watchers(&self) -> Option<usize> {
        // SAFETY: the instance lives; 0: without waiting.
        Some(usize::try_from(unsafe { (self.ndi.0.call.send_connections)(self.instance.as_ptr(), 0) }).unwrap_or(0))
    }

    /// With the computer's name.
    fn full_name(&self) -> String {
        // SAFETY: the instance lives.
        let source = unsafe { (self.ndi.0.call.send_source)(self.instance.as_ptr()) };
        if source.is_null() {
            return String::new();
        }
        // SAFETY: not null: a source that lives as long as the instance,
        // whose name is null or a C string.
        unsafe { text_of((*source).name) }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        // SAFETY: made by `send_create`, destroyed once.
        unsafe { (self.ndi.0.call.send_destroy)(self.instance.as_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_is_looked_for_where_its_installer_says_and_never_by_name_alone() {
        let whole = if cfg!(windows) { "C:\\NDI" } else { "/opt/ndi" };
        let found = places(|name| (name == "NDI_RUNTIME_DIR_V6").then(|| whole.into()));
        assert_eq!(found[0], Path::new(whole).join(FILES[0]));
        assert!(found.iter().all(|path| path.is_absolute()));
        let relative = places(|_| Some("ici".into()));
        assert!(relative.iter().all(|path| path.is_absolute()), "a folder next to softlight does not count");
    }

    #[test]
    fn a_name_with_a_zero_is_cut_there() {
        assert_eq!(c_name("PC (a\0b)").as_bytes(), b"PC (a");
    }

    #[test]
    fn a_file_that_is_no_runtime_is_refused_with_words() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILES[0]);
        std::fs::write(&file, b"rien").unwrap();
        assert!(Ndi::load(&file).unwrap_err().contains("ne se charge pas"));
    }
}
