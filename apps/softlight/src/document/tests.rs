use super::*;
use crate::media;
use crate::model::Kind;

fn screens() -> Vec<Monitor> {
    vec![
        Monitor { name: "Écran portable".to_owned(), width: 1920, height: 1200, primary: true, refresh_hz: 60.0 },
        Monitor { name: "EPSON PJ".to_owned(), width: 1920, height: 1080, primary: false, refresh_hz: 60.0 },
    ]
}

#[test]
fn the_demo_show_comes_back_the_same() {
    let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let text = to_text(&show, &screens()).unwrap();
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &screens()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(to_text(&back, &screens()).unwrap(), text, "saving the reopened show gives the same text");
    assert_eq!(back.surfaces.len(), show.surfaces.len());
    assert_eq!(back.scenes.len(), show.scenes.len());
    assert_eq!(back.library.len(), show.library.len());
}

#[test]
fn an_output_finds_its_screen_by_name_wherever_the_system_puts_it() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.outputs = crate::outputs::demo();
    show.outputs[0].destination = Destination::Monitor(1);
    let text = to_text(&show, &screens()).unwrap();
    // Another computer: the projector is now the first screen.
    let elsewhere: Vec<Monitor> = screens().into_iter().rev().collect();
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &elsewhere).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(back.outputs[0].destination, Destination::Monitor(0));
    // No projector at all: preview, and the user is told.
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &screens()[..1]).unwrap();
    assert_eq!(back.outputs[0].destination, Destination::Preview);
    assert_eq!(warnings.len(), 1);
    // Saved again meanwhile: the projector is still the one wanted.
    let resaved = to_text(&back, &screens()[..1]).unwrap();
    let (again, _) = from_text(&resaved, Path::new("pas-de-materiaux"), &screens()).unwrap();
    assert_eq!(again.outputs[0].destination, Destination::Monitor(1));
}

