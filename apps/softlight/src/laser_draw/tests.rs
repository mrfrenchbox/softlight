use std::path::Path as FilePath;

use super::*;
use crate::laser_media::{Drawing, media_of};
use crate::outputs::{LaserBox, Zone};
use crate::state::Value;
use crate::surfaces::{Cutout, Shape as Outline};
use crate::warp::WarpGrid;

fn wall(name: &str, min: Pos2, size: Vec2) -> Surface {
    let r = Rect::from_min_size(min, size);
    Surface::new(name, Outline::Quad([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]))
}

/// A wall of 4 × 4 m in the middle of a laser's 6 × 6 m zone, playing
/// `drawing`, everything at full.
fn show(drawing: Drawing) -> Show {
    let mut show = Show::empty(FilePath::new("pas-de-materiaux"));
    show.add_surface(wall("Mur", Pos2::new(8.0, 4.0), Vec2::splat(4.0)));
    show.library.push(media_of("Dessin", drawing));
    show.live.set(Setting::SurfaceMedia(0), Value::Media(Some(show.library.len() - 1)));
    let mut laser = Output::new_laser("Laser", Pos2::new(10.0, 6.0));
    laser.settings.brightness = 1.0;
    show.outputs.push(laser);
    show.update(0.0);
    show
}

fn lit(show: &Show) -> Vec<Point> {
    sent(show, &show.outputs[0]).points.iter().copied().filter(Point::is_lit).collect()
}

/// The area the lit points cover: left, bottom, right, top of the field.
fn area(points: &[Point]) -> [f32; 4] {
    points.iter().fold([1.0, 1.0, -1.0, -1.0], |[l, b, r, t], p| [l.min(p.at[0]), b.min(p.at[1]), r.max(p.at[0]), t.max(p.at[1])])
}

fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
}

#[test]
fn a_drawing_lands_where_its_surface_is() {
    // The wall is two thirds of the zone: the edge of the wall is at ±2/3.
    let points = lit(&show(Drawing::Outline));
    let two = 2.0 / 3.0;
    assert!(close(area(&points), [-two, -two, two, two]), "{:?}", area(&points));
}

#[test]
fn it_follows_the_mirrors_the_turns_and_the_corners() {
    let mut show = show(Drawing::Outline);
    // To the left of the zone, a third of it down.
    show.surfaces[0] = wall("Mur", Pos2::new(7.0, 3.0), Vec2::new(3.0, 2.0));
    let third = 1.0 / 3.0;
    assert!(close(area(&lit(&show)), [-1.0, third, 0.0, 1.0]), "{:?}", area(&lit(&show)));
    show.outputs[0].settings.flip_h = true;
    assert!(close(area(&lit(&show)), [0.0, third, 1.0, 1.0]));
    show.outputs[0].settings.flip_h = false;
    show.outputs[0].settings.quarter_turns = 1;
    assert!(close(area(&lit(&show)), [third, 0.0, 1.0, 1.0]), "turned clockwise");
    show.outputs[0].settings.quarter_turns = 0;
    // The whole picture brought down by a tenth of the field, in the corners.
    for corner in &mut show.outputs[0].settings.keystone.corners {
        *corner = Vec2::new(0.0, 100.0);
    }
    assert!(close(area(&lit(&show)), [-1.0, third - 0.2, 0.0, 0.8]));
}

/// What only `sl_laser::guard` does, so that its call is never lost.
#[test]
fn a_wall_shrunk_to_a_point_puts_the_beam_out() {
    let power = |side: f32| {
        let mut show = show(Drawing::Circle);
        show.surfaces[0] = wall("Mur", Pos2::new(10.0, 6.0), Vec2::splat(side));
        let sent = sent(&show, &show.outputs[0]);
        assert!(!sent.points.is_empty(), "{side}");
        #[allow(clippy::cast_precision_loss)] // a few hundred points
        let all = sent.points.len() as f32;
        sent.points.iter().map(|p| p.color[1]).sum::<f32>() / all
    };
    let whole = power(4.0);
    assert!(whole > 0.5, "{whole}");
    // The field is 6 m wide: 5 cm are 0.017 of its -1..1.
    assert!(power(0.05) < whole * 0.04, "{} of {whole}", power(0.05));
    assert!(power(0.02) < whole * 0.005, "{} of {whole}", power(0.02));
}

