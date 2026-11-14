//! Spikes 2 and 3 — dense régie interface (egui + docking) and GPU canvas
//! (wgpu content, LED pixel sampling, video upload, projector output).
//!
//! Usage: spike-ui [video file]
//! With a video file (decoded by the `ffmpeg` command), the inspector's
//! "Mélange vidéo" slider mixes it into the canvas.

mod artnet_out;
mod gpu;
mod layout;
mod panels;
mod stats;
mod video;

use std::path::PathBuf;
use std::time::Instant;

use eframe::{egui_wgpu, wgpu};
use egui_dock::{DockArea, DockState, NodeIndex};

use crate::gpu::content::ContentRenderer;
use crate::gpu::sampler::{PixelSampler, Samples};
use crate::panels::{Controls, PanelContext, Tab};
use crate::stats::FrameStats;
use crate::video::VideoInput;

/// DMX refresh rate for the sampled LED universes.
const DMX_PERIOD: std::time::Duration = std::time::Duration::from_micros(22_727);

/// GPU objects, present when eframe runs on wgpu.
#[derive(Debug)]
struct Gpu {
    content: ContentRenderer,
    sampler: PixelSampler,
    canvas_id: egui::TextureId,
}

struct SpikeApp {
    gpu: Option<Gpu>,
    video: Option<VideoInput>,
    video_status: String,
    dock: DockState<Tab>,
    controls: Controls,
    stats: FrameStats,
    samples: Samples,
    positions: Vec<[f32; 2]>,
    selected_element: usize,
    active_cells: [Option<usize>; 6],
    started: Instant,
    content_time: f32,
    artnet: Option<artnet_out::ArtNetOut>,
    last_dmx_send: Instant,
    bench_seconds: Option<f32>,
}

impl SpikeApp {
    fn new(cc: &eframe::CreationContext<'_>, video_path: Option<PathBuf>) -> Self {
        let positions = layout::led_positions();
        let gpu = cc
            .wgpu_render_state
            .as_ref()
            .map(|state| init_gpu(state, &positions));
        let (video, video_status) = match video_path {
            None => (
                None,
                "Pas de vidéo (passer un fichier en argument)".to_owned(),
            ),
            Some(path) => match VideoInput::start(&path) {
                Ok(v) => (Some(v), format!("Vidéo : {}", path.display())),
                Err(e) => (None, format!("Vidéo indisponible : {e}")),
            },
        };
        Self {
            gpu,
            video,
            video_status,
            dock: default_layout(),
            controls: Controls::default(),
            stats: FrameStats::new(),
            samples: Samples::default(),
            positions,
            selected_element: 0,
            active_cells: panels::empty_grid(),
            started: Instant::now(),
            content_time: 0.0,
            artnet: artnet_out::ArtNetOut::to_localhost().ok(),
            last_dmx_send: Instant::now(),
            bench_seconds: std::env::var("SPIKE_BENCH_SECS")
                .ok()
                .and_then(|s| s.parse().ok()),
        }
    }