#[test]
fn a_newer_or_broken_canvas_is_refused_with_a_reason() {
    let newer = format!(r#"{{"format":{}}}"#, FORMAT + 1);
    assert!(from_text(&newer, Path::new("x"), &[]).unwrap_err().contains("plus récente"));
    assert!(from_text("pas du json", Path::new("x"), &[]).is_err());
    assert!(from_text(r#"{"format":1,"groups":"oups"}"#, Path::new("x"), &[]).is_err());
}

/// The trial versions of 25 December 2026 wrote the big timelines under
/// format 6, which the softlights without timelines read too.
#[test]
fn a_big_timeline_is_refused_by_older_softlights_and_kept_from_the_trial_versions() {
    const READ_WITHOUT_TIMELINES: u32 = 6;
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let mut timeline = crate::show_timeline::ShowTimeline::new("Morceau 1".to_owned());
    timeline.add_block(0.0, 8.0, 0, crate::show_timeline::Plays::Scene(0));
    show.timelines.push(timeline);
    let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
    let written = canvas["format"].as_u64().unwrap();
    assert!(written > u64::from(READ_WITHOUT_TIMELINES), "format {written}: an older softlight would open the show, then drop its timeline on the next save");
    canvas["format"] = READ_WITHOUT_TIMELINES.into();
    let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.timelines, show.timelines);
}

/// The beta of 26 December 2026 reads format 7 and knows no angle.
#[test]
fn a_turned_surface_is_refused_by_the_first_beta_and_kept_here() {
    const READ_WITHOUT_ANGLES: u32 = 7;
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.surfaces[0].turn = 0.5;
    let text = to_text(&show, &[]).unwrap();
    let canvas: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(canvas["format"].as_u64().unwrap() > u64::from(READ_WITHOUT_ANGLES), "the beta would drop the angle on its next save");
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!((back.surfaces[0].turn - 0.5).abs() < 1e-6);
}

/// The demo canvas as a format `format` softlight wrote it: spots and
/// washes under their old kinds, `Spot` and `Wash`, in the elements and
/// in their groups.
fn with_old_kinds(format: u32) -> serde_json::Value {
    let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
    canvas["format"] = format.into();
    let old = |profile: &crate::fixtures::Profile| if *profile == crate::fixtures::WASH { "Wash" } else { "Spot" };
    for (index, element) in show.elements.iter().enumerate() {
        if element.kind == Kind::MovingHead {
            canvas["elements"][index]["kind"] = old(&element.profile).into();
        }
    }
    canvas["groups"][0]["kind"] = "Spot".into();
    canvas["groups"][1]["kind"] = "Wash".into();
    canvas
}

#[test]
fn a_show_saved_with_a_wash_tab_opens_with_its_washes_in_lyres() {
    for format in [1, 2] {
        let text = with_old_kinds(format).to_string();
        assert!(text.contains(r#""kind":"Wash""#) && text.contains(r#""profile":"Wash LED motorisé · 19 canaux (type Martin MAC Aura)""#));
        let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "format {format}: {warnings:?}");
        assert_eq!(back.kind_members(Kind::MovingHead).count(), 14, "every spot and wash in Lyres");
        let washes: Vec<usize> = back.group_members(1).collect();
        assert!(washes.iter().all(|i| back.elements[*i].profile == crate::fixtures::WASH), "washes keep their list");
        assert_eq!(back.groups[1].kind, Some(Kind::MovingHead));
        let listed = crate::patch_bridge::groups_in_tab(&back, Kind::MovingHead);
        assert!(listed.contains(&0) && listed.contains(&1), "the old wash group is in the Lyres tab: {listed:?}");
        // Saved again: the new format and the new kind.
        let resaved = to_text(&back, &[]).unwrap();
        assert!(resaved.starts_with(&format!(r#"{{"format":{FORMAT},"#)), "{}", &resaved[..20]);
        assert!(resaved.contains(r#""kind":"MovingHead""#) && !resaved.contains(r#""kind":"Wash""#) && !resaved.contains(r#""kind":"Spot""#));
    }
}

#[test]
fn indices_pointing_at_nothing_are_put_right() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    show.elements[0].group = Some(99);
    show.groups[0].members.push(Member::Fixture(999));
    let text = to_text(&show, &[]).unwrap();
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.elements[0].group, None);
    assert!(!back.groups[0].members.contains(&Member::Fixture(999)));
    assert_eq!(warnings.len(), 2, "{warnings:?}");
}

#[test]
fn an_unknown_profile_is_read_as_the_spot_with_one_warning() {
    let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
    canvas["elements"][8]["profile"] = "Profil d'une autre version".into();
    canvas["elements"][9]["profile"] = "Autre profil".into();
    let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.elements[8].profile, crate::fixtures::SPOT);
    assert_eq!(back.elements[9].profile, crate::fixtures::SPOT);
    assert_eq!(warnings.len(), 1, "one warning for both: {warnings:?}");
    assert!(warnings[0].contains(&show.elements[8].name) && warnings[0].contains("1 autre(s)"), "{warnings:?}");
}

#[test]
fn a_value_that_is_not_a_number_is_caught_before_writing() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.bpm = f32::NAN;
    assert!(to_saved_text_with(&show, &[], &mut SceneTexts::default()).is_err());
    show.bpm = 120.0;
    assert!(to_saved_text_with(&show, &[], &mut SceneTexts::default()).is_ok());
}

#[test]
fn a_missing_media_file_keeps_its_place_and_is_reported() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.library.insert(0, media::from_file(Path::new("disparu/clip.mp4")).unwrap());
    let text = to_text(&show, &[]).unwrap();
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.library[0].name, "clip");
    assert_eq!(warnings.len(), 1);
}

/// A materials folder holding one user material, `vague.fs`.
fn materials_with_one_file() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
    dir
}

/// The library index of the show's only user material.
fn user_material(show: &Show) -> usize {
    show.library.iter().position(|m| m.user_file().is_some()).unwrap()
}

#[test]
fn a_user_material_saved_with_one_materials_folder_reopens_from_another() {
    // The PC's folder, then the Mac's (or the project moved): the same file.
    let (pc, mac) = (materials_with_one_file(), materials_with_one_file());
    let show = Show::empty(pc.path());
    let index = user_material(&show);
    let (back, warnings) = from_text(&to_text(&show, &[]).unwrap(), mac.path(), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.library.len(), show.library.len(), "no second copy at the end");
    assert_eq!(back.library[index].user_file(), Some(mac.path().join("vague.fs").as_path()));
    assert!(back.library[index].error().is_none());
}

#[test]
fn an_older_show_finds_its_user_materials_by_name_in_the_materials_folder() {
    let (old, here) = (materials_with_one_file(), materials_with_one_file());
    let show = Show::empty(here.path());
    let index = user_material(&show);
    // Format 1 saved the absolute path on the computer that wrote it.
    let elsewhere = [old.path().join("vague.fs"), PathBuf::from(r"C:\ancien\materiaux\vague.fs"), PathBuf::from("/Users/ancien/materiaux/vague.fs")];
    for path in elsewhere {
        let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
        canvas["format"] = 1.into();
        canvas["library"][index]["origin"] = serde_json::json!({ "UserMaterial": path });
        let (back, warnings) = from_text(&canvas.to_string(), here.path(), &[]).unwrap();
        assert!(warnings.is_empty(), "{path:?}: {warnings:?}");
        assert_eq!(back.library.len(), show.library.len(), "{path:?}: no second copy");
        assert_eq!(back.library[index].user_file(), Some(here.path().join("vague.fs").as_path()), "{path:?}");
    }
}

#[test]
fn a_user_material_path_leading_out_of_the_folder_is_looked_for_inside_it() {
    let (old, here) = (materials_with_one_file(), materials_with_one_file());
    let show = Show::empty(here.path());
    let index = user_material(&show);
    // Edited by hand: relative, but climbing out to another folder's copy.
    let climbing = Path::new("..").join(old.path().file_name().unwrap()).join("vague.fs");
    assert!(here.path().join(&climbing).is_file(), "the test needs a real file out there");
    let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
    canvas["library"][index]["origin"] = serde_json::json!({ "UserMaterial": climbing });
    let (back, warnings) = from_text(&canvas.to_string(), here.path(), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.library.len(), show.library.len(), "no second copy");
    assert_eq!(back.library[index].user_file(), Some(here.path().join("vague.fs").as_path()));
}

#[test]
fn the_notes_are_saved_with_the_show() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let empty = to_text(&show, &[]).unwrap();
    show.notes = "Conduite : noir salle à 20 h 58.\nRégie lumière : interphone canal 2".to_owned();
    let text = to_text(&show, &[]).unwrap();
    assert!(text != empty, "the unsaved-changes check compares this text: it must see the notes");
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.notes, show.notes);
    // A canvas from before notes were saved opens, with none.
    let mut older: serde_json::Value = serde_json::from_str(&text).unwrap();
    older["format"] = 1.into();
    older.as_object_mut().unwrap().remove("notes");
    let (back, _) = from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(back.notes.is_empty());
}

