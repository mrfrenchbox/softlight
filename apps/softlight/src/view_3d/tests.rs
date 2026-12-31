use std::path::Path;

use egui::{Color32, Pos2};

use super::*;
use crate::fixtures::Attribute;
use crate::model::{Bar, Kind};
use crate::state::{Setting, Value};

/// The demo with every fixture lit, its heads spread like a fan, its bars
/// across the back and standing at the front.
fn playing() -> Show {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    (show.master, show.blackout) = (1.0, false);
    let colors = [Color32::from_rgb(255, 60, 20), Color32::from_rgb(40, 90, 255), Color32::from_rgb(200, 40, 255), Color32::from_rgb(20, 255, 160)];
    for index in 0..show.elements.len() {
        let kind = show.elements[index].kind;
        show.output.set(Setting::FixtureIntensity(index), Value::Number(1.0));
        show.output.set(Setting::FixtureColor(index), Value::Color(colors[index % colors.len()]));
        #[allow(clippy::cast_precision_loss)]
        let side = (index % 8) as f32 / 7.0 - 0.5;
        let set = |show: &mut Show, a, v| show.output.set(Setting::Attr(index, a), Value::Number(v));
        set(&mut show, Attribute::Pan, 0.5 - side * 0.2);
        set(&mut show, Attribute::Tilt, 0.36);
        set(&mut show, Attribute::Zoom, 0.25);
        if kind == Kind::LedBar {
            show.elements[index].mount.tilt = 60.0;
            show.elements[index].mount.height = 3.0;
        }
    }
    show
}

fn shown(name: &str, show: &Show, seat: Seat) {
    let mut view = View3d::default();
    let layers = Layers::default();
    view.eye = Some(Eye::on(show.stage.size(), 4.0, seat, SIZE));
    crate::off_screen::picture(name, SIZE, &[], |ui| view.contents(ui, show, &layers));
}

#[test]
fn images_of_the_3d_view() {
    let mut show = playing();
    shown("vue-3d-public", &show, Seat::Audience);
    shown("vue-3d-cote", &show, Seat::Side);
    shown("vue-3d-dessus", &show, Seat::Above);
    show.elements.push(crate::model::Element { pos: Pos2::new(6.0, 11.0), bar: Bar { length: 3.0, ..Bar::DEFAULT }, ..show.elements.iter().find(|e| e.kind == Kind::LedBar).unwrap().clone() });
    show.blackout = true;
    shown("vue-3d-noir", &show, Seat::Audience);
}

#[test]
fn it_opens_when_a_view_asks_and_closed_it_draws_nothing() {
    let (show, layers) = (playing(), Layers::default());
    let mut view = View3d::default();
    let ctx = egui::Context::default();
    let shapes = |view: &mut View3d, ask_it: bool| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if ask_it {
                ask(ui.ctx());
            }
            view.window(ui.ctx(), &show, &layers);
        });
        output.textures_delta.clear();
        output.shapes.len()
    };
    let without = shapes(&mut view, false);
    assert!(!view.open);
    shapes(&mut view, true);
    assert!(view.open);
    assert!(shapes(&mut view, false) > without, "it stays open");
    assert!(ctx.data(|d| d.get_temp::<bool>(asked()).is_none()), "asked once");
}

/// `cargo test --release -p softlight -- --ignored --nocapture a_big_stage`
#[test]
#[ignore = "une mesure, à lancer en version finale"]
fn a_big_stage_stays_quick_to_draw() {
    let mut show = playing();
    show.elements = show.elements.iter().cycle().take(200).cloned().collect();
    for index in 0..show.elements.len() {
        show.output.set(Setting::FixtureIntensity(index), Value::Number(1.0));
    }
    let (mut view, layers, ctx) = (View3d { open: true, ..View3d::default() }, Layers::default(), egui::Context::default());
    let mut frame = || {
        let start = std::time::Instant::now();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| view.window(ui.ctx(), &show, &layers));
        output.textures_delta.clear();
        let triangles = ctx.tessellate(output.shapes, 1.0).len();
        (start.elapsed(), triangles)
    };
    (0..20).for_each(|_| {
        frame();
    });
    let mut times: Vec<_> = (0..200).map(|_| frame().0).collect();
    times.sort();
    println!("200 projecteurs allumés : {:?} par image, 1 sur 100 à {:?}", times[100], times[197]);
    assert!(times[100] < std::time::Duration::from_millis(4));
}
