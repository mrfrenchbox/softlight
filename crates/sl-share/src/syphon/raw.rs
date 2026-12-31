//! The Syphon framework as softlight calls it: loaded, then the few
//! messages used, each behind a type that cannot misuse it (`Server`,
//! `Client`). Only the classes every Syphon source is made of are used
//! (`SyphonServerBase`, `SyphonClientBase`), with the messages its headers
//! give to those who build on them (`SyphonSubclassing.h`): they hand over
//! the shared memory itself, without the graphics card.
//!
//! Every call that makes passing Objective-C objects does so in a pool of
//! its own: these threads have no loop to empty one.

#![allow(unsafe_code)]

use std::ffi::CStr;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::OnceLock;

use libloading::Library;
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::msg_send;
use objc2_core_foundation::CFRetained;
use objc2_foundation::{NSArray, NSDictionary, NSString};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};

use crate::port::{Order, Received, Sent, layout};

/// The binary inside the framework.
const FILE: &str = "Syphon.framework/Syphon";
/// The pixels every Syphon picture has: `BGRA`.
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// The keys of what a source says of itself (`SyphonServerDirectory.h`).
const NAME_KEY: &str = "SyphonServerDescriptionNameKey";
const PROGRAM_KEY: &str = "SyphonServerDescriptionAppNameKey";

/// The framework, loaded until softlight ends.
#[derive(Clone, Copy)]
pub struct Syphon {
    server: &'static AnyClass,
    client: &'static AnyClass,
    directory: &'static AnyClass,
}

/// Where the framework may be: in softlight's application, else where a Mac
/// keeps the frameworks its user installed.
fn places() -> impl Iterator<Item = PathBuf> {
    let own = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.join("Frameworks")));
    own.into_iter().chain([PathBuf::from("/Library/Frameworks")]).map(|folder| folder.join(FILE))
}

impl Syphon {
    /// The framework, loaded the first time; else why not, in French.
    pub fn here() -> Result<Self, String> {
        static FOUND: OnceLock<Syphon> = OnceLock::new();
        if let Some(found) = FOUND.get() {
            return Ok(*found);
        }
        let file = places().find(|file| file.is_file()).ok_or("Syphon manque dans cette copie de softlight")?;
        // SAFETY: loading runs its start-up code: Syphon's own, shipped with
        // softlight or installed by the user, at a whole path.
        let library = unsafe { Library::new(&file) }.map_err(|e| format!("Syphon ne se charge pas ({e})"))?;
        // Never let go: the system keeps its classes.
        std::mem::forget(library);
        let class = |name: &CStr| AnyClass::get(name).ok_or("cette version de Syphon ne convient pas");
        let found = Self { server: class(c"SyphonServerBase")?, client: class(c"SyphonClientBase")?, directory: class(c"SyphonServerDirectory")? };
        Ok(*FOUND.get_or_init(|| found))
    }

    /// The sources announced so far. The first call has them announced, a
    /// moment later.
    pub fn servers(self) -> Vec<Described> {
        autoreleasepool(|_| {
            // SAFETY: a class message without argument, whose answer lives
            // as long as the program (`SyphonServerDirectory.h`).
            let directory: Option<Retained<AnyObject>> = unsafe { msg_send![self.directory, sharedDirectory] };
            let Some(directory) = directory else { return Vec::new() };
            // SAFETY: « servers »: an array of dictionaries, locked by the
            // framework: may be called from any thread.
            let servers: Option<Retained<NSArray<NSDictionary<NSString, AnyObject>>>> = unsafe { msg_send![&directory, servers] };
            servers.map(|list| list.to_vec().into_iter().map(Described).collect()).unwrap_or_default()
        })
    }
}

/// What a source says of itself.
pub struct Described(Retained<NSDictionary<NSString, AnyObject>>);

impl Described {
    /// Its name as other programs show it: its program's, then its own.
    pub fn name(&self) -> String {
        let text = |key: &str| {
            let value = self.0.objectForKey(&NSString::from_str(key));
            value.and_then(|value| value.downcast::<NSString>().ok()).map(|text| text.to_string()).unwrap_or_default()
        };
        autoreleasepool(|_| match (text(PROGRAM_KEY), text(NAME_KEY)) {
            (program, name) if name.is_empty() => program,
            (program, name) if program.is_empty() => name,
            (program, name) => format!("{program} - {name}"),
        })
    }
}

/// A picture both programs see, while this one reads or writes it.
struct Locked<'a> {
    surface: &'a IOSurfaceRef,
    how: IOSurfaceLockOptions,
}

impl<'a> Locked<'a> {
    fn new(surface: &'a IOSurfaceRef, how: IOSurfaceLockOptions) -> Option<Self> {
        // SAFETY: the surface lives; no counter is asked for. Undone once,
        // the same way, by `drop`.
        (unsafe { surface.lock(how, std::ptr::null_mut()) } == 0).then_some(Self { surface, how })
    }

    /// Its size, the bytes of a line, and those of the whole up to its last
    /// pixel; refused when they make no sense.
    fn layout(&self) -> Result<((u32, u32), usize, usize), String> {
        if self.surface.pixel_format() != BGRA || self.surface.bytes_per_element() != 4 {
            return Err("l'autre logiciel envoie un format que softlight ne lit pas".to_owned());
        }
        let side = |side: usize| u32::try_from(side).unwrap_or(0);
        let size = (side(self.surface.width()), side(self.surface.height()));
        let (stride, bytes) = layout(size, self.surface.bytes_per_row())?;
        if bytes > self.surface.alloc_size() {
            return Err("l'image reçue est incomplète".to_owned());
        }
        Ok((size, stride, bytes))
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: locked by `new` with the same options.
        let _ = unsafe { self.surface.unlock(self.how, std::ptr::null_mut()) };
    }
}

