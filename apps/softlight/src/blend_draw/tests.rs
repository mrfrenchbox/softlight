//! The fusions: their sums, the plain drawing when the programs are not
//! there, and the two programs on a real graphics card (a background of a
//! known colour, a picture of a known colour laid over it, read back and
//! compared with the sums of the module header, which pixel mapping uses).

use egui::{Pos2, Rect, Vec2};

use super::*;
use crate::gpu_bench;
use crate::theme;

#[test]
fn the_four_fusions_are_found_by_their_place_in_the_list() {
    use crate::state::BLEND_MODES;
    let found: Vec<Blend> = (0..BLEND_MODES.len()).map(|i| Blend::from_index(Some(i))).collect();
    assert_eq!(found, [Blend::Normal, Blend::Add, Blend::Multiply, Blend::Screen]);
    assert_eq!(BLEND_MODES[2], "Produit");
    assert_eq!(BLEND_MODES[3], "Écran");
    assert_eq!(Blend::from_index(None), Blend::Normal);
    assert_eq!(Blend::from_index(Some(9)), Blend::Normal, "an unknown one, from a later version");
}

#[test]
fn each_fusion_mixes_as_its_name_says() {
    let below = [0.2, 0.5, 0.8];
    let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
    // White leaves what is below a product, black hides it.
    assert!(close(Blend::Multiply.over([1.0; 3], below, 1.0), below));
    assert!(close(Blend::Multiply.over([0.0; 3], below, 1.0), [0.0; 3]));
    // Black leaves what is below a screen, white whitens it.
    assert!(close(Blend::Screen.over([0.0; 3], below, 1.0), below));
    assert!(close(Blend::Screen.over([1.0; 3], below, 1.0), [1.0; 3]));
    // Additions stop at full; « Normal » hides, less its transparency.
    assert!(close(Blend::Add.over([0.5; 3], below, 1.0), [0.7, 1.0, 1.0]));
    assert!(close(Blend::Normal.over([1.0; 3], below, 0.25), [0.4, 0.625, 0.85]));
    // At no opacity, nothing changes, whatever the fusion.
    for blend in [Blend::Normal, Blend::Add, Blend::Multiply, Blend::Screen] {
        assert!(close(blend.over([0.3, 0.9, 0.0], below, 0.0), below), "{blend:?}");
    }
}

#[test]
fn only_the_two_programs_take_the_master_themselves() {
    assert!((Blend::Normal.tint_level(0.3) - 0.3).abs() < f32::EPSILON);
    assert!((Blend::Add.tint_level(0.3) - 0.3).abs() < f32::EPSILON);
    assert!((Blend::Multiply.tint_level(0.3) - 1.0).abs() < f32::EPSILON);
    assert!((Blend::Screen.tint_level(0.0) - 1.0).abs() < f32::EPSILON);
}

/// The colour of the one mesh `laying` drew, run in `ctx`; `None` when it
/// was not drawn as a mesh.
fn laid_plain(ctx: &egui::Context, laying: &Laying<'_>, tint: Color32) -> Option<Color32> {
    let mut mesh = Mesh::with_texture(egui::TextureId::User(3));
    mesh.add_rect_with_uv(Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
    let mut full = ctx.run_ui(egui::RawInput::default(), |ui| laying.lay(ui.painter(), mesh.clone()));
    full.textures_delta.clear();
    full.shapes.iter().find_map(|clipped| match &clipped.shape {
        Shape::Mesh(mesh) => mesh.vertices.first().map(|v| v.color),
        _ => None,
    })
}

#[test]
fn without_its_program_a_product_is_drawn_plain_and_still_dimmed_by_the_master() {
    let layers = Layers::default();
    // Tinted as `surface_draw` tints a product: half opaque, the master left out.
    let tint = theme::dim(Color32::WHITE, Blend::Multiply.tint_level(0.25)).gamma_multiply(0.5);
    let ctx = egui::Context::default();
    let drawn = laid_plain(&ctx, &Laying { blend: Blend::Multiply, level: 0.25, layers: &layers }, tint);
    assert_eq!(drawn, Some(Color32::from_rgba_premultiplied(32, 32, 32, 128)), "as « Normal » at a quarter, its opacity kept");
    // In a blackout, nothing of it shows.
    let drawn = laid_plain(&ctx, &Laying { blend: Blend::Screen, level: 0.0, layers: &layers }, tint);
    assert_eq!(drawn.map(|c| [c.r(), c.g(), c.b()]), Some([0; 3]));
    // The programs there, but not the picture (it is not drawn yet): plain too.
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(INSTALLED), true));
    assert!(laid_plain(&ctx, &Laying { blend: Blend::Multiply, level: 1.0, layers: &layers }, tint).is_some());
    // « Normal » and « Addition » are left as they are tinted.
    let drawn = laid_plain(&ctx, &Laying { blend: Blend::Add, level: 0.25, layers: &layers }, tint);
    assert_eq!(drawn, Some(tint));
}