#[test]
fn midi_assignments_are_saved_and_an_older_show_keeps_its_own() {
    use crate::midi::{MidiTarget, assignments::ControlRef};
    use sl_midi::behaviour::Behaviour;
    use sl_midi::control::ControlKind;
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let before = to_text(&show, &[]).unwrap();
    let fader = ControlRef { device: Some("X-Touch".to_owned()), channel: 9, kind: ControlKind::PitchBend, number: 0 };
    show.midi_map.assign(MidiTarget::master(), fader, Behaviour::Direct, |_| String::new());
    show.midi_map.follow_clock = true;
    let text = to_text(&show, &[]).unwrap();
    assert!(text != before, "the unsaved-changes check compares this text: it must see the assignments");
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.midi_map, show.midi_map);
    // A show saved before MIDI was real: « CC 20 », on any device; its
    // default master on « CC 7 » of every controller is left out, and
    // said.
    let mut older: serde_json::Value = serde_json::from_str(&before).unwrap();
    older["midi_map"] = serde_json::json!([
        [{ "key": "master", "label": "Master", "setting": null }, "CC 7"],
        [{ "key": "FixtureIntensity(0)", "label": "", "setting": { "FixtureIntensity": 0 } }, "CC 20"]
    ]);
    older.as_object_mut().unwrap().remove("midi");
    let (back, warnings) = from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(back.midi_map.for_target("master").is_none());
    assert_eq!(back.midi_map.for_target("FixtureIntensity(0)").map(|a| a.control.label()), Some("Tout contrôleur · CC 20 · canal 1".to_owned()));
    // Whatever the old list holds, the show opens.
    older["midi_map"] = serde_json::json!({ "pas": "une liste" });
    assert!(from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).is_ok());
}

