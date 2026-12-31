//! Tests of `outputs.rs`: zones, kinds, LED walls, what a resolution change
//! keeps, and outputs through the saved canvas (`document.rs`).

use super::*;

fn wide() -> Output {
    Output::new("A", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 4.0)), (1600, 900))
}

#[test]
fn only_enabled_outputs_given_a_screen_count_as_shown() {
    let mut show = crate::model::Show::demo(std::path::Path::new("x"), std::path::Path::new("x"));
    assert_eq!(outputs_sent(&show), 0, "the demo starts in preview");
    show.outputs[0].destination = Destination::Monitor(1);
    show.outputs[1].destination = Destination::Window;
    show.outputs[1].enabled = false;
    assert_eq!(outputs_sent(&show), 1);
    show.outputs[0].ndi = true;
    show.outputs[0].destination = Destination::Preview;
    assert_eq!(outputs_sent(&show), 1, "the network counts as a screen");
    assert!(!show.video_on, "nothing goes to a screen before the Vidéo button");
}

#[test]
fn a_new_output_lands_in_the_middle_of_the_view() {
    let mut show = crate::model::Show::empty(std::path::Path::new("x"));
    show.stage = crate::model::Stage::new(40.0, 20.0);
    add_output(&mut show, OutputKind::Projector);
    assert!(show.outputs[0].region.center().distance(Pos2::new(20.0, 10.0)) < 1e-4, "no view yet: the stage's middle");
    show.aids.view_center = Some(Pos2::new(-12.0, 33.0));
    assert!((show.outputs[0].region.width() - 5.3).abs() < 1e-4);
    add_output(&mut show, OutputKind::LedScreen);
    assert!(show.outputs[1].region.center().distance(Pos2::new(-12.0, 33.0)) < 1e-4);
    let wall = LedWall::new_default().real_size().unwrap_or_default();
    assert!((show.outputs[1].region.size() - wall).length() < 1e-4, "an LED wall at its real size");
    assert_eq!(show.focus, Focus::Output(1));
}

#[test]
fn an_led_wall_with_a_pitch_has_its_real_size_and_turns_with_the_picture() {
    let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 5.0));
    assert_eq!(o.resolution, (1536, 768));
    let before = o.region;
    drag_corner(&mut o, 2, before.max + Vec2::new(3.0, 3.0));
    assert_eq!(o.region, before, "its size comes from the pitch: corners do not resize it");
    o.settings.quarter_turns = 1;
    o.fit_region_to_aspect();
    assert!((o.region.width() - before.height()).abs() < 1e-4 && (o.region.height() - before.width()).abs() < 1e-4);
    assert_eq!(o.region.center(), before.center());
}

#[test]
fn changing_the_type_keeps_the_zone_and_the_picture() {
    let mut o = wide();
    let zone = o.region;
    o.set_kind(OutputKind::LedScreen);
    assert_eq!((o.kind, o.resolution, o.region), (OutputKind::LedScreen, (1600, 900), zone));
    assert_eq!(o.wall().size(), (1600, 900), "one cabinet the size of the picture");
    assert!(o.pixel_exact());
    o.settings.pattern = Pattern::Cabinets;
    o.set_kind(OutputKind::Projector);
    assert_eq!(o.settings.pattern, Pattern::Off, "a projector has no cabinets");
    assert!(!o.pixel_exact());
    assert_eq!(o.region, zone);
}

#[test]
fn an_led_screen_gets_its_wall_back_after_a_time_as_a_projector() {
    let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 5.0));
    let (zone, wall) = (o.region, o.wall());
    o.set_kind(OutputKind::Projector);
    o.set_resolution((1920, 1080));
    o.set_kind(OutputKind::LedScreen);
    assert_eq!(o.wall(), wall);
    assert_eq!(o.resolution, wall.size(), "the picture is the wall's again, not the projector's");
    assert!((o.region.size() - zone.size()).length() < 1e-4);
}

