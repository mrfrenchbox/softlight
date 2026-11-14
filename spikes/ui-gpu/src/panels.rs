//! The dockable panels of the spike window. They mimic the density of the
//! real régie screen: a long element list, the canvas, an inspector, a
//! scene grid and live statistics.

use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2, WidgetText};
use egui_dock::TabViewer;

use crate::gpu::sampler::Samples;
use crate::layout;
use crate::stats::FrameStats;

/// Element rows in the list, to test scrolling a long show.
pub const ELEMENT_COUNT: usize = 200;
/// Scene grid size: tracks (rows) and scenes (columns).
const GRID_TRACKS: usize = 6;
const GRID_SCENES: usize = 8;
/// Radius of an LED pixel dot drawn on the canvas, in points.
const DOT_RADIUS: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Elements,
    Canvas,
    Inspector,
    Scenes,
    Stats,
}

/// Settings changed from the inspector.
#[derive(Debug, Clone, PartialEq)]
pub struct Controls {
    pub speed: f32,
    pub video_mix: f32,
    pub show_dots: bool,
    pub show_output: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            speed: 1.0,
            video_mix: 0.0,
            show_dots: true,
            show_output: false,
        }
    }
}

/// Everything the panels read or change during one frame.
#[derive(Debug)]
pub struct PanelContext<'a> {
    pub canvas: Option<egui::TextureId>,
    pub samples: &'a Samples,
    pub stats: &'a FrameStats,
    pub controls: &'a mut Controls,
    pub selected_element: &'a mut usize,
    pub active_cells: &'a mut [Option<usize>; GRID_TRACKS],
    pub positions: &'a [[f32; 2]],
    pub video_status: &'a str,
}

/// Empty grid state: no scene active on any track.
#[must_use]
pub const fn empty_grid() -> [Option<usize>; GRID_TRACKS] {
    [None; GRID_TRACKS]
}

impl TabViewer for PanelContext<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::new(*tab as u8)
    }

    fn title(&mut self, tab: &mut Tab) -> WidgetText {
        match tab {
            Tab::Elements => "Éléments",
            Tab::Canvas => "Canevas",
            Tab::Inspector => "Inspecteur",
            Tab::Scenes => "Scènes",
            Tab::Stats => "Mesures",
        }
        .into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        match tab {
            Tab::Elements => self.elements(ui),
            Tab::Canvas => self.canvas(ui),
            Tab::Inspector => self.inspector(ui),
            Tab::Scenes => self.scenes(ui),
            Tab::Stats => self.stats(ui),
        }
    }
}

impl PanelContext<'_> {
    fn elements(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            ui.text_style_height(&egui::TextStyle::Body),
            ELEMENT_COUNT,
            |ui, rows| {
                for index in rows {
                    let label = format!("Barre LED {:03}", index + 1);
                    if ui
                        .selectable_label(*self.selected_element == index, label)
                        .clicked()
                    {
                        *self.selected_element = index;
                    }
                }
            },
        );
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let Some(texture) = self.canvas else {
            ui.label("Rendu GPU indisponible");
            return;
        };
        let aspect = 16.0 / 9.0;
        let available = ui.available_size();
        let size = if available.x / available.y > aspect {
            Vec2::new(available.y * aspect, available.y)
        } else {
            Vec2::new(available.x, available.x / aspect)
        };
        let (rect, _) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        ui.painter().image(texture, rect, uv, Color32::WHITE);
        if self.controls.show_dots {
            self.draw_dots(ui, rect);
        }
    }

    fn draw_dots(&self, ui: &egui::Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        for (position, color) in self.positions.iter().zip(&self.samples.colors) {
            let center =
                rect.min + Vec2::new(position[0] * rect.width(), position[1] * rect.height());
            let fill = Color32::from_rgb(color[0], color[1], color[2]);
            painter.circle(center, DOT_RADIUS, fill, Stroke::new(0.5, Color32::BLACK));
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!("Barre LED {:03}", *self.selected_element + 1));
        ui.add(egui::Slider::new(&mut self.controls.speed, 0.0..=4.0).text("Vitesse"));
        ui.add(egui::Slider::new(&mut self.controls.video_mix, 0.0..=1.0).text("Mélange vidéo"));
        ui.checkbox(&mut self.controls.show_dots, "Afficher les pixels LED");
        ui.checkbox(
            &mut self.controls.show_output,
            "Fenêtre de sortie (vidéoprojecteur)",
        );
        ui.label(self.video_status);
        ui.separator();
        ui.label("Couleur échantillonnée, premier pixel de chaque barre :");
        ui.horizontal_wrapped(|ui| {
            for bar in self.samples.colors.chunks(layout::PIXELS_PER_BAR) {
                if let Some(c) = bar.first() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 2.0, Color32::from_rgb(c[0], c[1], c[2]));
                }
            }
        });
    }

    fn scenes(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("scene grid")
            .spacing(Vec2::splat(4.0))
            .show(ui, |ui| {
                ui.label("");
                for scene in 0..GRID_SCENES {
                    ui.strong(format!("Scène {}", scene + 1));
                }
                ui.end_row();
                for (track, active) in self.active_cells.iter_mut().enumerate() {
                    ui.label(format!("Piste {}", track + 1));
                    for scene in 0..GRID_SCENES {
                        let selected = *active == Some(scene);
                        let button = egui::Button::new(format!("Look {}", scene + 1))
                            .selected(selected)
                            .min_size(Vec2::new(64.0, 36.0));
                        if ui.add(button).clicked() {
                            *active = if selected { None } else { Some(scene) };
                        }
                    }
                    ui.end_row();
                }
            });
    }

    fn stats(&mut self, ui: &mut egui::Ui) {
        let s = self.stats;
        ui.label(format!("Images par seconde (interface) : {:.0}", s.fps()));
        ui.label(format!(
            "Temps d'image : moyen {:.1} ms, pire {:.1} ms",
            s.mean_ms(),
            s.max_ms()
        ));
        ui.label(format!(
            "Temps CPU du rendu GPU : {:.2} ms",
            s.gpu_record_ms
        ));
        ui.label(format!(
            "Pixels LED échantillonnés : {} ({} univers)",
            self.samples.colors.len(),
            self.samples.colors.len().div_ceil(layout::PIXELS_PER_BAR)
        ));
        ui.label(format!(
            "Retard des pixels LED : {} image(s)",
            self.samples.latency_frames
        ));
        ui.label(format!(
            "Vidéo : {} images décodées, {} envoyées au GPU",
            s.video_decoded, s.video_uploaded
        ));
        ui.label(format!(
            "Paquets Art-Net envoyés (univers 100+) : {}",
            s.artnet_packets
        ));
    }
}