#[test]
fn the_rotation_s_settings_and_scenes_left_out_are_saved_but_not_its_switch() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let before = to_text(&show, &[]).unwrap();
    assert!(!before.contains(r#""auto""#) && !before.contains("skip_auto"), "nothing written while untouched");
    show.auto.settings = crate::model::AutoSettings { beats: 16, pause: 12.0 };
    show.scenes[1].skip_auto = true;
    show.set_auto(true);
    let text = to_text(&show, &[]).unwrap();
    assert!(text != before, "the unsaved-changes check compares this text: it must see them");
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.auto.settings, show.auto.settings);
    assert!(back.scenes[1].skip_auto && !back.scenes[0].skip_auto);
    assert!(!back.auto.on, "a show opens with the rotation off");
    // An older show has neither: the defaults.
    let (back, warnings) = from_text(&before, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.auto.settings, crate::model::AutoSettings::default());
    assert!(back.scenes.iter().all(|s| !s.skip_auto));
}

#[test]
fn the_stage_size_is_saved_with_the_show() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let before = to_text(&show, &[]).unwrap();
    show.stage = Stage::new(60.0, 40.0);
    let text = to_text(&show, &[]).unwrap();
    assert!(text != before, "the unsaved-changes check compares this text: it must see the stage");
    assert!(text.contains(r#""stage":{"width":60.0,"depth":40.0}"#), "{}", &text[text.len() - 80..]);
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.stage, Stage::new(60.0, 40.0));
    assert_eq!(to_text(&back, &[]).unwrap(), text);
}