#[test]
fn a_keystone_keeps_its_shape_when_the_resolution_changes() {
    let mut o = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (3840, 2160));
    o.settings.keystone.corners[0] = Vec2::new(1300.0, 1000.0);
    assert!(o.settings.keystone.fits(Vec2::new(3840.0, 2160.0)));
    o.set_resolution((1024, 768));
    let moved = o.settings.keystone.corners[0];
    assert!((moved - Vec2::new(1300.0 * 1024.0 / 3840.0, 1000.0 * 768.0 / 2160.0)).length() < 1e-2, "{moved:?}");
    assert!(o.settings.keystone.fits(Vec2::new(1024.0, 768.0)), "still drawn, and still draggable");
}

#[test]
fn impossible_values_from_a_file_are_put_right_and_said() {
    let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 5.0));
    assert_eq!(o.repair(), None, "a healthy output is left alone");
    // The wall and the picture disagree, and a corner is impossible.
    o.resolution = (0, 4_000_000_000);
    o.settings.keystone.corners[2] = Vec2::new(9e9, 0.0);
    let text = o.repair().unwrap();
    assert!(text.contains("Mur"), "{text}");
    assert_eq!(o.resolution, o.wall().size());
    assert!(o.settings.keystone.is_flat());
    assert_eq!(o.repair(), None);
    // A projector with no wall keeps a size within bounds.
    let mut vp = wide();
    vp.resolution = (0, 99_999);
    assert!(vp.repair().is_some());
    assert_eq!(vp.resolution, (1, MAX_SIDE));
}
#[test]
fn an_led_screen_saved_before_its_wall_was_known_stays_scaled() {
    let text = r#"{"name":"Mur","kind":"LedScreen","region":{"min":{"x":0.0,"y":0.0},"max":{"x":9.2,"y":3.2}},"resolution":[2304,800],"enabled":true,"locked":false,"settings":{"brightness":1.0,"quarter_turns":0,"flip_h":false,"flip_v":false,"pattern":"Off","blend_left":0.0,"blend_right":0.0,"blend_gamma":2.2,"latency_ms":0}}"#;
    let o: Output = serde_json::from_str(text).unwrap();
    assert_eq!(o.led, None);
    assert!(!o.pixel_exact(), "scaled into its screen, as it was drawn");
    assert_eq!(o.real_size(), None);
    assert_eq!(o.wall().size(), (2304, 800));
}

#[test]
fn a_new_zone_takes_the_shape_of_the_picture() {
    let o = wide();
    assert!((o.region.height() - 9.0).abs() < 1e-4);
    assert_eq!(o.region.center(), Pos2::new(8.0, 2.0));
}

#[test]
fn dragging_a_corner_keeps_the_opposite_one_and_the_shape() {
    let mut o = wide();
    let fixed = o.region.left_top();
    drag_corner(&mut o, 2, fixed + Vec2::new(32.0, 3.0));
    assert_eq!(o.region.left_top(), fixed);
    assert!((o.region.width() - 32.0).abs() < 1e-4);
    assert!((o.aspect() - o.region.width() / o.region.height()).abs() < 1e-4);
}

#[test]
fn a_zone_cannot_collapse() {
    let mut o = wide();
    let fixed = o.region.left_top();
    drag_corner(&mut o, 2, fixed + Vec2::new(0.1, 0.1));
    assert!((o.region.width() - 16.0).abs() < 1e-4);
}

#[test]
fn turning_the_projector_reshapes_the_zone() {
    let mut o = wide();
    o.settings.quarter_turns = 1;
    o.fit_region_to_aspect();
    assert!((o.region.height() - 16.0 * 16.0 / 9.0).abs() < 1e-3);
    o.set_resolution((1000, 1000));
    assert!((o.region.height() - 16.0).abs() < 1e-3);
}