#[test]
fn nothing_goes_in_a_hole_under_a_mask_nor_in_a_forbidden_zone() {
    let mut show = show(Drawing::Line);
    show.library.last_mut().unwrap().defaults.values[6][0] = 1.0; // its whole width
    let blocked = |show: &Show, from: f32, to: f32| {
        let points = lit(show);
        assert!(!points.is_empty());
        points.iter().all(|p| p.at[0] <= from + 0.01 || p.at[0] >= to - 0.01)
    };
    assert!(!blocked(&show, -0.1, 0.1), "the line crosses the middle");
    show.surfaces[0].cutouts.push(Cutout::centered());
    assert!(blocked(&show, -0.15, 0.15));
    show.surfaces[0].cutouts.clear();
    let mut mask = wall("Pilier", Pos2::new(9.4, 3.0), Vec2::new(1.2, 6.0));
    mask.mask = true;
    show.add_surface(mask);
    show.update(0.1);
    assert!(blocked(&show, -0.19, 0.19));
    show.surfaces[1].cutouts.push(Cutout::centered());
    assert!(!blocked(&show, -0.19, 0.19), "seen through the mask's hole");
    show.surfaces.pop();
    show.outputs[0].laser = Some(LaserBox { zones: vec![Zone { left: 0.4, top: 0.0, right: 0.6, bottom: 1.0 }], ..LaserBox::default() });
    assert!(blocked(&show, -0.2, 0.2));
}

#[test]
fn opacity_power_and_master_dim_it_and_the_blackout_leaves_nothing() {
    let mut show = show(Drawing::Circle);
    let bright = |show: &Show| lit(show).iter().map(|p| p.color[0]).fold(0.0, f32::max);
    assert!((bright(&show) - 1.0).abs() < 1e-3);
    show.live.set(Setting::SurfaceOpacity(0), Value::Number(0.5));
    show.outputs[0].settings.brightness = 0.5;
    show.master = 0.5;
    show.update(0.1);
    assert!((bright(&show) - 0.125).abs() < 1e-3, "{}", bright(&show));
    show.blackout = true;
    assert!(lit(&show).is_empty());
}

#[test]
fn a_surface_out_of_the_zone_hidden_or_playing_a_picture_gives_nothing() {
    let mut show = show(Drawing::Circle);
    assert!(is_sent(&show, 0) && !lit(&show).is_empty());
    show.live.set(Setting::SurfaceVisible(0), Value::Flag(false));
    show.update(0.1);
    assert!(lit(&show).is_empty());
    show.live.set(Setting::SurfaceVisible(0), Value::Flag(true));
    show.live.set(Setting::SurfaceMedia(0), Value::Media(Some(0)));
    show.update(0.2);
    assert!(lit(&show).is_empty(), "a material is no laser drawing");
    show.surfaces[0] = wall("Loin", Pos2::new(0.0, 0.0), Vec2::splat(2.0));
    assert!(!is_sent(&show, 0));
}

#[test]
fn a_warped_surface_bends_the_lines() {
    let mut show = show(Drawing::Line);
    let mut grid = WarpGrid::new(2, 2);
    let middle = grid.offsets.len() / 2;
    grid.offsets[middle] = Vec2::new(0.0, 0.8);
    show.surfaces[0].warp = Some(grid);
    let [_, bottom, _, top] = area(&lit(&show));
    assert!(top - bottom > 0.15, "from {bottom} to {top}");
}

#[test]
fn the_grid_shows_the_whole_field_and_its_top() {
    let mut show = show(Drawing::Circle);
    show.outputs[0].settings.pattern = Pattern::Grid;
    show.surfaces.clear();
    let points = lit(&show);
    assert!(close(area(&points), [-0.99, -0.99, 0.99, 0.99]));
    assert!(points.iter().filter(|p| p.color[0] > 0.0 && p.color[1] == 0.0).all(|p| p.at[1] > 0.5), "the red arrow is at the top");
    let sent = sent(&show, &show.outputs[0]);
    assert!(sent.rate.is_some_and(|r| r > sl_laser::trace::FLICKER) && sent.left_out == 0, "steady: {:?}", sent.rate);
}

#[test]
fn a_picture_with_nothing_to_draw_is_empty() {
    let mut show = show(Drawing::Circle);
    show.surfaces.clear();
    let sent = sent(&show, &show.outputs[0]);
    assert!(sent.points.is_empty() && sent.rate.is_none());
}