#[test]
fn a_canvas_from_before_the_stage_size_opens_on_20_by_12_with_nothing_moved() {
    let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    for format in [1, 2] {
        let mut older = with_old_kinds(format);
        older.as_object_mut().unwrap().remove("stage");
        let (back, warnings) = from_text(&older.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
        assert!(warnings.is_empty(), "format {format}: {warnings:?}");
        assert_eq!(back.stage, Stage::default());
        assert!(back.elements.iter().zip(&show.elements).all(|(b, s)| b.pos == s.pos), "nothing moved");
        assert!(back.outputs.iter().zip(&show.outputs).all(|(b, s)| b.region == s.region));
        assert!(back.surfaces.iter().zip(&show.surfaces).all(|(b, s)| b.shape == s.shape));
    }
}

#[test]
fn an_impossible_stage_size_comes_back_bounded_with_a_warning() {
    let show = Show::empty(Path::new("pas-de-materiaux"));
    let text = to_text(&show, &[]).unwrap();
    for (size, expected) in [("0.0,\"depth\":12.0", (1.0, 12.0)), ("-3.0,\"depth\":12.0", (1.0, 12.0)), ("5000.0,\"depth\":12.0", (1000.0, 12.0)), ("1e39,\"depth\":1e39", (20.0, 12.0))] {
        let broken = text.replace(r#""stage":{"width":20.0,"depth":12.0}"#, &format!(r#""stage":{{"width":{size}}}"#));
        assert!(broken != text);
        let (back, warnings) = from_text(&broken, Path::new("pas-de-materiaux"), &[]).unwrap();
        assert_eq!(back.stage.size(), egui::Vec2::new(expected.0, expected.1), "{size}");
        assert_eq!(warnings.len(), 1, "{size}: {warnings:?}");
        assert!(warnings[0].starts_with("taille du plateau impossible"));
    }
}

#[test]
fn a_fixture_at_no_position_is_put_back_at_0_with_a_warning() {
    let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
    canvas["elements"][2]["pos"]["x"] = serde_json::json!(1e39);
    canvas["elements"][5]["pos"] = serde_json::json!({ "x": -1e39, "y": 1e39 });
    // Too large for the file's numbers: read back as infinite.
    let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.elements[2].pos, egui::Pos2::new(0.0, show.elements[2].pos.y), "the readable axis stays");
    assert_eq!(back.elements[5].pos, egui::Pos2::ZERO);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(to_saved_text_with(&back, &[], &mut SceneTexts::default()).is_ok(), "the show can be saved again");
}

#[test]
fn turned_surfaces_come_back_and_an_impossible_angle_is_put_right_with_a_warning() {
    let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    crate::surfaces::add_surface(&mut show, "cercle");
    let oval = show.surfaces.len() - 1;
    let before = to_text(&show, &[]).unwrap();
    assert!(!before.contains(r#""turn""#), "nothing written while none is turned");
    show.turn_surface(1, 37.5);
    show.turn_surface(oval, -90.0);
    let text = to_text(&show, &[]).unwrap();
    assert!(text != before, "the unsaved-changes check compares this text: it must see the angles");
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    for (a, b) in back.surfaces.iter().zip(&show.surfaces) {
        assert_eq!((&a.shape, a.turn.to_bits()), (&b.shape, b.turn.to_bits()), "{}", b.name);
    }
    // Edited by hand: two turns and a bit, and an angle too large for the
    // file's numbers, read back as infinite.
    let mut canvas: serde_json::Value = serde_json::from_str(&text).unwrap();
    canvas["surfaces"][1]["turn"] = serde_json::json!(725.0);
    canvas["surfaces"][oval]["turn"] = serde_json::json!(1e39);
    let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!((back.surfaces[1].turn - 5.0).abs() < 1e-3 && back.surfaces[oval].turn == 0.0, "{} {}", back.surfaces[1].turn, back.surfaces[oval].turn);
    assert!(warnings.len() == 1 && warnings[0].contains(&show.surfaces[oval].name), "{warnings:?}");
    assert!(to_saved_text_with(&back, &[], &mut SceneTexts::default()).is_ok(), "the show can be saved again");
}

#[test]
fn a_user_material_missing_from_the_materials_folder_is_reported_and_waits_there() {
    let (pc, empty) = (materials_with_one_file(), tempfile::tempdir().unwrap());
    let show = Show::empty(pc.path());
    let index = user_material(&show);
    let (back, warnings) = from_text(&to_text(&show, &[]).unwrap(), empty.path(), &[]).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(back.library.len(), show.library.len());
    // Where the file belongs: once dropped there, it fills this entry.
    assert_eq!(back.library[index].user_file(), Some(empty.path().join("vague.fs").as_path()));
}

#[test]
fn a_timeline_too_long_to_draw_comes_back_bounded_with_a_warning() {
    use crate::state::{Setting, Value};
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.store_scene();
    show.new_cue_from_selection();
    show.cues[0].timeline.length_beats = -4.0;
    let timeline = &mut show.scenes[0].timeline;
    timeline.length_beats = 1e9;
    timeline.set_key(Setting::SurfaceOpacity(0), 1.0, Value::Number(1.0));
    timeline.set_key(Setting::SurfaceOpacity(0), 3.0, Value::Number(0.0));
    // Too large for the file's numbers: read back as infinite.
    let text = to_text(&show, &[]).unwrap().replace(r#""beat":3.0"#, r#""beat":1e39"#);
    let (back, warnings) = from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(back.scenes[0].timeline.length_beats, crate::timeline::MAX_LENGTH);
    assert_eq!(back.cues[0].timeline.length_beats, crate::timeline::MIN_LENGTH);
    assert_eq!(back.scenes[0].timeline.lanes[0].keys.len(), 1, "the key at no beat is dropped");
    assert_eq!(warnings.len(), 3, "{warnings:?}");
}

/// The beta of 27 December 2026 reads format 8 and knows no laser output.
#[test]
fn a_laser_output_and_its_drawings_come_back_and_older_softlights_refuse_them() {
    use crate::laser_media::{Drawing, add_built_ins, media_of};
    use crate::outputs::{BoxId, LaserBox, Output, Zone};
    const READ_WITHOUT_LASERS: u64 = 8;
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    add_built_ins(&mut show.library);
    let mut text = media_of("Mon texte", Drawing::Text("BONNE ANNÉE".to_owned()));
    text.defaults.values[6][0] = 0.3;
    show.library.push(text);
    let mut laser = Output::new_laser("Laser", egui::Pos2::new(5.0, 5.0));
    laser.laser = Some(LaserBox { device: Some(BoxId { id: "A1".to_owned(), name: "Boîtier".to_owned() }), speed: 20_000, zones: vec![Zone::LOW] });
    show.outputs = crate::outputs::with_own_ids(vec![laser]);
    show.laser_on = true;
    let saved = to_text(&show, &[]).unwrap();
    let canvas: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert!(canvas["format"].as_u64().unwrap() > READ_WITHOUT_LASERS);
    let (back, warnings) = from_text(&saved, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.outputs, show.outputs);
    assert!(!back.laser_on, "never lit by opening a show");
    let drawings = |show: &Show| show.library.iter().filter_map(|m| Some((m.name.clone(), m.laser()?.drawing.clone(), m.defaults))).collect::<Vec<_>>();
    assert_eq!(drawings(&back), drawings(&show));
    assert_eq!(to_text(&back, &[]).unwrap(), saved, "nothing changed by opening it");
}

/// An output saved before lasers has no word about them.
#[test]
fn a_show_from_before_the_lasers_opens_as_it_was() {
    let show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
    let mut canvas: serde_json::Value = serde_json::from_str(&to_text(&show, &[]).unwrap()).unwrap();
    canvas["format"] = 8.into();
    assert!(!canvas.to_string().contains("laser\":{"), "no laser settings in a show without one");
    let (back, warnings) = from_text(&canvas.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.outputs, show.outputs);
}

#[test]
fn a_laser_file_that_moved_is_missing_then_found_again() {
    use crate::laser_media::{Drawing, media_of};
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.library.push(media_of("Logo", Drawing::File(PathBuf::from("/disparu/logo.ild"))));
    let last = show.library.len() - 1;
    let mut opened = from_text_with(&to_text(&show, &[]).unwrap(), Path::new("pas-de-materiaux"), &[], None).unwrap();
    assert!(!opened.missing.is_empty() && opened.warnings.iter().any(|w| w.contains("logo.ild")), "{:?}", opened.warnings);
    let there = tempfile::tempdir().unwrap();
    std::fs::write(there.path().join("logo.ild"), "").unwrap();
    let found = crate::missing_files::search(&opened.missing, there.path(), Path::new("pas-de-materiaux"));
    crate::missing_files::apply(&mut opened.show, &found);
    assert_eq!(opened.show.library[last].file(), Some(there.path().join("logo.ild").as_path()));
    assert_eq!(opened.show.library[last].name, "Logo");
}