/// `output` alone in a show, saved and opened again.
fn through_a_file(output: Output) -> (Output, Vec<String>) {
    let mut show = crate::model::Show::empty(std::path::Path::new("pas-de-materiaux"));
    show.outputs = vec![output];
    let text = crate::document::to_saved_text_with(&show, &[], &mut crate::document::SceneTexts::default()).unwrap();
    let (mut back, warnings) = crate::document::from_text(&text, std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    (back.outputs.remove(0), warnings)
}

#[test]
fn the_whole_calibration_goes_through_the_show_file() {
    let mut vp = wide();
    vp.settings.keystone.corners = [Vec2::new(12.0, 8.0), Vec2::new(-20.0, 0.0), Vec2::ZERO, Vec2::new(0.0, -6.0)];
    vp.settings.edges.left = Edge { width: 0.2, curve: 2.5 };
    vp.settings.edges.bottom = Edge { width: 0.1, curve: 1.0 };
    vp.settings.black_level = 0.06;
    let (back, warnings) = through_a_file(vp.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((back.settings, back.kind, back.led), (vp.settings, vp.kind, None));
    let mut wall = Output::new_led_wall("Mur", Pos2::new(8.0, 2.0));
    wall.set_wall(LedWall { position: (64, 32), pitch_mm: 2.6, ..wall.wall() });
    let (back, warnings) = through_a_file(wall.clone());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((back.led, back.resolution, back.region), (wall.led, wall.resolution, wall.region));
}

#[test]
fn a_show_from_before_opens_with_the_same_outputs_and_the_same_picture() {
    let mut show = crate::model::Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
    show.outputs[1].settings.edges.right.width = 0.15;
    let text = crate::document::to_text(&show, &[]).unwrap();
    // The same file as softlight wrote it before: two widths and a gamma,
    // no keystone, no black level, no wall.
    let mut raw: serde_json::Value = serde_json::from_str(&text).unwrap();
    for saved in raw["outputs"].as_array_mut().unwrap() {
        let output = saved["output"].as_object_mut().unwrap();
        output.remove("led");
        let settings = output["settings"].as_object_mut().unwrap();
        let edges = settings.remove("edges").unwrap();
        settings.remove("keystone");
        settings.remove("black_level");
        settings.insert("blend_left".to_owned(), edges["left"]["width"].clone());
        settings.insert("blend_right".to_owned(), edges["right"]["width"].clone());
    }
    let (back, warnings) = crate::document::from_text(&raw.to_string(), std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.outputs.len(), show.outputs.len());
    for (b, s) in back.outputs.iter().zip(&show.outputs) {
        assert_eq!((&b.name, b.kind, b.region, b.resolution), (&s.name, s.kind, s.region, s.resolution));
        assert!(b.settings.keystone.is_flat() && b.settings.black_level == 0.0 && !b.pixel_exact());
        for side in Side::ALL {
            assert_eq!(b.settings.edges.get(side).width, s.settings.edges.get(side).width);
            assert_eq!(b.settings.edges.get(side).curve, 1.0, "the straight ramp they were drawn with");
        }
    }
}

#[test]
fn an_impossible_keystone_in_a_file_is_put_flat_with_a_warning() {
    let mut vp = wide();
    vp.settings.keystone.corners[0] = Vec2::new(50_000.0, 0.0);
    let (back, warnings) = through_a_file(vp);
    assert!(back.settings.keystone.is_flat());
    assert!(warnings.len() == 1 && warnings[0].contains("« A »"), "{warnings:?}");
}

/// The ids of a show's outputs; all different, none missing.
fn ids(show: &crate::model::Show) -> Vec<u64> {
    let ids: Vec<u64> = show.outputs.iter().map(|o| o.id).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert!(sorted.len() == ids.len() && !ids.contains(&0), "{ids:?}");
    ids
}

#[test]
fn every_output_has_an_id_of_its_own_whole_life_long() {
    let mut show = crate::model::Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
    let first = ids(&show);
    add_output(&mut show, OutputKind::Projector);
    add_output(&mut show, OutputKind::LedScreen);
    ops::duplicate(&mut show, 0);
    let more = ids(&show);
    assert_eq!(more[..first.len()], first[..]);
    ops::delete(&mut show, 1);
    let left = ids(&show);
    assert_eq!(left[0], more[0]);
    assert_eq!(left[1..], more[2..], "the others keep theirs");
    // Through the file, too.
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (back, _) = crate::document::from_text(&text, std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(ids(&back), left);
}

#[test]
fn a_file_without_ids_or_with_the_same_one_twice_gives_each_output_its_own() {
    let show = crate::model::Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
    let text = crate::document::to_text(&show, &[]).unwrap();
    let mut raw: serde_json::Value = serde_json::from_str(&text).unwrap();
    for saved in raw["outputs"].as_array_mut().unwrap() {
        saved["output"].as_object_mut().unwrap().remove("id");
    }
    let (back, warnings) = crate::document::from_text(&raw.to_string(), std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "nothing the user has to know: {warnings:?}");
    ids(&back);
    // Edited by hand: the same id twice, and the largest one there is.
    for (saved, id) in raw["outputs"].as_array_mut().unwrap().iter_mut().zip([u64::MAX, 7, 7]) {
        saved["output"]["id"] = id.into();
    }
    let (back, _) = crate::document::from_text(&raw.to_string(), std::path::Path::new("pas-de-materiaux"), &[]).unwrap();
    let kept = ids(&back);
    assert_eq!(kept[..2], [u64::MAX, 7], "the first to have it keeps it");
}

#[test]
fn a_projector_made_an_led_screen_takes_its_screen_as_the_processor_s_picture_at_once() {
    let mut o = wide();
    o.destination = Destination::Monitor(1);
    o.screen_is((2560, 1440));
    o.set_kind(OutputKind::LedScreen);
    assert_eq!(o.wall().input, (2560, 1440));
    assert_eq!(o.resolution, (1600, 900), "the wall itself keeps the picture's pixels");
    // A wall it had before, too; and a screen it has left does not count.
    o.set_kind(OutputKind::Projector);
    o.screen_is((1280, 720));
    o.set_kind(OutputKind::LedScreen);
    assert_eq!(o.wall().input, (1280, 720));
    o.set_kind(OutputKind::Projector);
    o.screen_is((800, 600));
    o.destination = Destination::Preview;
    o.set_kind(OutputKind::LedScreen);
    assert_eq!(o.wall().input, (1280, 720));
}

#[test]
fn a_locked_output_keeps_its_zone_when_its_type_changes() {
    let mut o = Output::new_led_wall("Mur", Pos2::new(10.0, 5.0));
    o.set_kind(OutputKind::Projector);
    o.region = Rect::from_min_size(Pos2::new(1.0, 1.0), Vec2::new(12.0, 6.0));
    o.locked = true;
    let zone = o.region;
    o.set_kind(OutputKind::LedScreen);
    assert_eq!(o.region, zone, "its real size would have moved the frame");
    assert!(o.off_real_size(), "and the inspector can say so");
    assert_eq!(o.resolution, o.wall().size());
    o.locked = false;
    o.set_kind(OutputKind::Projector);
    o.set_kind(OutputKind::LedScreen);
    assert!((o.region.size() - o.real_size().unwrap()).length() < 1e-4, "unlocked, it takes it");
    assert!(!o.off_real_size());
    o.set_wall(LedWall { pitch_mm: 0.0, ..o.wall() });
    assert!(!o.off_real_size(), "no pitch: any size is right");
}

#[test]
fn a_show_from_before_sharing_opens_and_one_that_does_not_use_it_is_written_as_before() {
    let mut output = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1920, 1080));
    let text = serde_json::to_string(&output).unwrap();
    assert!(!text.contains("ndi") && !text.contains("local"));
    assert_eq!(serde_json::from_str::<Output>(&text).unwrap(), output);
    (output.ndi, output.local) = (true, true);
    assert_eq!(serde_json::from_str::<Output>(&serde_json::to_string(&output).unwrap()).unwrap(), output);
}
