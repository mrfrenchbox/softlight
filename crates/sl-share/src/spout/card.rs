//! Shared pictures of the graphics card, through Direct3D 11: one to write
//! (`Written`), one of another program to read (`Read`). A device of its
//! own per thread, apart from the one that draws softlight.
//!
//! What another program says of its picture is only a hint: the size, the
//! pixels and the line length used are those the card gives.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HMODULE, S_OK};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Query, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_B8G8R8X8_UNORM, DXGI_FORMAT_B8G8R8X8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1, IDXGIKeyedMutex, IDXGIResource};
use windows::core::Interface;

use super::table::Info;
use crate::port::{Order, Received, layout};

/// How long another program's picture is waited for when it has a lock of
/// its own.
const PATIENCE_MS: u32 = 67;
/// How long the card has to write a picture before the others are told of it
/// all the same.
const WRITTEN_WITHIN: Duration = Duration::from_millis(50);
/// Most graphics cards tried.
const CARDS: u32 = 8;

fn said(e: &windows::core::Error) -> String {
    format!("la carte graphique refuse ({})", e.message().trim_end_matches(['.', ' ', '\r', '\n']))
}

/// A graphics card, as one thread uses it.
struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

impl Card {
    /// On `adapter`, or the computer's first card; `kind` goes with it.
    fn on(adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE) -> windows::core::Result<Self> {
        let (mut device, mut context) = (None, None);
        // SAFETY: both are written during the call; no other pointer is
        // given but the adapter, which lives.
        unsafe { D3D11CreateDevice(adapter, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&raw mut device), None, Some(&raw mut context)) }?;
        match (device, context) {
            (Some(device), Some(context)) => Ok(Self { device, context }),
            _ => Err(windows::core::Error::empty()),
        }
    }

    /// The computer's first card; else Windows' own drawing without one.
    fn first() -> Result<Self, String> {
        Self::on(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| Self::on(None, D3D_DRIVER_TYPE_WARP)).map_err(|e| said(&e))
    }

    /// Every card, the first one first: a shared picture can only be opened
    /// on the card it is on, and a laptop often has two.
    fn all() -> impl Iterator<Item = Self> {
        // SAFETY: no argument.
        let factory: Option<IDXGIFactory1> = unsafe { CreateDXGIFactory1() }.ok();
        (0..CARDS).map_while(move |index| {
            // SAFETY: the factory lives; past the last card it answers with
            // an error.
            unsafe { factory.as_ref()?.EnumAdapters1(index) }.ok()
        }).filter_map(|adapter| Self::on(Some(&adapter.cast().ok()?), D3D_DRIVER_TYPE_UNKNOWN).ok())
    }

    fn texture(&self, wish: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D, String> {
        let mut texture = None;
        // SAFETY: `wish` lives and `texture` is written during the call.
        unsafe { self.device.CreateTexture2D(wish, None, Some(&raw mut texture)) }.map_err(|e| said(&e))?;
        texture.ok_or_else(|| "la carte graphique refuse".to_owned())
    }
}

/// The picture softlight shares, on a card of its own thread.
pub struct Written {
    card: Card,
    texture: ID3D11Texture2D,
    /// Tells when the card has done what it was asked.
    done: ID3D11Query,
    info: Info,
    /// Its bytes with every pixel opaque, kept from one picture to the next.
    opaque: Vec<u8>,
}