/// The show the pictures show: a house front with an arch, a window and a
/// sign, all three drawn by one laser.
fn front() -> Show {
    let mut show = Show::empty(FilePath::new("pas-de-materiaux"));
    let mut facade = wall("Façade", Pos2::new(6.6, 3.4), Vec2::new(6.8, 5.6));
    let arch = [[0.38, 1.0], [0.38, 0.62], [0.41, 0.52], [0.46, 0.46], [0.5, 0.445], [0.54, 0.46], [0.59, 0.52], [0.62, 0.62], [0.62, 1.0]];
    facade.cutouts.push(Cutout { points: arch.map(pos).to_vec() });
    show.add_surface(facade);
    show.add_surface(wall("Enseigne", Pos2::new(7.2, 3.8), Vec2::new(5.6, 1.6)));
    show.add_surface(wall("Fenêtre", Pos2::new(7.0, 6.2), Vec2::splat(1.7)));
    show.add_surface(wall("Fenêtre 2", Pos2::new(11.3, 6.2), Vec2::splat(1.7)));
    let first = show.library.len();
    crate::laser_media::add_built_ins(&mut show.library);
    show.library.push(media_of("Texte « SOFTLIGHT »", Drawing::Text("SOFTLIGHT".to_owned())));
    let at = |name: &str, show: &Show| show.library.iter().position(|m| m.name == name).unwrap();
    for (surface, media) in [(0, first), (1, show.library.len() - 1), (2, at("Étoile", &show)), (3, at("Cercle", &show))] {
        show.live.set(Setting::SurfaceMedia(surface), Value::Media(Some(media)));
    }
    let list = |index: u8| Setting::SurfaceParam(3, crate::state::ParamKey::of(usize::from(index)));
    show.live.set(list(1), Value::Number(1.0));
    let mut laser = Output::new_laser("Laser 1", Pos2::new(10.0, 6.2));
    laser.region = Rect::from_center_size(Pos2::new(10.0, 6.2), Vec2::splat(8.0));
    laser.laser = Some(LaserBox { zones: vec![Zone { top: 0.9, ..Zone::LOW }], ..LaserBox::default() });
    show.outputs.push(laser);
    show.focus = crate::model::Focus::Output(0);
    show.tab = crate::model::Tab::Outputs;
    show.update(0.0);
    show
}

/// Pictures to look at (`off_screen`).
#[test]
fn images_of_a_laser_output() {
    let layers = crate::layers::Layers::default();
    let mut show = front();
    crate::off_screen::picture("laser-sortie", Vec2::new(380.0, 1080.0), &[], |ui| crate::inspector_output::output_panel(ui, &mut show, 0, &layers, &[]));
    for (name, on) in [("traits-laser-coupe", false), ("traits-laser-allume", true)] {
        show.laser_on = on;
        crate::off_screen::picture(name, Vec2::new(900.0, 640.0), &[], |ui| {
            let t = crate::canvas_draw::Transform { origin: Pos2::new(-420.0, -170.0), zoom: 88.0 };
            let scene = Scene { show: &show, layers: &layers, t, time: 0.0 };
            ui.painter().rect_filled(ui.max_rect(), egui::CornerRadius::ZERO, theme::BG_CANVAS);
            crate::surface_draw::draw_surfaces(ui.painter(), &scene, None, true);
            crate::outputs::draw_frames(ui.painter(), &show, t);
        });
    }
    show.focus = crate::model::Focus::Media(show.library.len() - 1);
    let (mut patch, mut pins) = (sl_show::Show::new(), crate::inspector_fixtures::pins::Pins::default());
    crate::off_screen::picture("laser-texte", Vec2::new(380.0, 900.0), &[], |ui| crate::inspector::inspector(ui, &mut show, &mut patch, &mut pins, &layers, &[]));
    show.focus = crate::model::Focus::Surface(1);
    show.outputs[0].enabled = false;
    crate::off_screen::picture("laser-surface", Vec2::new(380.0, 900.0), &[], |ui| crate::inspector::inspector(ui, &mut show, &mut patch, &mut pins, &layers, &[]));
    show.tab = crate::model::Tab::Media;
    let mut state = crate::sidebar::SidebarState { category: Some(crate::media::Category::Laser), ..Default::default() };
    crate::off_screen::picture("laser-mediatheque", Vec2::new(330.0, 620.0), &[], |ui| crate::sidebar::side_bar(ui, &mut show, &mut state, &layers));
    show.tab = crate::model::Tab::Outputs;
    crate::off_screen::picture("laser-sorties", Vec2::new(330.0, 320.0), &[], |ui| crate::sidebar::side_bar(ui, &mut show, &mut state, &layers));
}

/// What a tick costs with a full front, on demand.
#[test]
#[ignore = "mesure, à lancer en version optimisée"]
fn time_of_a_laser_picture() {
    let show = front();
    let output = &show.outputs[0];
    let started = std::time::Instant::now();
    for _ in 0..500 {
        std::hint::black_box(sent(&show, output));
    }
    println!("{:.3} ms, {} points", started.elapsed().as_secs_f64() * 2.0, sent(&show, output).points.len());
}
