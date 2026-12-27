//! Tests of the cameras' pictures on a real graphics card, without any
//! window and without any camera: the readers are made up
//! (`assets::cameras::tests`). As in `gpu_tests`, a test that has no card
//! says so and passes.

use std::sync::Arc;

use egui::Color32;
use sl_video::{LiveDevice, LiveStatus};

use super::gpu_tests::{Bench, DRAWN, KEPT, NOTHING, PATIENCE, built_in};
use super::*;
use crate::assets::cameras::tests::{made_up, plain, set};
use crate::camera::WhenCut;

/// A surface that plays the made-up camera « Webcam »; its library entry is
/// the last one.
fn bench() -> Option<Bench> {
    let mut bench = Bench::playing(|show| show.add_camera(&LiveDevice::made_up("Webcam", "")))?;
    bench.assets.cameras = made_up();
    Some(bench)
}

/// Runs frames until `wanted` is read back under the surface's middle.
fn until(bench: &mut Bench, wanted: [u8; 3]) {
    let near = |c: Color32| c.to_array().iter().zip(wanted).all(|(got, want)| got.abs_diff(want) <= 3);
    for _ in 0..PATIENCE {
        bench.frame();
        if bench.middle().is_some_and(near) {
            return;
        }
    }
    panic!("colour {wanted:?} never read back, last: {:?}", bench.middle());
}

#[test]
fn a_camera_s_picture_is_drawn_once_each_time_it_changes() {
    let Some(mut bench) = bench() else { return };
    set("Webcam", LiveStatus::Starting, None);
    assert_eq!(bench.frame(), NOTHING, "it starts: nothing to show yet");
    set("Webcam", LiveStatus::Playing, Some(plain((64, 36), [200, 40, 20])));
    assert_eq!(bench.frame(), DRAWN);
    until(&mut bench, [200, 40, 20]);
    assert_eq!(bench.frame(), KEPT, "between two of its pictures");
    set("Webcam", LiveStatus::Playing, Some(plain((64, 36), [10, 90, 220])));
    assert_eq!(bench.frame(), DRAWN);
    until(&mut bench, [10, 90, 220]);
    let media = bench.show.library.len() - 1;
    assert!((bench.layers.media_aspect(&bench.show.library[media]) - 16.0 / 9.0).abs() < 1e-3);
}

#[test]
fn a_cut_camera_leaves_what_was_chosen() {
    let Some(mut bench) = bench() else { return };
    let last = plain((64, 36), [0, 200, 0]);
    set("Webcam", LiveStatus::Playing, Some(Arc::clone(&last)));
    until(&mut bench, [0, 200, 0]);
    set("Webcam", LiveStatus::Absent, Some(last));
    assert_eq!(bench.frame(), KEPT, "its last picture stays");
    let media = bench.show.library.len() - 1;
    let input = CameraInput { when_cut: WhenCut::Nothing, ..bench.show.library[media].camera().unwrap().clone() };
    bench.show.set_camera(media, input);
    assert_eq!(bench.frame(), NOTHING);
    assert!(bench.layers.surface_texture(0).is_none(), "what is below shows");
}

#[test]
fn a_scene_that_brings_a_camera_keeps_what_was_there_until_it_starts() {
    let Some(mut bench) = bench() else { return };
    set("Webcam", LiveStatus::Starting, None);
    let camera = bench.show.library.len() - 1;
    let plain_colour = built_in("Couleur unie")(&mut bench.show);
    bench.show.set_surface_media(0, plain_colour);
    assert_eq!(bench.frame(), DRAWN);
    bench.show.set_surface_media(0, camera);
    assert_eq!(bench.frame(), KEPT);
    assert!(bench.layers.surface_texture(0).is_some());
}

#[test]
fn a_camera_has_a_thumbnail_once_something_else_has_read_it() {
    let Some(mut bench) = bench() else { return };
    set("Webcam", LiveStatus::Playing, Some(plain((64, 36), [50, 60, 70])));
    let camera = bench.show.library.len() - 1;
    let plain_colour = built_in("Couleur unie")(&mut bench.show);
    bench.show.set_surface_media(0, plain_colour);
    bench.on_screen = vec![camera];
    let frames = |bench: &mut Bench| {
        for _ in 0..2 * thumbs::EVERY {
            bench.frame();
        }
    };
    frames(&mut bench);
    assert_eq!((bench.layers.thumbnail(camera), bench.assets.cameras.count()), (None, 0), "looking at the library turns nothing on");
    bench.show.set_surface_media(0, camera);
    frames(&mut bench);
    assert!(bench.layers.thumbnail(camera).is_some());
    bench.show.set_surface_media(0, plain_colour);
    bench.assets.cameras = made_up();
    frames(&mut bench);
    assert!(bench.layers.thumbnail(camera).is_some(), "its last picture stays");
}

#[test]
fn cameras_are_read_ahead_only_while_pictures_go_out() {
    let Some(mut bench) = bench() else { return };
    let plain_colour = built_in("Couleur unie")(&mut bench.show);
    bench.show.set_surface_media(0, plain_colour);
    bench.show.video_on = false;
    bench.frame();
    assert_eq!(bench.assets.cameras.count(), 0);
    bench.show.video_on = true;
    bench.frame();
    assert_eq!(bench.assets.cameras.count(), 1);
}
