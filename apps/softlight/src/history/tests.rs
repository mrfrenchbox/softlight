//! The history's rules on real shows: every kind of edit undone and redone
//! exactly, what plays never a step and never moved, the live rule, the
//! patch and the canvas in one list, Live's refusals. The randomised runs
//! and the costs are in `tests/random.rs`.

use std::path::Path;

use egui::{Pos2, Vec2};
use sl_show::{Address, Fixture, FixtureId, Position, builtin};

use super::*;
use crate::model::{Anchor, Focus, Kind, Mode, Stage};
use crate::patch_bridge::{GroupChoice, add};
use crate::state::{Setting, Value};

mod modes;
mod random;
mod review;
pub mod screen;
mod typing;

/// A show, its patch and its history, as the window holds them.
pub struct Bench {
    pub show: Show,
    pub patch: sl_show::Show,
    pub history: History,
}

/// `count` LED bars of the built-in RGB type, numbered from `first`.
pub fn bars(first: u32, count: u32) -> Vec<Fixture> {
    (first..first + count)
        .map(|id| {
            let channel = u16::try_from((id - 1) % 170 * 3 + 1).unwrap_or(1);
            let universe = u16::try_from((id - 1) / 170 + 1).unwrap_or(1);
            Fixture { id: FixtureId(id), name: format!("Barre {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe, channel }), position: Position::default() }
        })
        .collect()
}

impl Bench {
    /// The demonstration show, with four patched bars, and a new history.
    pub fn demo() -> Self {
        Self::with_bars(4)
    }

    /// The demonstration show with `count` patched bars.
    pub fn with_bars(count: u32) -> Self {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        add(&mut show, &mut patch, bars(1, count), Kind::LedBar, &GroupChoice::New("Barres patchées".to_owned())).unwrap();
        let history = History::new(&mut show, &patch, &[]);
        Self { show, patch, history }
    }

    pub fn look(&mut self) -> bool {
        self.history.look(&mut self.show, &mut self.patch, &[])
    }

    pub fn undo(&mut self) -> Answer {
        self.history.undo(&mut self.show, &mut self.patch, &[])
    }

    pub fn redo(&mut self) -> Answer {
        self.history.redo(&mut self.show, &mut self.patch, &[])
    }

    /// Fixture `id` of the patch.
    pub fn fixture(&self, id: u32) -> &Fixture {
        self.patch.patch().fixture(FixtureId(id)).unwrap()
    }

    /// The plan's fixture driving patch fixture `id`.
    pub fn element(&self, id: u32) -> usize {
        self.show.elements.iter().position(|e| e.fixture == Some(id)).unwrap()
    }

    /// Everything saved: the canvas as text (addresses brought up to date
    /// first, as every tick does) and the patch.
    pub fn saved(&mut self) -> (String, sl_show::ShowData) {
        crate::real_types::sync(&mut self.show, &self.patch);
        crate::patch_bridge::sync_addresses(&mut self.show, &self.patch);
        (crate::document::to_text(&self.show, &[]).unwrap(), self.patch.data())
    }
}

/// Whether an answer is a step done.
pub fn done(answer: &Answer) -> bool {
    matches!(answer, Answer::Done { .. })
}

/// A gesture of the user's, as the panels make it.
type Gesture = fn(&mut Show, &mut sl_show::Show);

/// A click on a tile of the Palettes panel, nothing selected.
fn tile(show: &mut Show, action: &crate::tiles::Action) {
    let targets = crate::tiles::targets(show);
    let changes = crate::tiles::changes(show, &targets, action, show.tile_choices);
    assert!(!changes.is_empty());
    crate::tiles::give(show, changes);
}

/// One of each kind of edit.
fn gestures() -> Vec<(&'static str, Gesture)> {
    vec![
        ("coin", |s, _| s.surfaces[0].shape.set_handle(1, Pos2::new(15.0, 0.5))),
        ("surface déplacée", |s, _| s.surfaces[1].shape.translate(Vec2::new(1.0, 0.5))),
        ("surface tournée", |s, _| s.turn_surface(1, 30.0)),
        ("découpe", |s, _| s.surfaces[0].cutouts.push(crate::surfaces::Cutout::centered())),
        ("cadenas", |s, _| s.surfaces[2].locked = true),
        ("intensité", |s, _| s.set_by_hand(Setting::FixtureIntensity(2), Value::Number(0.33))),
        ("couleur", |s, _| s.live.set(Setting::FixtureColor(4), Value::Color(egui::Color32::RED))),
        ("média", |s, _| s.set_surface_media(0, 3)),
        ("effet", |s, _| {
            let effect = s.library.iter().position(|m| m.category == crate::media::Category::Effect).unwrap();
            s.set_surface_media(2, effect);
        }),
        ("réglage du média", |s, _| s.set_by_hand(Setting::MediaParam(5, crate::state::ParamKey(0)), Value::Number(0.1))),
        ("lecture d'une surface", |s, _| s.set_by_hand(Setting::SurfaceVideo(0, crate::video_settings::VideoKey::Speed), Value::Number(0.8))),
        ("lecture d'un média", |s, _| s.set_by_hand(Setting::MediaVideo(3, crate::video_settings::VideoKey::Mode), Value::Number(1.0))),
        ("surface ajoutée", |s, _| crate::surfaces::add_surface(s, "quad")),
        ("surface supprimée", |s, _| s.delete_surface(1)),
        ("surface dupliquée", |s, _| s.duplicate_surface(2)),
        ("calques", |s, _| crate::surfaces::move_layer(s, 0, 1)),
        ("scène enregistrée", |s, _| s.store_scene()),
        ("scène mise à jour", |s, _| {
            s.live.set(Setting::SurfaceOpacity(0), Value::Number(0.4));
            s.update_scene();
        }),
        ("scène supprimée", |s, _| s.delete_scene(2)),
        ("scène renommée", |s, _| s.scenes[1].name = "Pont".to_owned()),
        ("fondu", |s, _| s.scenes[1].fade = 3.0),
        ("timeline", |s, _| s.scenes[1].timeline.set_key(Setting::SurfaceOpacity(0), 2.0, Value::Number(0.2))),
        ("cue", |s, _| {
            s.selection = [0, 1].into_iter().collect();
            s.focus = Focus::Fixtures;
            s.new_cue_from_selection();
        }),
        ("cue supprimée", |s, _| s.delete_cue(0)),
        ("membres", |s, _| crate::inspector_groups::add_fixtures_to_group(s, 0, &[20, 21])),
        ("groupe", |s, _| {
            crate::inspector_groups::new_fixture_group(s, "Bloc".to_owned(), None, &[1, 2]);
        }),
        ("notes", |s, _| s.notes.push_str("Noir salle à 20 h 58")),
        ("vitesse des moteurs", |s, _| {
            let mut slow = crate::motion::limits::Limits::PRUDENT;
            slow.pan.speed = 90.0;
            s.motion.set("", crate::fixtures::SPOT.name, slow);
        }),
        ("palette", |s, _| s.palettes.push(crate::fixture_palettes::Palette { name: "Chant".to_owned(), pool: crate::fixture_palettes::Pool::Position, color: None, values: Vec::new() })),
        ("midi", |s, _| {
            let control = crate::midi::assignments::ControlRef { device: Some("X-Touch".to_owned()), channel: 1, kind: sl_midi::control::ControlKind::Cc, number: 7 };
            s.midi_map.assign(crate::model::MidiTarget::master(), control, sl_midi::behaviour::Behaviour::Direct, |_| String::new());
        }),
        ("variante", |s, _| s.duplicate_media(4)),
        ("défaut du média", |s, _| s.library[6].defaults.values[0][0] = 0.9),
        ("calage", |s, _| s.outputs[1].settings.edges.left.width = 0.2),
        ("sortie supprimée", |s, _| crate::outputs::ops::delete(s, 1)),
        ("sortie dupliquée", |s, _| crate::outputs::ops::duplicate(s, 0)),
        ("écran", |s, _| s.outputs[0].destination = crate::outputs::Destination::Window),
        ("projecteurs", |s, p| {
            add(s, p, bars(50, 3), Kind::LedBar, &GroupChoice::Without).unwrap();
        }),
        ("adresse", |_, p| p.apply(sl_show::Command::SetAddress(FixtureId(1), Some(Address { universe: 3, channel: 100 }))).unwrap()),
        ("dépatcher", |_, p| p.apply(sl_show::Command::RemoveFixture(FixtureId(2))).unwrap()),
        ("nom", |s, p| {
            let bar = s.elements.iter().position(|e| e.fixture == Some(3)).unwrap();
            crate::fixture_change::rename(s, p, bar, "Cour haut");
        }),
        ("mode et adresse", |s, p| {
            let two = [FixtureId(1), FixtureId(2)];
            add(s, p, two.map(|id| Fixture { id: FixtureId(id.0 + 70), name: "Barre".to_owned(), fixture_type: builtin::LED_BAR_RGB_16, mode: 2, address: None, position: Position::default() }).into(), Kind::LedBar, &GroupChoice::Without).unwrap();
            let wanted = crate::fixture_change::Wanted { fixtures: two.map(|id| FixtureId(id.0 + 70)).into(), mode: Some(0), start: Some(Address { universe: 2, channel: 9 }) };
            crate::fixture_change::change(s, p, &wanted).unwrap();
        }),
        ("plateau", |s, _| {
            s.resize_stage(Stage::new(30.0, 20.0), Anchor::default()).unwrap();
        }),
        ("projecteur déplacé", |s, _| s.elements[3].pos += Vec2::new(0.5, 0.0)),
        ("tube tourné", |s, _| {
            let bar = first_bar(s);
            s.elements[bar].bar.angle = 30.0;
        }),
        ("tube étiré", |s, _| {
            let bar = first_bar(s);
            s.elements[bar].bar.length = 2.0;
        }),
        ("tube inversé", |s, _| {
            let bar = first_bar(s);
            s.elements[bar].bar.reversed = true;
        }),
        ("tuile de position", |s, _| tile(s, &crate::tiles::Action::Position(crate::tiles::aim::Look::FanWide))),
        ("tuile de mouvement", |s, _| tile(s, &crate::tiles::Action::Move(crate::tiles::moves::Pattern::Circle))),
        ("revenir à la scène", |s, _| {
            s.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.05));
            s.selection = [0].into_iter().collect();
            s.focus = Focus::Fixtures;
            s.revert_selection();
            s.set_by_hand(Setting::FixtureIntensity(1), Value::Number(0.05));
        }),
    ]
}

