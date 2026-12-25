//! Pictures of the panels, drawn on the graphics card without any window:
//! to look at a panel nobody has on the screen. A test calls `picture`,
//! which writes `<name>.png` in the folder `SOFTLIGHT_IMAGES` names, and
//! does nothing without it:
//!
//! `SOFTLIGHT_IMAGES=/tmp/images cargo test -p softlight images_of`
//!
//! Only for tests.

use std::path::PathBuf;

use egui::{Pos2, Rect, Vec2};

use crate::gpu_bench;
use crate::theme;

/// Pixels per point of the pictures.
const SHARP: f32 = 2.0;
/// Frames drawn before the picture: sizes settle, menus open.
const FRAMES: usize = 4;

/// Draws `ui` in a panel of `size` points, `events` coming one frame after
/// the other, and writes what the last frame shows.
pub fn picture(name: &str, size: Vec2, events: &[Vec<egui::Event>], mut draw: impl FnMut(&mut egui::Ui)) {
    let Some(folder) = std::env::var_os("SOFTLIGHT_IMAGES").map(PathBuf::from) else { return };
    let Some(card) = gpu_bench::card("off_screen") else { return };
    let rs = card.render_state();
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::blend_draw::install(&ctx, &rs);
    let mut shown = None;
    // As many frames after the events: a menu opens, then finds its size.
    for frame in 0..2 * FRAMES + events.len() {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(frame as f64 * 0.5),
            events: frame.checked_sub(FRAMES).and_then(|i| events.get(i)).cloned().unwrap_or_default(),
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(SHARP);
        let mut output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG_PANEL).inner_margin(10.0)).show(ui, &mut draw);
        });
        let mut renderer = rs.renderer.write();
        for (id, deltas) in &output.textures_delta.set {
            deltas.iter().for_each(|delta| renderer.update_texture(&rs.device, &rs.queue, *id, delta));
        }
        output.textures_delta.clear();
        shown = Some(output);
    }
    let Some(output) = shown else { return };
    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
    let pixels = (size * SHARP).ceil();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a picture's size
    let (width, height) = (pixels.x as u32, pixels.y as u32);
    let screen = eframe::egui_wgpu::ScreenDescriptor { size_in_pixels: [width, height], pixels_per_point: output.pixels_per_point };
    let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("panel picture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut renderer = rs.renderer.write();
    let before = renderer.update_buffers(&rs.device, &rs.queue, &mut encoder, &jobs, &screen);
    {
        let attachment = wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } };
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("panel picture"), color_attachments: &[Some(attachment)], ..Default::default() });
        renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
    }
    drop(renderer);
    rs.queue.submit(before.into_iter().chain([encoder.finish()]));
    let read = card.read_back(&texture).concat();
    std::fs::create_dir_all(&folder).unwrap();
    image::save_buffer(folder.join(format!("{name}.png")), &read, width, height, image::ColorType::Rgba8).unwrap();
}
