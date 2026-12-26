//! Tests of the canvas show (`model.rs` and its parts in `model/`), most
//! of them on the demonstration show.

use super::*;

fn demo() -> Show {
    Show::demo(Path::new("does-not-exist"), Path::new("does-not-exist"))
}

#[test]
fn launching_a_scene_fades_to_its_settings() {
    let mut show = demo();
    show.update(0.0);
    show.launch_scene(1);
    show.update(10.0);
    let target = show.scenes[1]
        .state
        .number(Setting::FixtureIntensity(0), -1.0);
    assert!((show.output.number(Setting::FixtureIntensity(0), -2.0) - target).abs() < 1e-6);
}

#[test]
fn editing_marks_the_scene_as_modified_until_updated() {
    let mut show = demo();
    show.launch_scene(0);
    assert!(!show.scene_modified());
    show.live
        .set(Setting::FixtureIntensity(0), Value::Number(0.123));
    assert!(show.scene_modified());
    assert_eq!(show.origin(Setting::FixtureIntensity(0)), Origin::Modified);
    show.update_scene();
    assert!(!show.scene_modified());
}

#[test]
fn a_running_cue_wins_over_the_scene() {
    let mut show = demo();
    show.launch_scene(0);
    show.update(10.0);
    show.selection = std::iter::once(0).collect();
    show.live
        .set(Setting::FixtureColor(0), Value::Color(Color32::RED));
    show.new_cue_from_selection();
    let cue = show.cues.len() - 1;
    show.launch_scene(0);
    show.toggle_cue(cue);
    show.update(20.0);
    assert_eq!(show.fixture_color(0), Color32::RED);
    assert_eq!(
        show.origin(Setting::FixtureColor(0)),
        Origin::Cue(show.cues[cue].name.clone())
    );
    show.toggle_cue(cue);
    show.update(21.0);
    assert_ne!(show.fixture_color(0), Color32::RED);
}

#[test]
fn blackout_wins_over_everything() {
    let mut show = demo();
    show.launch_scene(0);
    show.update(10.0);
    assert!(show.fixture_level(0) > 0.0);
    show.blackout = true;
    assert!(show.fixture_level(0).abs() < f32::EPSILON);
}

#[test]
fn swapping_layers_keeps_each_surface_with_its_media() {
    let mut show = demo();
    let before = show.live.media(Setting::SurfaceMedia(0));
    show.swap_surfaces(0, 1);
    assert_eq!(show.live.media(Setting::SurfaceMedia(1)), before);
    assert_eq!(show.surfaces[1].name, "Écran central");
}

#[test]
fn groups_follow_surfaces_when_layers_move_or_go() {
    let mut show = demo();
    show.groups = vec![Group { name: "G".to_owned(), kind: None, members: vec![Member::Surface(0), Member::Surface(2)], locked: false }];
    show.swap_surfaces(0, 1);
    assert_eq!(show.groups[0].members, vec![Member::Surface(1), Member::Surface(2)]);
    show.delete_surface(1);
    assert_eq!(show.groups[0].members, vec![Member::Surface(1)]);
    assert_eq!(show.surfaces[1].name, "Pyramide");
}

#[test]
fn timelines_follow_surfaces_when_layers_move() {
    let mut show = demo();
    let animated = |show: &Show, s: usize| show.scenes.iter().any(|sc| sc.timeline.lanes.iter().any(|l| surface_of(l.setting) == Some(s)));
    let wall = show.surfaces.iter().position(|s| s.name == "Mur gauche").unwrap_or(0);
    assert!(animated(&show, wall));
    let other = if wall == 0 { 1 } else { 0 };
    let other_was_animated = animated(&show, other);
    show.swap_surfaces(wall, other);
    assert!(animated(&show, other));
    assert_eq!(animated(&show, wall), other_was_animated);
}

#[test]
fn a_selection_in_several_groups_is_listed_once() {
    let mut show = demo();
    show.selection = (0..show.elements.len()).collect();
    assert_eq!(show.selection_in_order().len(), show.elements.len());
}

#[test]
fn a_click_selects_alone_and_a_held_key_adds_or_takes_out() {
    let mut show = demo();
    let selected = |show: &Show| (0..show.elements.len()).filter(|i| show.is_selected(*i)).collect::<Vec<_>>();
    show.click_fixtures(&[2, 3], false);
    show.click_fixtures(&[5], true);
    assert_eq!(selected(&show), [2, 3, 5]);
    show.click_fixtures(&[2, 3], true);
    assert_eq!(selected(&show), [5], "a second click with the key takes them out");
    // While a surface is shown, what was selected before is forgotten.
    show.focus = Focus::Surface(0);
    assert!(selected(&show).is_empty());
    show.click_fixtures(&[7], true);
    assert_eq!(selected(&show), [7]);
}

