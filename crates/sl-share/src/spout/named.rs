//! What Windows programs share by name: memory (`Memory`), a lock
//! (`Lock`) and a counter (`Counter`), and names in the system's code page.
//! Each closes what it opened when dropped. The names and the way they are
//! used are those of the Spout SDK (`spout`).

#![allow(unsafe_code)]

use std::ffi::CString;

use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar, WideCharToMultiByte};
use windows::Win32::System::Memory::{CreateFileMappingA, FILE_MAP_ALL_ACCESS, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingA, PAGE_READWRITE, UnmapViewOfFile, VirtualQuery};
use windows::Win32::System::Threading::{CreateMutexA, CreateSemaphoreA, ReleaseMutex, ReleaseSemaphore, WaitForSingleObject};
use windows::core::PCSTR;

/// How long a lock is waited for: four pictures, as the Spout SDK does.
const PATIENCE_MS: u32 = 67;

/// `text` as this computer's programs write names; cut to `longest` bytes.
pub fn to_bytes(text: &str, longest: usize) -> Vec<u8> {
    let wide: Vec<u16> = text.encode_utf16().filter(|c| *c != 0).collect();
    if wide.is_empty() {
        return Vec::new();
    }
    // At most two bytes a character in these code pages, four in UTF-8.
    let mut bytes = vec![0; wide.len() * 4];
    // SAFETY: both slices live during the call, which knows their lengths.
    let written = unsafe { WideCharToMultiByte(CP_ACP, 0, &wide, Some(&mut bytes), PCSTR::null(), None) };
    bytes.truncate(usize::try_from(written).unwrap_or(0).min(longest));
    bytes
}

/// What such bytes say.
pub fn to_text(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let mut wide = vec![0; bytes.len()];
    // SAFETY: both slices live during the call, which knows their lengths.
    let written = unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide)) };
    wide.truncate(usize::try_from(written).unwrap_or(0));
    String::from_utf16_lossy(&wide)
}

/// A name with an ending, as C takes it: cut at a zero, which none holds.
fn c_name(name: &[u8], ending: &str) -> CString {
    let bytes: Vec<u8> = name.iter().copied().chain(ending.bytes()).take_while(|b| *b != 0).collect();
    CString::new(bytes).unwrap_or_default()
}

fn pointer(name: &CString) -> PCSTR {
    PCSTR(name.as_ptr().cast())
}

/// A system object of this process, closed when dropped.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: given by the system to `self` alone, closed once. An error
        // would change nothing here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A lock every program that knows its name shares.
pub struct Lock(Handle);

/// The lock while it is held; let go when dropped, on the same thread.
pub struct Held<'a>(&'a Lock);

impl Lock {
    pub fn new(name: &[u8], ending: &str) -> Option<Self> {
        let name = c_name(name, ending);
        // SAFETY: the name lives during the call.
        unsafe { CreateMutexA(None, false, pointer(&name)) }.ok().map(|h| Self(Handle(h)))
    }

    /// Waits for it a little; `None`: another program keeps it.
    pub fn hold(&self) -> Option<Held<'_>> {
        // SAFETY: the handle lives as long as `self`.
        let answer = unsafe { WaitForSingleObject(self.0.0, PATIENCE_MS) };
        // Abandoned: the program that held it is gone, it is ours all the
        // same.
        (answer == WAIT_OBJECT_0 || answer == WAIT_ABANDONED).then_some(Held(self))
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        // SAFETY: held by this thread: `Held` cannot leave it (`Handle` has
        // a raw pointer), and is dropped once.
        let _ = unsafe { ReleaseMutex(self.0.0.0) };
    }
}

/// Memory every program that knows its name shares, read and written whole
/// under its own lock. It lives as long as one program has it open.
pub struct Memory {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    size: usize,
    lock: Lock,
    _map: Handle,
}

