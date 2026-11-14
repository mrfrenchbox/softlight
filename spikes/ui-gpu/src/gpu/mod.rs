//! GPU side of the spike: canvas content rendering and LED pixel sampling.

pub mod content;
pub mod sampler;

/// Canvas resolution used for content and sampling.
pub const CANVAS_WIDTH: u32 = 1920;
pub const CANVAS_HEIGHT: u32 = 1080;
/// Format of the canvas texture.
pub const CANVAS_FORMAT: eframe::wgpu::TextureFormat = eframe::wgpu::TextureFormat::Rgba8Unorm;