#[test]
fn every_kind_of_edit_is_one_step_undone_and_redone_exactly() {
    for (name, gesture) in gestures() {
        let mut bench = Bench::demo();
        let before = bench.saved();
        gesture(&mut bench.show, &mut bench.patch);
        assert!(bench.look(), "{name}: a step");
        assert!(!bench.look(), "{name}: once");
        let after = bench.saved();
        assert_ne!(after, before, "{name}: the gesture changed something saved");
        let label = bench.history.next_undo().unwrap_or_default().to_owned();
        assert!(!label.is_empty() && label != labels::GENERIC, "{name}: named « {label} »");
        assert!(done(&bench.undo()), "{name}: undone");
        assert_eq!(bench.saved(), before, "{name}: back to before");
        assert_eq!(bench.history.next_redo(), Some(label.as_str()));
        assert!(done(&bench.redo()), "{name}: redone");
        assert_eq!(bench.saved(), after, "{name}: again as the gesture left it");
        assert!(!bench.look(), "{name}: an undo or a redo is not a step");
    }
}

#[test]
fn a_drag_and_a_slider_are_one_step_each_with_their_name() {
    let mut bench = Bench::demo();
    for x in [1.0, 2.0, 3.0] {
        bench.show.surfaces[1].shape.translate(Vec2::new(x, 0.0));
    }
    assert!(bench.look());
    for value in [0.1, 0.2, 0.3] {
        bench.show.set_by_hand(Setting::SurfaceOpacity(0), Value::Number(value));
    }
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Opacité"));
    assert!(done(&bench.undo()));
    assert_eq!(bench.history.next_undo(), Some("Déplacer la surface"));
    assert!(done(&bench.undo()));
    assert_eq!(bench.undo(), Answer::Nothing);
}

