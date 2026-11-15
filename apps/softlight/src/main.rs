//! softlight — stage 1: patch, plan, inspector, DMX output over Art-Net
//! and sACN, master and emergency blackout, show files with undo.

mod app;
mod capture;
mod discovery;
mod dmx_output;
mod preferences;
mod session;
mod theme;
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("softlight").with_inner_size([1600.0, 960.0]).with_min_inner_size([1100.0, 700.0]),
        renderer: eframe::Renderer::Wgpu,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native("softlight", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