    /// Renders content, samples LED pixels and uploads video for this frame.
    fn run_gpu(&mut self, frame: &eframe::Frame, dt: f32) {
        let (Some(gpu), Some(state)) = (self.gpu.as_mut(), frame.wgpu_render_state()) else {
            return;
        };
        let started = Instant::now();
        if let Some(video) = &self.video {
            self.stats.video_decoded = video.decoded_frames();
            if let Some(rgba) = video.take_frame() {
                gpu.content.upload_video_frame(&state.queue, &rgba);
                self.stats.video_uploaded += 1;
            }
        }
        self.content_time += dt * self.controls.speed;
        let mut encoder = state
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("spike frame"),
            });
        gpu.content.render(
            &state.queue,
            &mut encoder,
            self.content_time,
            self.controls.video_mix,
        );
        let slot = gpu.sampler.record(&mut encoder);
        state.queue.submit([encoder.finish()]);
        gpu.sampler.after_submit(slot, self.stats.frame);
        self.samples = gpu.sampler.collect(&state.device, self.stats.frame).clone();
        self.stats.gpu_record_ms = started.elapsed().as_secs_f32() * 1000.0;
        self.send_dmx();
    }

    /// Sends the sampled LED universes as Art-Net, at most at the DMX rate.
    fn send_dmx(&mut self) {
        let Some(out) = self.artnet.as_mut() else {
            return;
        };
        if self.samples.colors.is_empty() || self.last_dmx_send.elapsed() < DMX_PERIOD {
            return;
        }
        self.last_dmx_send = Instant::now();
        out.send(&layout::universes_from_colors(&self.samples.colors));
        self.stats.artnet_packets = out.packets_sent;
    }

    /// In bench mode, prints the measurements and closes after the set time.
    fn finish_bench(&self, ui: &egui::Ui) {
        let Some(limit) = self.bench_seconds else {
            return;
        };
        if self.started.elapsed().as_secs_f32() < limit {
            return;
        }
        let s = &self.stats;
        eprintln!(
            "BENCH fps={:.0} mean_ms={:.2} max_ms={:.2} gpu_record_ms={:.2} led_pixels={} \
             lit_pixels={} led_latency_frames={} video_decoded={} video_uploaded={} \
             artnet_packets={}",
            s.fps(),
            s.mean_ms(),
            s.max_ms(),
            s.gpu_record_ms,
            self.samples.colors.len(),
            self.samples
                .colors
                .iter()
                .filter(|c| c[..3].iter().any(|v| *v > 16))
                .count(),
            self.samples.latency_frames,
            s.video_decoded,
            s.video_uploaded,
            s.artnet_packets
        );
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong("softlight — essai interface");
                ui.separator();
                ui.label(format!("{:.0} img/s", self.stats.fps()));
                ui.separator();
                ui.toggle_value(&mut self.controls.show_output, "Sortie vidéo");
                ui.label(format!(
                    "Temps écoulé {:.0} s",
                    self.started.elapsed().as_secs_f32()
                ));
            });
        });
    }

    fn output_window(&mut self, ui: &egui::Ui) {
        let Some(canvas_id) = self.gpu.as_ref().map(|g| g.canvas_id) else {
            return;
        };
        let builder = egui::ViewportBuilder::default()
            .with_title("softlight — sortie (F : plein écran)")
            .with_inner_size([960.0, 540.0]);
        let mut keep_open = true;
        ui.ctx().show_viewport_immediate(
            egui::ViewportId::from_hash_of("output"),
            builder,
            |ui, _| {
                let rect = ui.max_rect();
                let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
                ui.painter()
                    .image(canvas_id, rect, uv, egui::Color32::WHITE);
                let (toggle, close) =
                    ui.input(|i| (i.key_pressed(egui::Key::F), i.viewport().close_requested()));
                if toggle {
                    let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
                }
                keep_open = !close;
            },
        );
        self.controls.show_output &= keep_open;
    }
}

impl eframe::App for SpikeApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.stats.tick();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        self.run_gpu(frame, dt);
        self.top_bar(ui);
        let mut panels = PanelContext {
            canvas: self.gpu.as_ref().map(|g| g.canvas_id),
            samples: &self.samples,
            stats: &self.stats,
            controls: &mut self.controls,
            selected_element: &mut self.selected_element,
            active_cells: &mut self.active_cells,
            positions: &self.positions,
            video_status: &self.video_status,
        };
        DockArea::new(&mut self.dock).show_inside(ui, &mut panels);
        if self.controls.show_output {
            self.output_window(ui);
        }
        self.finish_bench(ui);
        ui.ctx().request_repaint();
    }
}

fn init_gpu(state: &egui_wgpu::RenderState, positions: &[[f32; 2]]) -> Gpu {
    let content = ContentRenderer::new(&state.device);
    let sampler = PixelSampler::new(&state.device, &content.canvas_view, positions);
    let canvas_id = state.renderer.write().register_native_texture(
        &state.device,
        &content.canvas_view,
        wgpu::FilterMode::Linear,
    );
    Gpu {
        content,
        sampler,
        canvas_id,
    }
}

/// Régie layout: list left, canvas centre, inspector right, grid and stats below.
fn default_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Canvas]);
    let surface = dock.main_surface_mut();
    let [centre, _right] = surface.split_right(NodeIndex::root(), 0.78, vec![Tab::Inspector]);
    let [centre, _left] = surface.split_left(centre, 0.18, vec![Tab::Elements]);
    let [_canvas, _bottom] = surface.split_below(centre, 0.68, vec![Tab::Scenes, Tab::Stats]);
    dock
}

fn main() -> eframe::Result {
    let video_path = std::env::args().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("softlight — essai interface")
            .with_inner_size([1600.0, 900.0]),
        renderer: eframe::Renderer::Wgpu,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "softlight-spike-ui",
        options,
        Box::new(move |cc| Ok(Box::new(SpikeApp::new(cc, video_path)))),
    )
}