#[test]
fn playing_is_never_a_step() {
    let mut bench = Bench::demo();
    let show = &mut bench.show;
    show.update(0.0);
    show.launch_scene(1);
    show.go();
    show.toggle_cue(0);
    show.master = 0.4;
    show.blackout = true;
    show.video_on = true;
    show.set_bpm(100.0);
    show.tap(1.0);
    show.tap(1.5);
    show.set_from_controller(Setting::FixtureIntensity(3), Value::Number(0.7));
    show.set_fade_from_controller(2, 6.0);
    show.mode = Mode::Live;
    show.update(2.0);
    assert!(!bench.look(), "nothing to undo: {:?}", bench.history.next_undo());
    assert_eq!(bench.undo(), Answer::Nothing);
}

/// What plays, to compare before and after an undo.
fn playing(show: &Show) -> (Option<usize>, Vec<usize>, f32, bool, f32, bool) {
    (show.current_scene, show.active_cues.iter().map(|(i, _)| *i).collect(), show.master, show.blackout, show.bpm, show.fading())
}

#[test]
fn undoing_never_touches_what_plays() {
    let mut bench = Bench::demo();
    bench.show.surfaces[0].shape.translate(Vec2::new(1.0, 0.0));
    bench.look();
    bench.show.notes.push('x');
    bench.look();
    let show = &mut bench.show;
    show.update(0.0);
    show.launch_scene(3);
    show.toggle_cue(1);
    show.master = 0.6;
    show.set_bpm(90.0);
    show.set_from_controller(Setting::FixtureIntensity(5), Value::Number(0.2));
    show.update(0.3);
    let (before, live) = (playing(&bench.show), bench.show.live.clone());
    assert!(done(&bench.undo()) && done(&bench.undo()));
    assert_eq!(playing(&bench.show), before);
    assert_eq!(bench.show.live, live, "the scene launched stays as it is");
    assert!(bench.show.held_by_hand(Setting::FixtureIntensity(5)), "the controller still holds it");
    assert!(done(&bench.redo()) && done(&bench.redo()));
    assert_eq!(playing(&bench.show), before);
}