/// Softlight as a Syphon source.
pub struct Server(Retained<AnyObject>);

impl Server {
    pub fn new(syphon: &Syphon, name: &str) -> Option<Self> {
        autoreleasepool(|_| {
            // SAFETY: `alloc`, then the class's own initialiser with its two
            // arguments: a text and no options (`SyphonServerBase.h`).
            let server: Option<Retained<AnyObject>> = unsafe {
                let server: Allocated<AnyObject> = msg_send![syphon.server, alloc];
                msg_send![server, initWithName: &*NSString::from_str(name), options: None::<&NSDictionary<NSString, AnyObject>>]
            };
            server.map(Self)
        })
    }

    pub fn described(&self) -> Described {
        // SAFETY: no argument; always a dictionary.
        Described(autoreleasepool(|_| unsafe { msg_send![&self.0, serverDescription] }))
    }

    pub fn has_clients(&self) -> bool {
        // SAFETY: no argument; from any thread.
        unsafe { msg_send![&self.0, hasClients] }
    }

    /// Shows a whole picture to those who read it.
    pub fn publish(&self, picture: &Sent<'_>) -> bool {
        autoreleasepool(|_| {
            let (width, height) = (picture.size.0 as usize, picture.size.1 as usize);
            // SAFETY: two sizes and no options; the answer is null, or a
            // surface this call hands over to its caller.
            let surface = unsafe {
                let given: *mut IOSurfaceRef = msg_send![&self.0, newSurfaceForWidth: width, height: height, options: None::<&NSDictionary<NSString, AnyObject>>];
                NonNull::new(given).map(|given| CFRetained::from_raw(given))
            };
            let written = surface.is_some_and(|surface| write(&surface, picture));
            if written {
                // SAFETY: no argument; once the surface is written.
                let () = unsafe { msg_send![&self.0, publish] };
            }
            written
        })
    }
}

/// Writes a picture into a surface of its size, the lowest line first and
/// every pixel opaque.
fn write(surface: &IOSurfaceRef, picture: &Sent<'_>) -> bool {
    let Some(locked) = Locked::new(surface, IOSurfaceLockOptions::empty()) else { return false };
    let Ok((size, stride, bytes)) = locked.layout() else { return false };
    if size != picture.size {
        return false;
    }
    // SAFETY: locked for writing, `bytes` long at least (`layout`); no other
    // reference to it in this program.
    let to = unsafe { std::slice::from_raw_parts_mut(surface.base_address().as_ptr().cast::<u8>(), bytes) };
    for (row, line) in to.chunks_mut(stride).zip(picture.lines().rev()) {
        for (to, &[a, b, c, _]) in row.as_chunks_mut::<4>().0.iter_mut().zip(line.as_chunks::<4>().0) {
            *to = match picture.order {
                Order::Bgrx => [a, b, c, u8::MAX],
                Order::Rgbx => [c, b, a, u8::MAX],
            };
        }
    }
    true
}

impl Drop for Server {
    fn drop(&mut self) {
        // SAFETY: no argument; tells the others that the source is gone.
        autoreleasepool(|_| unsafe { msg_send![&self.0, stop] })
    }
}

/// Reads one source.
pub struct Client(Retained<AnyObject>);

impl Client {
    pub fn new(syphon: &Syphon, server: &Described) -> Option<Self> {
        autoreleasepool(|_| {
            // SAFETY: `alloc`, then the class's own initialiser: what the
            // directory gave, no options, and no block to call back
            // (`SyphonClientBase.h`).
            let client: Option<Retained<AnyObject>> = unsafe {
                let client: Allocated<AnyObject> = msg_send![syphon.client, alloc];
                msg_send![client, initWithServerDescription: &*server.0, options: None::<&NSDictionary<NSString, AnyObject>>, newFrameHandler: std::ptr::null::<AnyObject>()]
            };
            client.map(Self)
        })
    }

    /// Whether its source is still there.
    pub fn is_valid(&self) -> bool {
        // SAFETY: no argument; from any thread.
        unsafe { msg_send![&self.0, isValid] }
    }

    pub fn has_new_frame(&self) -> bool {
        // SAFETY: no argument; from any thread.
        unsafe { msg_send![&self.0, hasNewFrame] }
    }

    /// Gives the picture there is now to `take`; `None`: there is none yet.
    pub fn give(&self, take: &mut dyn FnMut(&Received<'_>)) -> Option<Result<(), String>> {
        autoreleasepool(|_| {
            // SAFETY: no argument; the answer is null, or a surface this call
            // hands over to its caller.
            let surface = unsafe {
                let given: *mut IOSurfaceRef = msg_send![&self.0, newSurface];
                NonNull::new(given).map(|given| CFRetained::from_raw(given))
            }?;
            let locked = Locked::new(&surface, IOSurfaceLockOptions::ReadOnly)?;
            Some(locked.layout().map(|(size, stride, bytes)| {
                // SAFETY: locked for reading, `bytes` long at least
                // (`layout`). The other program may write meanwhile: two
                // pictures would mix, as in every program that uses Syphon.
                let data = unsafe { std::slice::from_raw_parts(surface.base_address().as_ptr().cast::<u8>().cast_const(), bytes) };
                take(&Received { size, stride, order: Order::Bgrx, data, opaque: false, from_below: true });
            }))
        })
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: no argument; after it the client is only let go.
        autoreleasepool(|_| unsafe { msg_send![&self.0, stop] })
    }
}