impl Memory {
    /// Opens it, or makes it, all zeros, of `size` bytes.
    pub fn new(name: &[u8], size: usize) -> Option<Self> {
        let wanted = c_name(name, "");
        // SAFETY: the name lives during the call; no file: the system's own
        // memory.
        let map = unsafe { CreateFileMappingA(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, u32::try_from(size).ok()?, pointer(&wanted)) };
        Self::seen(name, Handle(map.ok()?))
    }

    /// Opens it, if some program has made it.
    pub fn open(name: &[u8]) -> Option<Self> {
        let wanted = c_name(name, "");
        // SAFETY: the name lives during the call.
        let map = unsafe { OpenFileMappingA(FILE_MAP_ALL_ACCESS.0, false, pointer(&wanted)) };
        Self::seen(name, Handle(map.ok()?))
    }

    fn seen(name: &[u8], map: Handle) -> Option<Self> {
        let lock = Lock::new(name, "_mutex")?;
        // SAFETY: the map was just opened with these rights; 0: all of it.
        let view = unsafe { MapViewOfFile(map.0, FILE_MAP_ALL_ACCESS, 0, 0, 0) };
        if view.Value.is_null() {
            return None;
        }
        // From here on the view is let go by `drop`.
        let mut memory = Self { view, size: 0, lock, _map: map };
        let mut about = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `about` is written during the call, which knows its size.
        let known = unsafe { VirtualQuery(Some(memory.view.Value), &raw mut about, size_of::<MEMORY_BASIC_INFORMATION>()) };
        if known == 0 {
            return None;
        }
        // Whoever made it chose its size, rounded up to whole pages.
        memory.size = about.RegionSize;
        Some(memory)
    }

    /// Its bytes, `most` at most; `None`: another program keeps it.
    pub fn read(&self, most: usize) -> Option<Vec<u8>> {
        let _held = self.lock.hold()?;
        Some(self.copied(most))
    }

    /// Changes its first bytes, `most` at most, with no other program in
    /// between: `change` gives the new ones, or `None` to leave them.
    /// Whether it could.
    pub fn change(&self, most: usize, change: impl FnOnce(&[u8]) -> Option<Vec<u8>>) -> bool {
        let Some(_held) = self.lock.hold() else { return false };
        let Some(new) = change(&self.copied(most)) else { return true };
        let count = new.len().min(self.size);
        // SAFETY: the view is `size` bytes long, writable, and lives as long
        // as `self`; `new` is our own.
        unsafe { std::ptr::copy_nonoverlapping(new.as_ptr(), self.view.Value.cast(), count) };
        true
    }

    /// Called with the lock held.
    fn copied(&self, most: usize) -> Vec<u8> {
        let mut bytes = vec![0; most.min(self.size)];
        // SAFETY: as in `change`, the other way. A program that ignores the
        // lock could write meanwhile: the bytes would be wrong, and nothing
        // in them is trusted (`table`).
        unsafe { std::ptr::copy_nonoverlapping(self.view.Value.cast_const().cast(), bytes.as_mut_ptr(), bytes.len()) };
        bytes
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: given by `MapViewOfFile`, let go once.
        let _ = unsafe { UnmapViewOfFile(self.view) };
    }
}

/// How many pictures a sender has made: a semaphore whose count only grows.
pub struct Counter(Handle);

impl Counter {
    pub fn new(name: &[u8]) -> Option<Self> {
        let name = c_name(name, "_Count_Semaphore");
        // SAFETY: the name lives during the call. It starts at 1, as the
        // Spout SDK makes it, whoever comes first.
        unsafe { CreateSemaphoreA(None, 1, i32::MAX, pointer(&name)) }.ok().map(|h| Self(Handle(h)))
    }

    /// The count, once `add` was added to it.
    pub fn add(&self, add: i32) -> Option<i32> {
        // SAFETY: the handle lives as long as `self`; 0: without waiting.
        // The one taken is given back just below.
        if unsafe { WaitForSingleObject(self.0.0, 0) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut before = 0;
        // SAFETY: as above; `before` is written during the call.
        unsafe { ReleaseSemaphore(self.0.0, add + 1, Some(&raw mut before)) }.ok()?;
        before.checked_add(add + 1)
    }
}
