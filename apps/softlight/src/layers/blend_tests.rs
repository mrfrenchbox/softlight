//! « Produit » and « Écran » from the show to an output, on a real graphics
//! card: two surfaces of one colour each, one over the other, the top one
//! in each fusion in turn; the output's view drawn as its window draws it,
//! read back in the middle, and the colour pixel mapping sends from there.
//! Both must be the sums of `blend_draw`.

use egui::{Pos2, Rect, Vec2};

use super::gpu_tests::{Bench, PATIENCE, built_in};
use crate::canvas_draw::{Scene, Transform};
use crate::outputs::{Output, OutputKind};
use crate::state::{ParamKey, Setting, Value};
use crate::surfaces::{Shape, Surface};

/// The output's picture, in pixels: a row of 256 bytes, as a read-back
/// copy wants.
const SIZE: (u32, u32) = (64, 48);

/// What the output of `bench`'s 4 × 3 m surfaces draws, read back: the
/// middle pixel's colour.
fn drawn_middle(bench: &Bench) -> [u8; 3] {
    let (device, queue) = (&bench.rs.device, &bench.rs.queue);
    let ctx = egui::Context::default();
    crate::blend_draw::install(&ctx, &bench.rs);
    #[allow(clippy::cast_precision_loss)] // a small picture
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE.0 as f32, SIZE.1 as f32));
    let output = Output::new("Sortie", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(4.0, 3.0)), SIZE);
    let mut jobs = Vec::new();
    // Twice: the first frame loads the letters.
    for _ in 0..2 {
        let mut full = ctx.run_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui| {
            let scene = Scene { show: &bench.show, layers: &bench.layers, t: Transform { origin: Pos2::ZERO, zoom: 1.0 }, time: 0.0 };
            crate::output_view::draw(ui.painter(), &scene, &output, rect);
        });
        let mut renderer = bench.rs.renderer.write();
        for (id, deltas) in full.textures_delta.set.drain() {
            for delta in deltas {
                renderer.update_texture(device, queue, id, &delta);
            }
        }
        full.textures_delta.clear();
        jobs = ctx.tessellate(full.shapes, 1.0);
    }
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: bench.rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let screen = eframe::egui_wgpu::ScreenDescriptor { size_in_pixels: [SIZE.0, SIZE.1], pixels_per_point: 1.0 };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut renderer = bench.rs.renderer.write();
    let prepared = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store };
    let attachment = wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops };
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(attachment)], ..Default::default() });
    renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
    drop(renderer);
    queue.submit(prepared.into_iter().chain([encoder.finish()]));
    let [r, g, b, _] = bench.read_back(&target)[(SIZE.1 / 2 * SIZE.0 + SIZE.0 / 2) as usize];
    [r, g, b]
}

#[test]
fn an_output_and_pixel_mapping_lay_a_product_and_a_screen_alike() {
    let Some(mut bench) = Bench::playing(built_in("Couleur unie")) else { return };
    // The same colour half as bright, over the whole of the first.
    let quad = Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 3.0), Pos2::new(0.0, 3.0)]);
    bench.show.add_surface(Surface::new("Dessus", quad));
    let solid = bench.show.find_media("Couleur unie").unwrap();
    bench.show.set_surface_media(1, solid);
    bench.set(Setting::SurfaceParam(1, ParamKey::of(1)), Value::Number(0.5));
    // No editing aids on the output: only the pictures.
    bench.show.aids.on_outputs = false;
    // Below [255, 140, 38], above [128, 70, 19]: Normal, Addition, Produit, Écran.
    for (mode, wanted) in [(0, [128, 70, 19]), (1, [255, 210, 57]), (2, [128, 38, 3]), (3, [255, 172, 54])] {
        bench.set(Setting::SurfaceBlend(1), Value::Index(Some(mode)));
        for _ in 0..PATIENCE {
            bench.frame();
        }
        let near = |got: [u8; 3]| got.iter().zip(wanted).all(|(g, w)| g.abs_diff(w) <= 3);
        let drawn = drawn_middle(&bench);
        assert!(near(drawn), "{} drawn: {drawn:?}, wanted {wanted:?}", crate::state::BLEND_MODES[mode]);
        let sent = bench.middle().map(|c| [c.r(), c.g(), c.b()]);
        assert!(sent.is_some_and(near), "{} sent: {sent:?}, wanted {wanted:?}", crate::state::BLEND_MODES[mode]);
    }
    // A blackout: the product and what is below it go out together.
    bench.show.blackout = true;
    bench.set(Setting::SurfaceBlend(1), Value::Index(Some(2)));
    bench.frame();
    assert_eq!(drawn_middle(&bench), [0; 3], "nothing in a blackout");
}