#[test]
fn a_right_press_keeps_the_selection_it_falls_on() {
    let mut show = demo();
    show.click_fixtures(&[2, 3], false);
    show.select_unless_selected(&[3]);
    assert_eq!(show.selection, [2, 3].into());
    show.select_unless_selected(&[4]);
    assert_eq!(show.selection, [4].into());
    show.focus = Focus::Surface(0);
    show.select_unless_selected(&[4]);
    assert!(show.is_selected(4), "the inspector comes back to it");
}

#[test]
fn deleting_a_cue_keeps_the_other_running_cues_right() {
    let mut show = demo();
    let count = show.cues.len();
    assert!(count >= 3);
    show.toggle_cue(2);
    show.delete_cue(0);
    assert_eq!(show.active_cues.iter().map(|(i, _)| *i).collect::<Vec<_>>(), vec![1]);
    assert_eq!(show.cues.len(), count - 1);
}

#[test]
fn deleting_another_scene_keeps_the_running_one() {
    let mut show = demo();
    show.launch_scene(2);
    show.delete_scene(0);
    assert_eq!(show.current_scene, Some(1));
    show.delete_scene(1);
    assert_eq!(show.current_scene, None);
}

#[test]
fn go_and_previous_scene_wrap_around() {
    let mut show = demo();
    assert!(show.scenes.len() >= 2, "la démo a au moins 2 scènes");
    let first = show.current_scene;
    show.go();
    assert_ne!(show.current_scene, first, "Go avance vers la scène suivante");
    show.previous_scene();
    assert_eq!(show.current_scene, first, "Scène précédente revient au point de départ");
    // Enroulage : depuis la scène 0, previous_scene va à la dernière
    show.launch_scene(0);
    show.previous_scene();
    assert_eq!(show.current_scene, Some(show.scenes.len() - 1), "enroulement vers la dernière scène");
}

#[test]
fn an_intensity_missing_from_the_next_scene_fades_out() {
    let mut show = demo();
    show.now = 10.0;
    show.live = State::default();
    show.live.set(Setting::FixtureIntensity(0), Value::Number(1.0));
    show.update(10.0);
    show.scenes[0].state = State::default();
    show.scenes[0].fade = 2.0;
    show.launch_scene(0);
    show.update(11.0);
    let level = show.output.number(Setting::FixtureIntensity(0), 0.0);
    assert!((level - 0.5).abs() < 0.05, "half-way through the fade, got {level}");
}

#[test]
fn a_duplicated_surface_plays_in_every_scene() {
    let mut show = demo();
    let wall = 1;
    let in_scene = show.scenes.iter().position(|s| s.state.contains(Setting::SurfaceMedia(wall)));
    show.duplicate_surface(wall);
    let copy = show.surfaces.len() - 1;
    if let Some(scene) = in_scene {
        assert_eq!(show.scenes[scene].state.get(Setting::SurfaceMedia(copy)), show.scenes[scene].state.get(Setting::SurfaceMedia(wall)));
    }
    assert!(!show.live.contains(Setting::SurfaceSpan(copy)));
}

/// A pan swing on fixture 0, as a scene or `live` would hold it.
fn swing() -> (Setting, Value) {
    let fx = crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Sine, bars: 1.0, size: 1.0, phase: 0.0, adapt: true };
    (Setting::AttrFx(0, crate::fixtures::Attribute::Pan), Value::Effect(fx))
}

#[test]
fn a_tempo_change_bends_the_beat_clock_without_a_jump() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.bpm = 120.0;
    show.update(10.0);
    show.update(10.5);
    let before = show.beat_clock;
    assert!((before - 1.0).abs() < 1e-9, "half a second at 120 BPM: one beat");
    show.bpm = 180.0;
    show.update(10.5);
    assert!((show.beat_clock - before).abs() < 1e-9, "a tempo change alone moves nothing");
    show.update(11.5);
    assert!((show.beat_clock - before - 3.0).abs() < 1e-9, "one second at 180 BPM: three beats");
}