#[test]
fn values_a_scene_launch_wrote_never_jump_back() {
    let mut bench = Bench::demo();
    bench.show.set_by_hand(Setting::FixtureIntensity(0), Value::Number(0.8));
    bench.show.surfaces[0].shape.translate(Vec2::new(1.0, 0.0));
    bench.look();
    bench.show.launch_scene(2);
    let live = bench.show.live.clone();
    assert!(done(&bench.undo()), "the surface still moves back");
    assert_eq!(bench.show.live, live, "the intensity the scene gave stays");
    assert!(!bench.show.held_by_hand(Setting::FixtureIntensity(0)));
    // A step that only changed live settings is gone with the launch.
    bench.show.set_by_hand(Setting::FixtureIntensity(1), Value::Number(0.8));
    bench.look();
    bench.show.launch_scene(1);
    bench.look();
    assert_eq!(bench.history.next_undo(), None, "{:?}", bench.history.next_undo());
}

#[test]
fn a_setting_a_controller_moved_since_stays_the_rest_goes_back() {
    let mut bench = Bench::demo();
    let (x, y) = (Setting::FixtureIntensity(0), Setting::FixtureIntensity(1));
    let y_before = bench.show.live.get(y).cloned();
    bench.show.set_by_hand(x, Value::Number(0.8));
    bench.show.set_by_hand(y, Value::Number(0.8));
    bench.look();
    bench.show.set_from_controller(x, Value::Number(0.3));
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.live.get(x), Some(&Value::Number(0.3)), "the controller's value stays");
    assert!(bench.show.held_by_hand(x), "and its hold");
    assert_eq!(bench.show.live.get(y).cloned(), y_before);
    assert!(!bench.show.held_by_hand(y), "the gesture's own hold goes with it");
}

#[test]
fn undoing_a_setting_lets_the_running_cue_show_again() {
    let mut bench = Bench::demo();
    let setting = Setting::FixtureIntensity(0);
    bench.show.cues[0].state.set(setting, Value::Number(1.0));
    bench.look();
    bench.show.toggle_cue(0);
    bench.show.update(0.0);
    bench.show.set_by_hand(setting, Value::Number(0.2));
    bench.look();
    bench.show.update(0.1);
    assert!((bench.show.output.number(setting, 0.0) - 0.2).abs() < 1e-6, "set by hand: over the cue");
    assert!(done(&bench.undo()));
    bench.show.update(0.2);
    assert!((bench.show.output.number(setting, 0.0) - 1.0).abs() < 1e-6, "the cue as before the gesture");
    assert!(bench.show.cue_running(0));
}

