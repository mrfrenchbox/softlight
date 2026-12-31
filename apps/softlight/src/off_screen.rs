//! Pictures of the panels, drawn on the graphics card without any window:
//! to look at a panel nobody has on the screen. A test calls `picture`,
//! which writes `<name>.png` in the folder `SOFTLIGHT_IMAGES` names, and
//! does nothing without it; `place_of` says where a text is drawn, to
//! click on it in the picture's events:
//!
//! `SOFTLIGHT_IMAGES=/tmp/images cargo test -p softlight images_of`
//!
//! `drawn` gives the pixels themselves, with the pictures a test made play
//! (`layers::gpu_tests`).
//!
//! Only for tests.

use std::path::PathBuf;

use eframe::egui_wgpu::RenderState;
use egui::{Pos2, Rect, Vec2};

use crate::gpu_bench::{self, Card};
use crate::theme;

/// Pixels per point of the pictures.
const SHARP: f32 = 2.0;
/// Frames drawn before the picture: sizes settle, menus open.
const FRAMES: usize = 4;

/// What a panel shows: its pixels row by row, and how many across and down.
pub struct Drawn {
    pub pixels: Vec<[u8; 4]>,
    pub size: (u32, u32),
}

impl Drawn {
    /// Red, green, blue at `at`, in the panel's points.
    pub fn at(&self, at: Pos2) -> [u8; 3] {
        let place = (at.to_vec2() * SHARP).floor();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a point of the picture
        let index = place.y as usize * self.size.0 as usize + place.x as usize;
        let [r, g, b, _] = self.pixels[index];
        [r, g, b]
    }
}

/// Draws `ui` in a panel of `size` points, `events` coming one frame after
/// the other, and writes what the last frame shows.
pub fn picture(name: &str, size: Vec2, events: &[Vec<egui::Event>], draw: impl FnMut(&mut egui::Ui)) {
    let Some(folder) = std::env::var_os("SOFTLIGHT_IMAGES").map(PathBuf::from) else { return };
    let Some(card) = gpu_bench::card("off_screen") else { return };
    let drawn = drawn(&card, &card.render_state(), size, events, draw);
    std::fs::create_dir_all(&folder).unwrap();
    image::save_buffer(folder.join(format!("{name}.png")), &drawn.pixels.concat(), drawn.size.0, drawn.size.1, image::ColorType::Rgba8).unwrap();
}

/// What the last frame shows of `ui` in a panel of `size` points, `events`
/// coming one frame after the other; on `card`, with the pictures known to
/// the renderer of `rs`.
pub fn drawn(card: &Card, rs: &RenderState, size: Vec2, events: &[Vec<egui::Event>], mut draw: impl FnMut(&mut egui::Ui)) -> Drawn {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::blend_draw::install(&ctx, rs);
    let mut shown = None;
    // As many frames after the events: a menu opens, then finds its size.
    for frame in 0..2 * FRAMES + events.len() {
        let events = frame.checked_sub(FRAMES).and_then(|i| events.get(i)).cloned().unwrap_or_default();
        let mut output = ctx.run_ui(input(size, frame, events), |ui| panel(ui, &mut draw));
        let mut renderer = rs.renderer.write();
        for (id, deltas) in &output.textures_delta.set {
            deltas.iter().for_each(|delta| renderer.update_texture(&rs.device, &rs.queue, *id, delta));
        }
        output.textures_delta.clear();
        shown = Some(output);
    }
    let output = shown.expect("a frame at least");
    let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
    let texture = render(rs, &jobs, size, output.pixels_per_point);
    Drawn { pixels: card.read_back(&texture), size: (texture.width(), texture.height()) }
}

/// Draws `jobs`, a frame of `size` points, into a new picture on the
/// graphics card, which may still be at it when this returns.
pub fn render(rs: &RenderState, jobs: &[egui::ClippedPrimitive], size: Vec2, pixels_per_point: f32) -> wgpu::Texture {
    let pixels = (size * pixels_per_point).ceil();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a picture's size
    let (width, height) = (pixels.x as u32, pixels.y as u32);
    let screen = eframe::egui_wgpu::ScreenDescriptor { size_in_pixels: [width, height], pixels_per_point };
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
    let before = renderer.update_buffers(&rs.device, &rs.queue, &mut encoder, jobs, &screen);
    {
        let attachment = wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } };
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("panel picture"), color_attachments: &[Some(attachment)], ..Default::default() });
        renderer.render(&mut pass.forget_lifetime(), jobs, &screen);
    }
    drop(renderer);
    rs.queue.submit(before.into_iter().chain([encoder.finish()]));
    texture
}

/// Where a text holding `text` is drawn when `draw` fills a panel of
/// `size` points, as `picture` lays it out before its events; without a
/// graphics card. `draw` should be given a copy of what the picture
/// draws: these frames may change it.
pub fn place_of(size: Vec2, text: &str, mut draw: impl FnMut(&mut egui::Ui)) -> Option<Pos2> {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut place = None;
    for frame in 0..FRAMES {
        let mut output = ctx.run_ui(input(size, frame, Vec::new()), |ui| panel(ui, &mut draw));
        output.textures_delta.clear();
        place = places_in(&output, text).first().copied();
    }
    place
}

/// Where the texts holding `text` are drawn in `output`, top to bottom
/// (menus included): for a test to click on them, or to count them.
pub fn places_in(output: &egui::FullOutput, text: &str) -> Vec<Pos2> {
    let mut places: Vec<Pos2> = texts_in(output).into_iter().filter(|(whole, _)| whole.contains(text)).map(|(_, area)| area.center()).collect();
    places.sort_by(|a, b| a.y.total_cmp(&b.y));
    places
}

/// Every text drawn in `output` (an empty field has none) and the room it
/// takes there. A text cut with « … » is given whole.
pub fn texts_in(output: &egui::FullOutput) -> Vec<(String, Rect)> {
    fn find(shape: &egui::Shape, texts: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text().is_empty() => {}
            egui::Shape::Text(t) => texts.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
            egui::Shape::Vec(list) => list.iter().for_each(|s| find(s, texts)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    output.shapes.iter().for_each(|s| find(&s.shape, &mut texts));
    texts
}

/// The events of a click at `at`, one frame after the other: the pointer
/// comes, the button goes down, then up.
pub fn click(at: Pos2) -> Vec<Vec<egui::Event>> {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]]
}

/// The input of a picture's `frame`: its size, its time, its `events`.
fn input(size: Vec2, frame: usize, events: Vec<egui::Event>) -> egui::RawInput {
    let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(frame as f64 * 0.5), events, ..Default::default() };
    input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(SHARP);
    input
}

/// The panel a picture draws in: the inspector's background and margin.
fn panel(ui: &mut egui::Ui, draw: &mut impl FnMut(&mut egui::Ui)) {
    egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG_PANEL).inner_margin(10.0)).show(ui, draw);
}