#[test]
fn a_tempo_change_does_not_make_effects_jump() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let (setting, value) = swing();
    show.live.set(setting, value);
    show.update(0.0);
    show.update(10.3);
    let pan = attr_setting(0, crate::fixtures::Attribute::Pan);
    let before = show.output.number(pan, 0.5);
    show.bpm *= 1.5;
    show.update(10.3);
    assert!((show.output.number(pan, 0.5) - before).abs() < 1e-4, "same instant, same place");
}

#[test]
fn an_effect_fades_out_with_its_scene() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.bpm = 120.0;
    let (setting, value) = swing();
    let fx = crate::fixtures::AttributeEffect { wave: crate::fixtures::Wave::Square, ..value_effect(&value) };
    let mut moving = State::default();
    moving.set(setting, Value::Effect(fx));
    show.scenes.push(Scene { name: "Balayage".to_owned(), state: moving, timeline: Timeline::default(), fade: 0.0, skip_auto: false, cell: None });
    show.scenes.push(Scene { name: "Calme".to_owned(), state: State::default(), timeline: Timeline::default(), fade: 2.0, skip_auto: false, cell: None });
    show.update(0.0);
    show.launch_scene(0);
    show.update(0.1);
    show.launch_scene(1);
    // Half-way through the 2 s fade: half the swing, not none at all.
    show.update(1.1);
    let pan = show.output.number(attr_setting(0, crate::fixtures::Attribute::Pan), 0.5);
    assert!(((pan - 0.5).abs() - 0.25).abs() < 1e-3, "half the swing half-way: {pan}");
}

fn value_effect(value: &Value) -> crate::fixtures::AttributeEffect {
    match value {
        Value::Effect(fx) => *fx,
        other => panic!("not an effect: {other:?}"),
    }
}

#[test]
fn a_locked_shape_keeps_its_place_under_the_one_click_fits() {
    let mut show = demo();
    let wall = 1;
    show.surfaces[wall].locked = true;
    let before = show.surfaces[wall].shape.outline();
    show.straighten_surface(wall);
    show.fit_surface_to_output(wall, 0);
    show.shape_surface_like_media(wall, 4.0);
    show.turn_surface(wall, 30.0);
    assert_eq!(show.surfaces[wall].shape.outline(), before, "its own padlock");
    // A locked group locks its surfaces too.
    show.surfaces[wall].locked = false;
    show.groups.push(Group { name: "Murs".to_owned(), kind: None, members: vec![Member::Surface(wall)], locked: true });
    show.fit_surface_to_output(wall, 0);
    show.turn_surface(wall, 30.0);
    assert_eq!(show.surfaces[wall].shape.outline(), before, "its group's padlock");
}

#[test]
fn the_one_click_fits_put_a_turned_surface_upright_or_keep_its_angle() {
    use crate::surfaces::{Shape, Surface};
    use egui::{Pos2, Rect};
    let rect = Rect::from_min_size(Pos2::new(3.0, 4.0), Vec2::new(4.0, 2.0));
    let near = |a: Rect, b: Rect| a.min.distance(b.min) < 1e-3 && a.max.distance(b.max) < 1e-3;
    let shapes = [
        Shape::Quad([rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()]),
        Shape::Triangle([rect.center_top(), rect.right_bottom(), rect.left_bottom()]),
        Shape::Ellipse { center: rect.center(), radius: rect.size() / 2.0, turn: 0.0 },
    ];
    for shape in shapes {
        let mut show = demo();
        let what = shape.kind_label();
        show.add_surface(Surface::new("Tournée", shape));
        let last = show.surfaces.len() - 1;
        show.turn_surface(last, 30.0);
        let turned = show.surfaces[last].clone();
        assert!(!near(turned.shape.bounds(), rect), "{what}: turned");
        // Back to its own size, not to the larger area it takes turned.
        show.straighten_surface(last);
        assert!(show.surfaces[last].turn == 0.0 && near(show.surfaces[last].shape.bounds(), rect), "{what}: {:?}", show.surfaces[last].shape);
        // As wide, twice as high, around the same middle, still turned.
        show.surfaces[last] = turned.clone();
        show.shape_surface_like_media(last, 1.0);
        let square = &show.surfaces[last];
        let (size, middle) = (square.around().size(), square.around().middle());
        assert!((size - Vec2::splat(4.0)).length() < 1e-3 && middle.distance(rect.center()) < 1e-3, "{what}: {size:?} around {middle:?}");
        assert!((square.turn - 30.0).abs() < 1e-3, "{what}: {}", square.turn);
        // The whole zone, its picture upright.
        show.surfaces[last] = turned;
        show.fit_surface_to_output(last, 0);
        let (zone, full) = (show.outputs[0].region, &show.surfaces[last]);
        assert!(full.turn == 0.0 && near(full.shape.bounds(), zone), "{what}: {:?} instead of {zone:?}", full.shape);
        assert!(full.local_to_stage(Pos2::ZERO).distance(zone.min) < 1e-3, "{what}: its picture too");
    }
}