#[test]
fn patch_and_canvas_steps_come_back_in_their_order() {
    let mut bench = Bench::demo();
    let start = bench.saved();
    add(&mut bench.show, &mut bench.patch, bars(30, 2), Kind::LedBar, &GroupChoice::Without).unwrap();
    bench.look();
    let added = bench.saved();
    let last = bench.show.elements.len() - 1;
    bench.show.elements[last].pos = Pos2::new(1.0, 1.0);
    bench.look();
    bench.patch.apply(sl_show::Command::SetAddress(FixtureId(30), Some(Address { universe: 2, channel: 1 }))).unwrap();
    bench.look();
    let labels: Vec<String> = (0..3)
        .map(|_| {
            let label = bench.history.next_undo().unwrap_or_default().to_owned();
            assert!(done(&bench.undo()));
            label
        })
        .collect();
    assert_eq!(labels, ["Adresse DMX", "Déplacer le projecteur", "Ajouter des projecteurs"]);
    assert_eq!(bench.saved(), start);
    assert!(done(&bench.redo()));
    assert_eq!(bench.saved(), added);
    assert_eq!(bench.show.elements.len(), last + 1);
}

#[test]
fn a_surface_turned_is_a_named_step_and_made_straight_another() {
    use crate::surfaces::{Shape, Surface};
    let mut bench = Bench::demo();
    // An oval and a wall of a stadium, far from the stage's corner.
    bench.show.add_surface(Surface::new("Ovale", Shape::Ellipse { center: Pos2::new(8.0, 6.0), radius: Vec2::new(3.0, 1.0), turn: 0.0 }));
    let far = [(700.0, 500.0), (800.0, 500.0), (800.0, 540.0), (700.0, 540.0)].map(|(x, y)| Pos2::new(x, y));
    bench.show.add_surface(Surface::new("Stade", Shape::Quad(far)));
    bench.look();
    let start = bench.saved();
    for index in (1..bench.show.surfaces.len()).rev() {
        // A long drag: a little more at each frame, several times round.
        for frame in 1..=3000u16 {
            bench.show.turn_surface(index, f32::from(frame) * 0.7);
        }
        assert!(bench.look());
        assert_eq!(bench.history.next_undo(), Some("Tourner la surface"), "{}", bench.show.surfaces[index].name);
        if index > 1 {
            assert!(done(&bench.undo()));
        }
    }
    // Its corners were not those of a rectangle: more than a turn.
    bench.show.straighten_surface(1);
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Déformer la surface"));
    assert!(done(&bench.undo()) && done(&bench.undo()));
    assert_eq!(bench.saved(), start);
    // Turned and moved at once is not a move alone.
    bench.show.turn_surface(1, 20.0);
    bench.show.surfaces[1].shape.translate(Vec2::new(1.0, 0.0));
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Tourner la surface"));
}

/// The demo's first LED bar.
fn first_bar(show: &Show) -> usize {
    show.elements.iter().position(|e| e.kind == Kind::LedBar).unwrap()
}

#[test]
fn a_tube_turned_stretched_or_reversed_is_a_named_step_kept_in_live() {
    let mut bench = Bench::demo();
    let bar = first_bar(&bench.show);
    let start = bench.saved();
    bench.show.elements[bar].bar.angle = 45.0;
    bench.look();
    // A corner: the centre moves with the size.
    let (pos, stretched) = bench.show.elements[bar].bar.with_corner_at(bench.show.elements[bar].pos, 2, Pos2::new(30.0, 30.0));
    (bench.show.elements[bar].pos, bench.show.elements[bar].bar) = (pos, stretched);
    bench.look();
    bench.show.elements[bar].bar.reversed = true;
    bench.look();
    bench.show.mode = Mode::Live;
    assert_eq!(bench.history.next_undo(), Some("Inverser le sens des pixels"));
    assert!(matches!(bench.undo(), Answer::Refused(_)), "Live keeps the plan as it is");
    bench.show.mode = Mode::Edit;
    let labels: Vec<String> = (0..3)
        .map(|_| {
            let label = bench.history.next_undo().unwrap_or_default().to_owned();
            assert!(done(&bench.undo()));
            label
        })
        .collect();
    assert_eq!(labels, ["Inverser le sens des pixels", "Étirer le projecteur", "Tourner le projecteur"]);
    assert_eq!(bench.saved(), start);
}