/// Pixels across and down the drawn target: a row of 256 bytes, as a
/// read-back copy wants.
const SIZE: u32 = 64;
/// What is below: the target is cleared to it.
const BELOW: [u8; 3] = [128, 64, 255];
/// The picture laid over it, one colour.
const PICTURE: [u8; 3] = [128, 255, 64];

/// A 4 × 4 picture of one colour, as softlight's pictures are kept.
fn one_colour(device: &wgpu::Device, queue: &wgpu::Queue, [r, g, b]: [u8; 3]) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: crate::gpu_programs::FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(texture.as_image_copy(), &[r, g, b, 255].repeat(16), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16), rows_per_image: Some(4) }, size);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// `PICTURE` laid over `BELOW` by `blend`'s program at the master's `level`
/// and `opacity`, through egui's renderer as a window paints it: the colour
/// the card drew in the middle. `None` without a graphics card.
fn laid_by_the_card(blend: Blend, level: f32, opacity: f32) -> Option<[u8; 3]> {
    let card = gpu_bench::card("blend_draw::tests")?;
    let rs = card.render_state();
    let (device, queue) = (&rs.device, &rs.queue);
    install(&egui::Context::default(), &rs);
    #[allow(clippy::cast_precision_loss)] // a small picture
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(SIZE as f32));
    // Tinted as `surface_draw` tints it.
    let tint = theme::dim(Color32::WHITE, blend.tint_level(level)).gamma_multiply(opacity);
    let mut mesh = Mesh::with_texture(egui::TextureId::User(7));
    mesh.add_rect_with_uv(rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
    let draw = Draw { mesh, picture: one_colour(device, queue, PICTURE), blend, level, ready: Mutex::new(None) };
    let jobs = [egui::ClippedPrimitive { clip_rect: rect, primitive: egui::epaint::Primitive::Callback(egui_wgpu::Callback::new_paint_callback(rect, draw)) }];
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let screen = ScreenDescriptor { size_in_pixels: [SIZE, SIZE], pixels_per_point: 1.0 };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut renderer = rs.renderer.write();
    let prepared = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let [r, g, b] = BELOW.map(|c| f64::from(c) / 255.0);
    let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }), store: wgpu::StoreOp::Store };
    let attachment = wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops };
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(attachment)], ..Default::default() });
    renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
    drop(renderer);
    queue.submit(prepared.into_iter().chain([encoder.finish()]));
    let [r, g, b, _] = card.read_back(&target)[(SIZE / 2 * SIZE + SIZE / 2) as usize];
    Some([r, g, b])
}

/// What the module header's sums give, in bytes.
fn wanted(blend: Blend, level: f32, opacity: f32) -> [u8; 3] {
    let (below, own) = (BELOW.map(|c| f32::from(c) / 255.0), PICTURE.map(|c| f32::from(c) / 255.0));
    let mixed: [f32; 3] = match blend {
        // The master dims the picture of a screen, not what is below it.
        Blend::Screen => std::array::from_fn(|i| own[i] * opacity * level + below[i] * (1.0 - own[i] * opacity)),
        _ => blend.over(own, below, opacity),
    };
    mixed.map(crate::render::byte)
}

#[test]
fn the_card_lays_a_product_and_a_screen_as_the_sums_say() {
    // Opaque, half transparent, under a lower master, in a blackout.
    let cases = [(1.0, 1.0), (1.0, 0.5), (0.5, 1.0), (0.0, 1.0)];
    for blend in [Blend::Multiply, Blend::Screen] {
        for (level, opacity) in cases {
            let Some(drawn) = laid_by_the_card(blend, level, opacity) else { return };
            let wanted = wanted(blend, level, opacity);
            // The card's rounding and egui's dithering: a step or two.
            assert!(drawn.iter().zip(wanted).all(|(d, w)| d.abs_diff(w) <= 2), "{blend:?} master {level}, opacity {opacity}: {drawn:?}, wanted {wanted:?}");
        }
    }
    // The sums themselves: a product of these two, a screen of them.
    assert_eq!(wanted(Blend::Multiply, 1.0, 1.0), [64, 64, 64]);
    assert_eq!(wanted(Blend::Screen, 1.0, 1.0), [192, 255, 255]);
    assert_eq!(wanted(Blend::Multiply, 0.5, 1.0), [64, 64, 64], "what is below is dimmed already");
}
