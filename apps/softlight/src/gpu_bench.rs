//! The graphics card for the tests that need a real one, without any
//! window: one device for the whole test program, opened as the program
//! opens it (`gpu_choice::device_descriptor`), lent to one test at a time.
//! Several devices opened together on one card, by several test programs,
//! can make a driver stop answering.
//!
//! For the same reason every wait here is bounded: opening the card, the
//! card being lent by the test before, the card finishing its work. A card
//! that does not answer fails the test with a message instead of holding
//! it for ever.
//!
//! A test that cannot run (`skip`) says why on the error stream
//! (`cargo test -- --nocapture` shows it) and passes without checking
//! anything. With `SOFTLIGHT_REQUIRE_GPU=1` it fails instead: the way to
//! be sure these tests really ran.
//!
//! Test only. Used by `layers` (`gpu_tests`, `sample_tests`,
//! `video_tests`), `output_view::gpu_tests`, `blend_draw::tests`,
//! `output_delay::tests` and `off_screen`.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError, mpsc};
use std::time::{Duration, Instant};

use eframe::egui_wgpu::{RenderState, Renderer, RendererOptions, SurfaceConfig};
use eframe::wgpu;
use egui::mutex::RwLock;

use crate::gpu_choice;
use crate::gpu_programs::FORMAT;

/// Longest wait for the card to open, or to finish its work.
const PATIENCE: Duration = Duration::from_secs(20);
/// Longest wait for the tests before to give the card back.
const TURN: Duration = Duration::from_secs(240);
/// The environment variable that makes a test that cannot run fail.
pub const REQUIRE: &str = "SOFTLIGHT_REQUIRE_GPU";

/// A graphics card reached without a window.
#[derive(Debug)]
pub struct Card {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    /// The card's device.
    pub device: wgpu::Device,
    /// Its queue.
    pub queue: wgpu::Queue,
}

/// The card, lent to one test.
pub type Lent = MutexGuard<'static, Card>;

/// Opened once; `None` when there is none, or it does not answer.
static CARD: OnceLock<Option<Mutex<Card>>> = OnceLock::new();

/// Whether `value`, what `REQUIRE` holds, asks for these tests: anything
/// but nothing, an empty text or `0`.
fn asks_for_tests(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|value| !value.is_empty() && value != "0")
}

/// A test of `who` cannot run, for the reason `why` (a few French words).
pub fn skip(who: &str, why: &str) {
    let required = asks_for_tests(std::env::var_os(REQUIRE).as_deref());
    assert!(!required, "{who} : {why}, alors que {REQUIRE} demande ces tests");
    eprintln!("{who} : {why}, test sauté");
}

/// The card, for one test of `who` at a time; `None` (`skip`) without one.
pub fn card(who: &str) -> Option<Lent> {
    let Some(card) = CARD.get_or_init(open) else {
        skip(who, "pas de carte graphique, ou elle ne répond pas");
        return None;
    };
    let asked = Instant::now();
    loop {
        match card.try_lock() {
            Ok(card) => return Some(card),
            // A test that failed while it held the card leaves it usable.
            Err(TryLockError::Poisoned(left)) => return Some(left.into_inner()),
            Err(TryLockError::WouldBlock) => {
                assert!(asked.elapsed() < TURN, "{who} : la carte graphique n'a pas été rendue par le test d'avant");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

/// Opens the card on another thread, which may be left behind.
fn open() -> Option<Mutex<Card>> {
    let (opened, card) = mpsc::channel();
    std::thread::spawn(move || {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok();
        let card = adapter.and_then(|adapter| {
            let (device, queue) = pollster::block_on(adapter.request_device(&gpu_choice::device_descriptor(&adapter))).ok()?;
            eprintln!("carte graphique des tests : {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
            Some(Card { instance, adapter, device, queue })
        });
        // Nobody waits any more: too late.
        let _ = opened.send(card);
    });
    card.recv_timeout(PATIENCE).ok().flatten().map(Mutex::new)
}

impl Card {
    /// What eframe gives `Layers::update`, on this card, with a renderer
    /// of its own.
    pub fn render_state(&self) -> RenderState {
        RenderState {
            adapter: self.adapter.clone(),
            available_adapters: Vec::new(),
            instance: self.instance.clone(),
            device: self.device.clone(),
            queue: self.queue.clone(),
            target_format: FORMAT,
            renderer: Arc::new(RwLock::new(Renderer::new(&self.device, FORMAT, RendererOptions::default()))),
            surface_config: SurfaceConfig::LOW_LATENCY,
        }
    }

    /// The pixels of an RGBA texture, top row first, once the card has
    /// finished everything.
    pub fn read_back(&self, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
        let (w, h) = (texture.width(), texture.height());
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) };
        let extent = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, extent);
        self.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |result| assert!(result.is_ok()));
        finished(&self.device);
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        let width = w as usize * 4;
        bytes.chunks_exact(row as usize).flat_map(|line| line[..width].as_chunks::<4>().0).copied().collect()
    }
}

/// Waits until the card has finished what it was given.
pub fn finished(device: &wgpu::Device) {
    let answered = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(PATIENCE) });
    assert!(answered.is_ok(), "la carte graphique n'a pas répondu à temps : {answered:?}");
}

#[test]
fn the_variable_that_requires_these_tests_is_read_plainly() {
    use std::ffi::OsStr;
    assert!(asks_for_tests(Some(OsStr::new("1"))));
    assert!(asks_for_tests(Some(OsStr::new("oui"))));
    assert!(!asks_for_tests(None), "not set: a test that cannot run passes quietly");
    assert!(!asks_for_tests(Some(OsStr::new(""))));
    assert!(!asks_for_tests(Some(OsStr::new("0"))));
}

#[test]
fn what_is_drawn_is_read_back_as_it_is() {
    let Some(card) = card("gpu_bench") else { return };
    // A width whose rows are no multiple of what a copy wants.
    let target = crate::gpu_programs::Target::new(&card.device, "test", (3, 2));
    let pixels: Vec<u8> = (0..24).collect();
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(12), rows_per_image: Some(2) };
    let extent = wgpu::Extent3d { width: 3, height: 2, depth_or_array_layers: 1 };
    card.queue.write_texture(target.texture.as_image_copy(), &pixels, layout, extent);
    assert_eq!(card.read_back(&target.texture).concat(), pixels);
}