#[test]
fn live_refuses_what_moves_the_plan_or_the_patch() {
    let mut bench = Bench::demo();
    bench.show.surfaces[0].shape.translate(Vec2::new(1.0, 0.0));
    bench.look();
    bench.show.notes.push('x');
    bench.look();
    bench.show.mode = Mode::Live;
    assert!(done(&bench.undo()), "the notes are not the plan");
    let shape = bench.show.surfaces[0].shape.clone();
    match bench.undo() {
        Answer::Refused(why) => assert!(why.contains("Live") && why.contains("Édition"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(bench.show.surfaces[0].shape, shape, "nothing moved");
    assert_eq!(bench.history.next_undo(), Some("Déplacer la surface"), "the step waits for Édition");
    bench.show.mode = Mode::Edit;
    assert!(done(&bench.undo()));
}

#[test]
fn a_running_cue_is_never_taken_away() {
    let mut bench = Bench::demo();
    bench.show.focus = Focus::Fixtures;
    bench.show.selection = [0].into_iter().collect();
    bench.show.new_cue_from_selection();
    bench.look();
    let cue = bench.show.cues.len() - 1;
    bench.show.toggle_cue(cue);
    assert!(matches!(bench.undo(), Answer::Refused(why) if why.contains("joue")));
    assert_eq!(bench.show.cues.len(), cue + 1);
    bench.show.toggle_cue(cue);
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.cues.len(), cue);
}

#[test]
fn undoing_enregistrer_gives_back_the_scene_that_ran() {
    let mut bench = Bench::demo();
    bench.show.launch_scene(0);
    bench.show.scenes[0].timeline.lanes.clear();
    bench.look();
    bench.show.store_scene();
    bench.look();
    assert_eq!(bench.show.current_scene, Some(5));
    assert!(done(&bench.undo()));
    assert_eq!(bench.show.current_scene, Some(0), "Go goes on from it");
    assert!(done(&bench.redo()));
    assert_eq!(bench.show.current_scene, Some(5));
}

#[test]
fn a_layer_moved_back_keeps_what_each_surface_plays() {
    let mut bench = Bench::demo();
    crate::surfaces::move_layer(&mut bench.show, 0, 1);
    bench.look();
    bench.show.launch_scene(2);
    let media = |show: &Show, name: &str| {
        let i = show.surfaces.iter().position(|s| s.name == name).unwrap();
        show.live.get(Setting::SurfaceMedia(i)).cloned()
    };
    let (screen, wall) = (media(&bench.show, "Écran central"), media(&bench.show, "Mur gauche"));
    assert!(done(&bench.undo()));
    assert_eq!(bench.history.next_redo(), Some("Ordre des calques"));
    assert_eq!((media(&bench.show, "Écran central"), media(&bench.show, "Mur gauche")), (screen, wall), "the scene launched plays on each surface as before");
    assert_eq!(bench.show.surfaces[0].name, "Écran central");
}

#[test]
fn a_name_typed_then_a_slider_are_two_steps() {
    let mut bench = Bench::demo();
    bench.show.surfaces[0].name = "Écran".to_owned();
    // The press that leaves the field: the show is kept aside first.
    bench.history.keep_aside(&mut bench.show, &mut bench.patch, &[]);
    bench.show.set_by_hand(Setting::SurfaceOpacity(0), Value::Number(0.5));
    bench.history.field_left(&mut bench.show, &mut bench.patch, &[]);
    assert_eq!(bench.history.next_undo(), Some("Nom de la surface"));
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Opacité"));
}

#[test]
fn an_output_goes_back_to_its_screen_found_by_name() {
    use crate::output_window::Monitor;
    use crate::outputs::Destination;
    let screen = |name: &str| Monitor { name: name.to_owned(), width: 1920, height: 1080, primary: name == "Portable", refresh_hz: 60.0 };
    let (before, after) = (vec![screen("Portable"), screen("EPSON")], vec![screen("EPSON"), screen("Portable")]);
    let mut bench = Bench::demo();
    bench.history = History::new(&mut bench.show, &bench.patch, &before);
    bench.show.outputs[1].destination = Destination::Monitor(1);
    assert!(bench.history.look(&mut bench.show, &mut bench.patch, &before));
    bench.show.outputs[1].destination = Destination::Window;
    assert!(bench.history.look(&mut bench.show, &mut bench.patch, &before));
    assert_eq!(bench.history.next_undo(), Some("Écran de la sortie"));
    // The system numbers the screens the other way now.
    crate::output_window::follow_screens(&before, &after, &mut bench.show.outputs);
    bench.history.screens_listed(&bench.show, &after);
    assert!(!bench.history.look(&mut bench.show, &mut bench.patch, &after), "following screens is not a step");
    assert!(done(&bench.history.undo(&mut bench.show, &mut bench.patch, &after)));
    assert_eq!(bench.show.outputs[1].destination, Destination::Monitor(0), "EPSON, wherever it is");
    assert!(done(&bench.history.undo(&mut bench.show, &mut bench.patch, &after)));
    assert_eq!(bench.show.outputs[1].destination, Destination::Preview);
    // Redone with the projector unplugged: it waits for it, and says so.
    let alone = vec![screen("Portable")];
    match bench.history.redo(&mut bench.show, &mut bench.patch, &alone) {
        Answer::Done { notes, .. } => assert!(notes.iter().any(|n| n.contains("EPSON")), "{notes:?}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(bench.show.outputs[1].awaited_screen.as_ref().map(|s| s.name.as_str()), Some("EPSON"));
}

#[test]
fn undoing_leaves_the_videos_playing_where_they_are() {
    use crate::video_play::Viewer;
    use crate::video_settings::VideoKey;
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let quad = crate::surfaces::Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(4.0, 0.0), Pos2::new(4.0, 3.0), Pos2::new(0.0, 3.0)]);
    show.add_surface(crate::surfaces::Surface::new("Mur", quad.clone()));
    show.add_surface(crate::surfaces::Surface::new("Sol", quad));
    for (surface, name) in ["un.mov", "deux.mov"].into_iter().enumerate() {
        show.library.push(crate::media::from_file(Path::new(name)).unwrap());
        let clip = sl_video::ClipInfo { reader: sl_video::Reader::Hap, codec: "HAP".to_owned(), size: (64, 48), duration: Some(100.0), frames: Some(2500), rate: sl_video::Rate::USUAL, missing_frames: 0, edit_list_ignored: false, alpha: false, rgba: false };
        show.videos.note_clip(Path::new(name), clip);
        show.set_surface_media(surface, show.library.len() - 1);
    }
    show.update(0.0);
    let mut patch = sl_show::Show::new();
    let mut history = History::new(&mut show, &patch, &[]);
    let at = |show: &Show, name: &str| {
        let surface = show.surfaces.iter().position(|s| s.name == name).unwrap();
        let showing = show.videos.showing(Viewer::Surface(surface)).unwrap();
        (showing.path.to_path_buf(), showing.want.head.time)
    };
    crate::surfaces::move_layer(&mut show, 0, 1);
    assert!(history.look(&mut show, &mut patch, &[]));
    show.update(2.0);
    assert!(done(&history.undo(&mut show, &mut patch, &[])));
    show.update(3.0);
    let (wall, floor) = (at(&show, "Mur"), at(&show, "Sol"));
    assert_eq!(wall.0, Path::new("un.mov"), "each surface keeps its video");
    assert!((wall.1 - 3.0).abs() < 1e-6 && (floor.1 - 3.0).abs() < 1e-6, "and its instant: {wall:?} {floor:?}");
    // A playback setting is a step; undoing it does not restart the video.
    show.set_by_hand(Setting::SurfaceVideo(0, VideoKey::Speed), Value::Number(0.5));
    assert!(history.look(&mut show, &mut patch, &[]));
    assert_eq!(history.next_undo(), Some("Vitesse"));
    show.update(4.0);
    let before = at(&show, "Mur").1;
    assert!(done(&history.undo(&mut show, &mut patch, &[])));
    assert!(!show.live.contains(Setting::SurfaceVideo(0, VideoKey::Speed)));
    show.update(4.5);
    assert!(at(&show, "Mur").1 > before, "it goes on from where it was: {} after {before}", at(&show, "Mur").1);
}

#[test]
fn a_new_show_has_nothing_to_undo() {
    let mut bench = Bench::demo();
    bench.show.notes.push('x');
    bench.look();
    bench.history = History::new(&mut bench.show, &bench.patch, &[]);
    assert_eq!((bench.history.next_undo(), bench.history.next_redo()), (None, None));
}

#[test]
fn media_from_the_materials_folder_are_not_a_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut show = Show::empty(dir.path());
    let mut patch = sl_show::Show::new();
    let mut history = History::new(&mut show, &patch, &[]);
    std::fs::write(dir.path().join("vague.fs"), crate::builtin_shaders::TEMPLATE).unwrap();
    show.reload_user_materials();
    history.library_read(&show);
    assert!(!history.look(&mut show, &mut patch, &[]));
    // « Nouveau matériau »: the file is written, it comes from the disk.
    show.new_user_material().unwrap();
    assert!(!history.look(&mut show, &mut patch, &[]), "{:?}", history.next_undo());
}

#[test]
fn a_media_added_stays_when_others_came_after_it() {
    let mut bench = Bench::demo();
    bench.show.duplicate_media(2);
    bench.look();
    let count = bench.show.library.len();
    // A file of the materials folder joins meanwhile (read from the disk).
    let from_disk = bench.show.library[3].clone();
    bench.show.library.push(from_disk);
    bench.history.library_read(&bench.show);
    match bench.undo() {
        Answer::Done { notes, .. } => assert!(notes.iter().any(|n| n.contains("reste dans la bibliothèque")), "{notes:?}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(bench.show.library.len(), count + 1, "nothing changed places");
    assert!(done(&bench.redo()));
    assert_eq!(bench.show.library.len(), count + 1);
}

#[test]
fn every_part_of_the_canvas_file_is_known_to_the_history() {
    // A new saved field must be undone by the history, or said here to be
    // playing (master, tempo) or not the history's (the format, the old
    // MIDI list, the Palettes panel's choices `tiles`: how heads hang and
    // the movements' size, never a step): add it to the history's
    // snapshot, then here.
    let mut bench = Bench::demo();
    // Written only when a type has limits of its own.
    bench.show.motion.set("", crate::fixtures::SPOT.name, crate::motion::limits::Limits { speed_fast_end: 1.0, ..crate::motion::limits::Limits::PRUDENT });
    // Written only when there are several, or one renamed.
    bench.show.add_bank();
    let text = crate::document::to_text(&bench.show, &[]).unwrap();
    let canvas: serde_json::Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<&str> = canvas.as_object().unwrap().keys().map(String::as_str).collect();
    let known = ["banks", "bpm", "cues", "elements", "format", "groups", "library", "live", "master", "midi", "midi_map", "motion", "notes", "outputs", "palettes", "scenes", "stage", "surfaces", "tiles"];
    assert_eq!(keys, known);
}

#[test]
fn a_cell_moved_and_a_bank_added_or_deleted_are_undone() {
    let mut bench = Bench::demo();
    let cell = |show: &Show| show.cues[0].cell;
    let before = cell(&bench.show);
    bench.show.toggle_cue(0);
    bench.show.move_cell(crate::model::Clip::Cue(0), 7, 3);
    bench.look();
    let moved = cell(&bench.show);
    assert_eq!(bench.history.next_undo(), Some("Case de la cue"));
    bench.show.mode = Mode::Live;
    assert!(done(&bench.undo()), "a running cue's place is not what plays");
    assert_eq!(cell(&bench.show), before);
    assert!(done(&bench.redo()));
    assert_eq!(cell(&bench.show), moved);

    bench.show.add_bank();
    bench.show.add_bank();
    bench.show.move_to_bank(crate::model::Clip::Scene(2), 2);
    bench.look();
    assert_eq!(bench.history.next_undo(), Some("Nouvelle banque"));
    bench.show.delete_bank(1);
    bench.look();
    assert_eq!(bench.history.next_undo(), Some("Supprimer la banque"));
    assert_eq!(bench.show.bank_scenes(1), vec![2]);
    assert!(done(&bench.undo()));
    assert_eq!((bench.show.banks.len(), bench.show.bank_scenes(2)), (3, vec![2]));
    assert!(done(&bench.undo()));
    assert_eq!((bench.show.banks.len(), bench.show.bank_scenes(0).len()), (1, 5));
}