#[test]
fn a_surface_cue_ignores_fixtures_selected_earlier() {
    let mut show = demo();
    show.selection = (0..4).collect();
    show.focus = Focus::Surface(0);
    show.new_cue_from_selection();
    let cue = show.cues.last().map(|c| c.state.clone()).unwrap_or_default();
    assert!(cue.iter().all(|(s, _)| fixture_of(*s).is_none()));
}

#[test]
fn time_never_goes_backwards_for_the_show() {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.bpm = 120.0;
    show.update(10.0);
    show.update(10.5);
    let (now, beats) = (show.now, show.beat_clock);
    // The window's clock and the playback thread's can differ by a few
    // milliseconds: an earlier time is taken as the previous one.
    show.update(10.4);
    assert!((show.now - now).abs() < f64::EPSILON, "{}", show.now);
    assert!((show.beat_clock - beats).abs() < f64::EPSILON, "the beat clock did not move back");
    show.update(f64::NAN);
    assert!((show.now - now).abs() < f64::EPSILON, "not a number: the previous time");
    show.update(11.0);
    assert!((show.beat_clock - beats - 1.0).abs() < 1e-9, "half a second at 120 BPM: one beat more");
}

#[test]
fn une_cue_neuve_est_en_bascule() {
    let show = demo();
    assert_eq!(show.cues[0].trigger, TriggerMode::Toggle, "une cue neuve est en bascule");
}

#[test]
fn une_cue_tenue_se_lance_a_lappui_et_sarrete_au_relache() {
    let mut show = demo();
    let index = 2;
    show.cues[index].trigger = TriggerMode::Held;
    assert!(!show.cue_running(index), "rien ne joue au depart");
    show.start_cue(index);
    assert!(show.cue_running(index), "l'appui lance la cue tenue");
    show.start_cue(index);
    assert!(show.cue_running(index), "relancer une cue deja lancee ne fait rien");
    show.stop_cue(index);
    assert!(!show.cue_running(index), "le relache arrete la cue tenue");
    show.stop_cue(index);
    assert!(!show.cue_running(index), "arreter une cue deja arretee ne fait rien");
}

#[test]
fn toggle_cue_bascule_garde_sa_semantique() {
    let mut show = demo();
    let index = 0;
    assert_eq!(show.cues[index].trigger, TriggerMode::Toggle);
    show.toggle_cue(index);
    assert!(show.cue_running(index), "un premier appui lance");
    show.toggle_cue(index);
    assert!(!show.cue_running(index), "un second appui arrete");
}

#[test]
fn un_show_sans_champ_trigger_lit_la_cue_en_bascule() {
    let mut show = demo();
    show.cues[0].trigger = TriggerMode::Held;
    let text = crate::document::to_text(&show, &[]).unwrap();
    assert!(text.contains(r#""trigger":"tenue""#), "le nouveau format ecrit le champ");
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    if let Some(cue) = value
        .get_mut("cues")
        .and_then(|cues| cues.as_array_mut())
        .and_then(|cues| cues.first_mut())
        .and_then(|cue| cue.as_object_mut())
    {
        cue.remove("trigger");
    }
    let (back, warnings) =
        crate::document::from_text(&value.to_string(), Path::new("pas-de-materiaux"), &[]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        back.cues[0].trigger,
        TriggerMode::Toggle,
        "un ancien show lit la cue en bascule"
    );
}

#[test]
fn the_guest_preferences_are_taken_by_the_show() {
    let mut show = demo();
    show.take_guest_preferences(true, 45);
    assert!(show.guest_mode);
    assert!((show.guest_auto_resume_seconds - 45.0).abs() < f64::EPSILON);
    show.take_guest_preferences(false, 30);
    assert!(!show.guest_mode);
    assert!((show.guest_auto_resume_seconds - 30.0).abs() < f64::EPSILON);
}

#[test]
fn the_cues_held_by_the_mouse_stop_when_it_lets_go() {
    let mut show = demo();
    show.start_cue(1);
    show.mouse_pressed_cues.insert(1);
    show.release_mouse_cues();
    assert!(!show.cue_running(1));
    assert!(show.mouse_pressed_cues.is_empty());
}
