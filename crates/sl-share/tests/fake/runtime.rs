//! A made-up NDI runtime, for the tests: the functions softlight calls, with
//! the names and the types of the real one, and sources that never leave the
//! process. Built by `loopback.rs` with `rustc`, as a library of its own,
//! then loaded as the real one is.
//!
//! It hands out padded lines, as the real one may, and counts what was not
//! given back (`fake_lent`).
#![cfg_attr(test, allow(dead_code))]
#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const PAD: usize = 12;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Source {
    name: *const c_char,
    address: *const c_char,
}

#[repr(C)]
pub struct RecvCreate {
    source: Source,
    color: c_int,
    bandwidth: c_int,
    fields: bool,
    name: *const c_char,
}

#[repr(C)]
pub struct SendCreate {
    name: *const c_char,
    groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
pub struct Video {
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

#[derive(Default)]
struct Feed {
    /// The newest picture, RGBX: its number, its size, its pixels.
    picture: Option<(u64, (c_int, c_int), Vec<u8>)>,
    receivers: c_int,
}

type Feeds = BTreeMap<String, Feed>;
static FEEDS: Mutex<Feeds> = Mutex::new(BTreeMap::new());
static CAME: Condvar = Condvar::new();
static NUMBER: AtomicU64 = AtomicU64::new(1);
static LENT: AtomicI32 = AtomicI32::new(0);

struct Finder {
    names: Vec<CString>,
    list: Vec<Source>,
}

struct Receiver {
    name: String,
    seen: u64,
    counted: bool,
}

struct Sender {
    name: Arc<CString>,
    source: Source,
}

fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

#[unsafe(no_mangle)]
pub extern "C" fn fake_lent() -> c_int {
    LENT.load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "C" fn NDIlib_initialize() -> bool {
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn NDIlib_find_create_v2(_: *const c_void) -> *mut Finder {
    Box::into_raw(Box::new(Finder { names: Vec::new(), list: Vec::new() }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_find_destroy(finder: *mut Finder) {
    drop(unsafe { Box::from_raw(finder) });
}

#[unsafe(no_mangle)]
pub extern "C" fn NDIlib_find_wait_for_sources(_: *mut Finder, _: u32) -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_find_get_current_sources(finder: *mut Finder, count: *mut u32) -> *const Source {
    let finder = unsafe { &mut *finder };
    finder.names = FEEDS.lock().unwrap().keys().map(|name| CString::new(name.as_str()).unwrap()).collect();
    finder.list = finder.names.iter().map(|name| Source { name: name.as_ptr(), address: std::ptr::null() }).collect();
    unsafe { *count = finder.list.len() as u32 };
    if finder.list.is_empty() { std::ptr::null() } else { finder.list.as_ptr() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_recv_create_v3(wish: *const RecvCreate) -> *mut Receiver {
    let wish = unsafe { &*wish };
    // The colours asked for, whole pictures, everything in full size.
    if (wish.color, wish.bandwidth, wish.fields) != (2, 100, false) {
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(Receiver { name: text(wish.source.name), seen: 0, counted: false }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_recv_destroy(receiver: *mut Receiver) {
    let receiver = unsafe { Box::from_raw(receiver) };
    if receiver.counted && let Some(feed) = FEEDS.lock().unwrap().get_mut(&receiver.name) {
        feed.receivers -= 1;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_recv_get_no_connections(receiver: *mut Receiver) -> c_int {
    let receiver = unsafe { &*receiver };
    c_int::from(FEEDS.lock().unwrap().contains_key(&receiver.name))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_recv_capture_v2(receiver: *mut Receiver, video: *mut Video, sound: *mut c_void, texts: *mut c_void, wait: u32) -> c_int {
    assert!(sound.is_null() && texts.is_null());
    let receiver = unsafe { &mut *receiver };
    let mut feeds = FEEDS.lock().unwrap();
    match feeds.get_mut(&receiver.name) {
        Some(feed) if !receiver.counted => {
            feed.receivers += 1;
            receiver.counted = true;
        }
        None => receiver.counted = false,
        _ => {}
    }
    let fresh = |feeds: &Feeds, seen: u64| feeds.get(&receiver.name).and_then(|f| f.picture.clone()).filter(|p| p.0 > seen);
    if fresh(&feeds, receiver.seen).is_none() {
        feeds = CAME.wait_timeout(feeds, Duration::from_millis(u64::from(wait))).unwrap().0;
    }
    let Some((number, (width, height), pixels)) = fresh(&feeds, receiver.seen) else { return 0 };
    receiver.seen = number;
    let line = width as usize * 4;
    let mut data = Vec::with_capacity((line + PAD) * height as usize);
    for row in pixels.chunks(line) {
        data.extend_from_slice(row);
        data.extend_from_slice(&[0xEE; PAD]);
    }
    let data = Box::leak(data.into_boxed_slice()).as_mut_ptr();
    LENT.fetch_add(1, Ordering::SeqCst);
    unsafe {
        *video = Video {
            width,
            height,
            four_cc: u32::from_le_bytes(*b"RGBX"),
            rate_n: 60,
            rate_d: 1,
            aspect: 0.0,
            format: 1,
            timecode: 0,
            data,
            stride: (line + PAD) as c_int,
            metadata: std::ptr::null(),
            timestamp: 0,
        };
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_recv_free_video_v2(_: *mut Receiver, video: *const Video) {
    let video = unsafe { &*video };
    let bytes = video.stride as usize * video.height as usize;
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(video.data, bytes)) });
    LENT.fetch_sub(1, Ordering::SeqCst);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_send_create(wish: *const SendCreate) -> *mut Sender {
    let wish = unsafe { &*wish };
    let name = format!("PC-FAUX ({})", text(wish.name));
    let mut feeds = FEEDS.lock().unwrap();
    // The pace is softlight's; two sources cannot share a name.
    if wish.clock_video || wish.clock_audio || feeds.contains_key(&name) {
        return std::ptr::null_mut();
    }
    feeds.insert(name.clone(), Feed::default());
    let name = Arc::new(CString::new(name).unwrap());
    let source = Source { name: name.as_ptr(), address: std::ptr::null() };
    Box::into_raw(Box::new(Sender { name, source }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_send_destroy(sender: *mut Sender) {
    let sender = unsafe { Box::from_raw(sender) };
    // What was sent last still reaches who listens.
    std::thread::sleep(Duration::from_millis(30));
    FEEDS.lock().unwrap().remove(sender.name.to_str().unwrap());
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_send_send_video_v2(sender: *mut Sender, video: *const Video) {
    let (sender, video) = unsafe { (&*sender, &*video) };
    let (stride, line) = (video.stride as usize, video.width as usize * 4);
    let data = unsafe { std::slice::from_raw_parts(video.data, stride * video.height as usize) };
    let swapped = video.four_cc == u32::from_le_bytes(*b"BGRX");
    assert!(swapped || video.four_cc == u32::from_le_bytes(*b"RGBX"));
    let mut pixels: Vec<u8> = data.chunks(stride).flat_map(|row| row[..line].iter().copied()).collect();
    if swapped {
        pixels.chunks_mut(4).for_each(|p| p.swap(0, 2));
    }
    if let Some(feed) = FEEDS.lock().unwrap().get_mut(sender.name.to_str().unwrap()) {
        feed.picture = Some((NUMBER.fetch_add(1, Ordering::SeqCst), (video.width, video.height), pixels));
    }
    CAME.notify_all();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_send_get_no_connections(sender: *mut Sender, _: u32) -> c_int {
    let sender = unsafe { &*sender };
    FEEDS.lock().unwrap().get(sender.name.to_str().unwrap()).map_or(0, |feed| feed.receivers)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn NDIlib_send_get_source_name(sender: *mut Sender) -> *const Source {
    &raw const unsafe { &*sender }.source
}