impl Written {
    /// A picture of that size, black.
    pub fn new(size: (u32, u32), order: Order) -> Result<Self, String> {
        let card = Card::first()?;
        let (texture, info) = Self::shared(&card, size, order)?;
        let mut done = None;
        // SAFETY: the description lives and `done` is written during the call.
        unsafe { card.device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&raw mut done)) }.map_err(|e| said(&e))?;
        let done = done.ok_or("la carte graphique refuse")?;
        Ok(Self { card, texture, done, info, opaque: Vec::new() })
    }

    pub const fn info(&self) -> Info {
        self.info
    }

    /// Whether it can hold such a picture.
    pub fn fits(&self, size: (u32, u32), order: Order) -> bool {
        self.info.size == size && self.info.format == number(format_of(order))
    }

    /// Becomes a picture of another size; the one before is let go, which
    /// the programs that read it still hold until they see the change.
    pub fn resize(&mut self, size: (u32, u32), order: Order) -> Result<(), String> {
        (self.texture, self.info) = Self::shared(&self.card, size, order)?;
        Ok(())
    }

    fn shared(card: &Card, size: (u32, u32), order: Order) -> Result<(ID3D11Texture2D, Info), String> {
        layout(size, 0)?;
        let format = format_of(order);
        let texture = card.texture(&D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bits((D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0),
            CPUAccessFlags: 0,
            MiscFlags: bits(D3D11_RESOURCE_MISC_SHARED.0),
        })?;
        // SAFETY: a picture of ours, made to be shared.
        let handle = texture.cast::<IDXGIResource>().and_then(|resource| unsafe { resource.GetSharedHandle() }).map_err(|e| said(&e))?;
        // Windows keeps such a number within 32 bits, for programs of both
        // kinds.
        #[allow(clippy::cast_possible_truncation)]
        let handle = handle.0.addr() as u32;
        Ok((texture, Info { handle, size, format: number(format) }))
    }

    /// Writes a picture that `fits`, whole (`Sent::is_whole`); back once the
    /// card has done it: a program that reads it sooner would get the one
    /// before, and nothing would tell it to read again. Called with the
    /// sender's lock held. `false`: the card was started again or taken
    /// away, and this picture with it.
    pub fn write<'a>(&mut self, lines: impl Iterator<Item = &'a [u8]>) -> bool {
        self.opaque.clear();
        // The fourth byte means nothing in what is sent, and other programs
        // see through a picture that has a zero there.
        lines.for_each(|line| self.opaque.extend(line.as_chunks::<4>().0.iter().flat_map(|&[a, b, c, _]| [a, b, c, u8::MAX])));
        let line = self.info.size.0 * 4;
        if self.opaque.len() != line as usize * self.info.size.1 as usize {
            return false;
        }
        // SAFETY: the texture is `size` pixels of four bytes, and `opaque`
        // holds that many lines of `line` bytes; read during the call only.
        unsafe {
            self.card.context.UpdateSubresource(&self.texture, 0, None, self.opaque.as_ptr().cast(), line, 0);
            self.card.context.End(&self.done);
            self.card.context.Flush();
        }
        let until = Instant::now() + WRITTEN_WITHIN;
        // SAFETY: a query of this device, ended just above; it writes one
        // yes or no, whose room is given.
        while !unsafe { is_done(&self.card.context, &self.done) } && Instant::now() < until {
            std::thread::sleep(Duration::from_micros(500));
        }
        // SAFETY: a question to this device, without argument.
        unsafe { self.card.device.GetDeviceRemovedReason() }.is_ok()
    }
}

/// Whether the card has done all it was asked before `query` was ended; true
/// as well when it no longer answers.
///
/// # Safety
/// `query` is an event query of the device `context` is of, ended before.
unsafe fn is_done(context: &ID3D11DeviceContext, query: &ID3D11Query) -> bool {
    let mut done = windows::core::BOOL(0);
    // SAFETY: the caller's promise; `done` has the size given, and is
    // written during the call.
    let answer = unsafe { context.GetData(query, Some((&raw mut done).cast()), 4, 0) };
    answer.is_err() || done.as_bool()
}

/// A picture of another program, opened on the card it is on.
pub struct Read {
    card: Card,
    shared: ID3D11Texture2D,
    /// Its own lock, when it has one.
    keyed: Option<IDXGIKeyedMutex>,
    /// Where it is copied for the processor to read.
    copy: ID3D11Texture2D,
    size: (u32, u32),
    order: Order,
    opaque: bool,
}

impl Read {
    /// Opens the picture `info` speaks of; else why not, in French.
    pub fn open(info: Info) -> Result<Self, String> {
        let mut why = "la carte graphique ne donne pas cette image : l'autre logiciel est peut-être sur une autre carte".to_owned();
        for card in Card::all() {
            match Self::on(card, info) {
                Ok(Some(read)) => return Ok(read),
                Ok(None) => {}
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// `None`: the picture is not on this card.
    fn on(card: Card, info: Info) -> Result<Option<Self>, String> {
        // As the Spout SDK reads it back: the sign goes along.
        let handle = HANDLE(info.handle.cast_signed() as isize as *mut c_void);
        let mut shared: Option<ID3D11Texture2D> = None;
        // SAFETY: a number that names nothing, or something else than a
        // picture, is answered with an error; `shared` is written during the
        // call.
        if unsafe { card.device.OpenSharedResource(handle, &raw mut shared) }.is_err() {
            return Ok(None);
        }
        let Some(shared) = shared else { return Ok(None) };
        let mut about = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `about` is written during the call.
        unsafe { shared.GetDesc(&raw mut about) };
        let size = (about.Width, about.Height);
        layout(size, 0)?;
        let (order, opaque) = pixels_of(about.Format).ok_or("l'autre logiciel envoie un format que softlight ne lit pas : choisis-y « 8 bits »")?;
        let copy = card.texture(&D3D11_TEXTURE2D_DESC { MipLevels: 1, ArraySize: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: bits(D3D11_CPU_ACCESS_READ.0), MiscFlags: 0, ..about })?;
        if about.SampleDesc.Count != 1 || about.MipLevels != 1 || about.ArraySize != 1 {
            return Err("l'autre logiciel envoie une image d'un genre que softlight ne lit pas".to_owned());
        }
        let keyed = (about.MiscFlags & bits(D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0) != 0).then(|| shared.cast()).transpose().map_err(|e| said(&e))?;
        Ok(Some(Self { card, shared, keyed, copy, size, order, opaque }))
    }

    /// Asks the card for a copy of the picture as it is now. Called with the
    /// sender's lock held; quick: the card copies later. `false`: the other
    /// program keeps it.
    pub fn copy(&self) -> bool {
        if let Some(keyed) = &self.keyed {
            // Asked without the crate's own reading of the answer: a lock
            // not had in time is a « success » to it (WAIT_TIMEOUT is no
            // error code), and only `S_OK` means it is held.
            // SAFETY: the lock of the picture itself, alive, through its own
            // table; given back below.
            let held = unsafe { (Interface::vtable(keyed).AcquireSync)(Interface::as_raw(keyed), 0, PATIENCE_MS) };
            if held != S_OK {
                return false;
            }
        }
        // SAFETY: both textures are of this device, of the same size and
        // pixels (`on`).
        unsafe {
            self.card.context.CopyResource(&self.copy, &self.shared);
            self.card.context.Flush();
        }
        if let Some(keyed) = &self.keyed {
            // SAFETY: taken just above, on this thread.
            let _ = unsafe { keyed.ReleaseSync(0) };
        }
        true
    }

    /// Waits for the card to be done with the copy, and gives it to `take`.
    pub fn give(&self, take: &mut dyn FnMut(&Received<'_>)) -> Result<(), String> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a texture made to be read; `mapped` is written during the
        // call.
        unsafe { self.card.context.Map(&self.copy, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped)) }.map_err(|e| said(&e))?;
        // Let go whatever happens, a panic of `take` included.
        let _mapped = Mapped(self);
        let (stride, bytes) = layout(self.size, mapped.RowPitch as usize)?;
        if mapped.pData.is_null() {
            return Err("l'image reçue est vide".to_owned());
        }
        // SAFETY: not null; the card gives lines of `RowPitch` bytes, the
        // last one up to its last pixel at least, until `Unmap`.
        let data = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), bytes) };
        take(&Received { size: self.size, stride, order: self.order, data, opaque: self.opaque, from_below: false });
        Ok(())
    }
}

/// The copy while it is read.
struct Mapped<'a>(&'a Read);

impl Drop for Mapped<'_> {
    fn drop(&mut self) {
        // SAFETY: mapped in `give`, let go once.
        unsafe { self.0.card.context.Unmap(&self.0.copy, 0) };
    }
}

const fn format_of(order: Order) -> DXGI_FORMAT {
    match order {
        Order::Rgbx => DXGI_FORMAT_R8G8B8A8_UNORM,
        Order::Bgrx => DXGI_FORMAT_B8G8R8A8_UNORM,
    }
}

/// The order of a picture's bytes, and whether its fourth one means nothing;
/// `None`: not four bytes of colour a pixel.
const fn pixels_of(format: DXGI_FORMAT) -> Option<(Order, bool)> {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_R8G8B8A8_TYPELESS => Some((Order::Rgbx, false)),
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_TYPELESS => Some((Order::Bgrx, false)),
        DXGI_FORMAT_B8G8R8X8_UNORM | DXGI_FORMAT_B8G8R8X8_UNORM_SRGB => Some((Order::Bgrx, true)),
        _ => None,
    }
}

/// Direct3D's flags, which its description takes without a sign.
const fn bits(flags: i32) -> u32 {
    flags.cast_unsigned()
}

const fn number(format: DXGI_FORMAT) -> u32 {
    format.0.cast_unsigned()
}
