use std::path::Path;

use egui::Vec2;
use sl_library::ranges;
use sl_show::fixture_type::Resolution;
use sl_show::{Address, Attribute, Command, Fixture, FixtureId, Position, builtin};

use super::*;
use crate::off_screen;

fn at(row: usize) -> Place {
    Place { pixel: false, row }
}

fn par() -> FixtureType {
    FixtureType { manufacturer: "Marque".to_owned(), name: "PAR 18".to_owned(), ..builtin::types()[builtin::RGB].clone() }
}

/// A show with `par` in its types, and one fixture of it at 1.10.
fn stage() -> (Show, sl_show::Show, usize) {
    let show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(par())).unwrap();
    let index = patch.patch().types.len() - 1;
    let address = Some(Address { universe: 1, channel: 10 });
    patch.apply(Command::AddFixture(Fixture { id: FixtureId(1), name: "PAR".to_owned(), fixture_type: index, mode: 0, address, position: Position::default() })).unwrap();
    (show, patch, index)
}

fn opened(patch: &sl_show::Show, index: usize) -> Open {
    let t = &patch.patch().types[index];
    Open::new(Draft::of(t, false, sl_gdtf::motion::Motion::default()), Origin { in_show: Some((index, t.manufacturer.clone(), t.name.clone())), file: None })
}

#[test]
fn a_type_corrected_stays_under_its_fixtures() {
    let (mut show, mut patch, index) = stage();
    let mut open = opened(&patch, index);
    open.draft.modes.insert(0, DraftMode { name: "Long".to_owned(), was: None, ..open.draft.modes[0].clone() });
    open.draft.modes[0].add(None, &Attribute::Dimmer);
    open.draft.name = "PAR 18 RGB".to_owned();
    let put = in_show::put(&mut open, &mut show, &mut patch).unwrap();
    assert_eq!(put.add, None);
    let kept = patch.patch().fixture(FixtureId(1)).unwrap();
    assert_eq!((kept.fixture_type, kept.mode, kept.address.map(|a| a.channel)), (index, 1, Some(10)), "its mode is the second one now");
    assert_eq!(patch.patch().types[index].name, "PAR 18 RGB");
    assert!(!open.changed());
    // Its mode taken away: refused, nothing changes.
    let revision = patch.revision();
    open.draft.modes.remove(1);
    let why = in_show::put(&mut open, &mut show, &mut patch).unwrap_err();
    assert!(why.contains("1 projecteur"), "{why}");
    assert_eq!(patch.revision(), revision);
}

#[test]
fn a_correction_undone_then_put_again_keeps_every_fixture_in_its_mode() {
    let (mut show, mut patch, index) = stage();
    let mut two = par();
    two.modes = vec![sl_show::Mode { name: "Court".to_owned(), ..two.modes[0].clone() }, sl_show::Mode { name: "Long".to_owned(), ..two.modes[0].clone() }];
    patch.apply(Command::ReplaceType { index, fixture_type: two, modes: Vec::new() }).unwrap();
    let mut open = opened(&patch, index);
    let before = patch.clone();
    open.draft.modes.swap(0, 1);
    in_show::put(&mut open, &mut show, &mut patch).unwrap();
    let mode = |patch: &sl_show::Show| patch.patch().types[index].modes[patch.patch().fixture(FixtureId(1)).unwrap().mode].name.clone();
    assert_eq!(mode(&patch), "Court");
    // « Annuler », then the same correction again.
    patch = before;
    assert_eq!(mode(&patch), "Court");
    in_show::put(&mut open, &mut show, &mut patch).unwrap();
    assert_eq!(mode(&patch), "Court");
    // And once more with nothing undone.
    open.draft.modes.swap(0, 1);
    in_show::put(&mut open, &mut show, &mut patch).unwrap();
    assert_eq!(mode(&patch), "Court");
}

#[test]
fn a_new_type_joins_the_show_and_is_offered_to_add() {
    let (mut show, mut patch, _) = stage();
    let mut open = Open::new(Draft::new(), Origin::default());
    open.draft.manufacturer = "Marque".to_owned();
    open.draft.name = "Lyre".to_owned();
    let last = patch.patch().types.len();
    assert_eq!(in_show::put(&mut open, &mut show, &mut patch).unwrap().add, Some(last));
    // Put again: it is that one which is corrected.
    open.draft.modes[0].add(None, &Attribute::Red);
    assert_eq!(in_show::put(&mut open, &mut show, &mut patch).unwrap().add, None);
    assert_eq!((patch.patch().types.len(), patch.patch().types[last].modes[0].footprint()), (last + 1, 2));
}

#[test]
fn a_type_never_takes_another_one_s_place() {
    let (mut show, mut patch, index) = stage();
    // A built-in type is only copied.
    let mut open = Open::new(Draft::of(&builtin::types()[builtin::RGB], false, sl_gdtf::motion::Motion::default()), Origin::default());
    assert!(in_show::put(&mut open, &mut show, &mut patch).unwrap_err().contains("intégré"));
    // The place noted is another type's now: by name instead.
    let mut open = opened(&patch, index);
    open.origin.in_show = Some((builtin::DIMMER, "Marque".to_owned(), "PAR 18".to_owned()));
    in_show::put(&mut open, &mut show, &mut patch).unwrap();
    assert_eq!(open.origin.in_show.as_ref().map(|o| o.0), Some(index));
    // Renamed into another type of the show.
    patch.apply(Command::AddType(FixtureType { name: "Autre".to_owned(), ..par() })).unwrap();
    open.draft.name = "Autre".to_owned();
    assert!(in_show::put(&mut open, &mut show, &mut patch).unwrap_err().contains("déjà un autre"));
    show.mode = crate::model::Mode::Live;
    assert_eq!(in_show::put(&mut open, &mut show, &mut patch), Err(crate::edit_rules::PATCH_LOCKED.to_owned()));
}

#[test]
fn undo_goes_back_one_finished_change_at_a_time() {
    let mut open = Open::new(Draft::new(), Origin::default());
    for name in ["P", "PA", "PAR"] {
        open.draft.name = name.to_owned();
        open.settle(true);
    }
    open.settle(false);
    open.draft.modes[0].add(None, &Attribute::Red);
    open.settle(false);
    open.undo();
    assert_eq!((open.draft.name.as_str(), open.draft.modes[0].count()), ("PAR", 1));
    open.undo();
    assert_eq!((open.draft.name.as_str(), open.steps.len()), ("", 0), "a name typed is one step");
    open.undo();
}

#[test]
fn a_type_saved_keeps_its_file_until_it_is_renamed() {
    let mut open = Open::of_sheet(&Sheet { fixture_type: par(), laser: false, motion: sl_gdtf::motion::Motion::default(), warnings: Vec::new() }, Some(Path::new("biblio/par.gdtf")));
    let replaced = |work: Work| if let Work::Save { replaces, .. } = work { replaces } else { None };
    open.draft.modes[0].add(None, &Attribute::Dimmer);
    assert_eq!(replaced(open.save()), Some(PathBuf::from("biblio/par.gdtf")));
    // Changed again before the library answered: still to save.
    open.draft.modes[0].add(None, &Attribute::Zoom);
    open.saved(PathBuf::from("biblio/par.gdtf"));
    assert!(open.changed());
    open.draft.name = "PAR 20".to_owned();
    assert_eq!(replaced(open.save()), None);
    open.saved(PathBuf::from("biblio/par 20.gdtf"));
    assert!(!open.changed());
}

#[test]
fn a_trial_starts_at_rest_and_follows_its_fixture() {
    let (_, mut patch, index) = stage();
    let mut open = opened(&patch, index);
    assert_eq!(open.trying.test(open.draft.modes.first(), false, patch.patch()), None, "off until asked");
    open.trying = trying::Trying::started(Some(FixtureId(1)));
    let mode = open.draft.modes[0].clone();
    let sent = |open: &mut Open, mode: &DraftMode, patch: &sl_show::Show| open.trying.test(Some(mode), false, patch.patch()).map(|t| (t.address.channel, t.levels));
    assert_eq!(sent(&mut open, &mode, &patch), Some((10, vec![0, 0, 0])));
    open.trying.set(&mode, at(1), 200);
    patch.apply(Command::SetAddress(FixtureId(1), Some(Address { universe: 1, channel: 20 }))).unwrap();
    assert_eq!(sent(&mut open, &mode, &patch), Some((20, vec![0, 200, 0])));
    let mut longer = mode.clone();
    longer.add(None, &Attribute::Dimmer);
    assert_eq!(sent(&mut open, &longer, &patch), Some((20, vec![0; 4])), "not the same channels any more");
    // One fader for every pixel.
    assert!(longer.repeat(0, 1, 3));
    sent(&mut open, &longer, &patch);
    open.trying.set(&longer, Place { pixel: true, row: 1 }, 9);
    assert_eq!(sent(&mut open, &longer, &patch), Some((20, vec![0, 9, 0, 9, 0, 9, 0, 0])));
    patch.apply(Command::SetAddress(FixtureId(1), None)).unwrap();
    assert_eq!(sent(&mut open, &longer, &patch), None);
    assert!(!open.trying.is_on(), "it does not start again by itself");
}

#[test]
fn a_trial_taken_away_never_starts_again_by_itself() {
    let (mut show, mut patch, index) = stage();
    let mut open = opened(&patch, index);
    open.trying = trying::Trying::started(Some(FixtureId(1)));
    let mut editor = FixtureEditor { open: Some(open), ..FixtureEditor::default() };
    let ctx = egui::Context::default();
    let mut frame = |editor: &mut FixtureEditor, show: &mut Show| {
        let mut full = ctx.run_ui(egui::RawInput::default(), |ui| panel(ui, show, editor, &mut Around { patch: &mut patch, dmx_on: true }));
        full.textures_delta.clear();
    };
    frame(&mut editor, &mut show);
    frame(&mut editor, &mut show);
    assert!(show.channel_test.is_some(), "it goes on while its panel is there");
    // Another panel, Live or another show take it away.
    show.channel_test = None;
    frame(&mut editor, &mut show);
    assert_eq!(show.channel_test, None);
    assert!(!editor.open.as_ref().unwrap().trying.is_on());
}

/// A moving head as its manual describes it: a shutter in ranges, a colour
/// wheel in notches.
fn head() -> Draft {
    let mut draft = Draft { manufacturer: "Marque".to_owned(), name: "Lyre 7".to_owned(), ..Draft::new() };
    let mode = &mut draft.modes[0];
    mode.name = "11 canaux".to_owned();
    mode.remove(at(0));
    for name in ["Pan", "Tilt", "PositionMSpeed", "Dimmer", "Shutter1", "Color1", "Gobo1", "Gobo1Pos", "NoFeature"] {
        let place = mode.add(None, &Attribute::Dimmer);
        mode.set_attribute(place, name);
    }
    mode.set_fine(at(0), true);
    mode.set_fine(at(2), true);
    let strobe = |f: &mut sl_show::functions::Function| {
        f.attribute = "Shutter1Strobe".to_owned();
        f.unit = sl_show::functions::Unit::Frequency;
        f.physical = sl_show::functions::Span::new(1.0, 20.0);
    };
    let shutter = ranges::begin_at(&ranges::split(&ranges::whole("Shutter1", "Fermé"), 0, "Strobe", Resolution::Coarse), 1, 10, Resolution::Coarse);
    let shutter = ranges::with(&shutter, 1, strobe);
    let shutter = ranges::begin_at(&ranges::split(&shutter, 1, "Ouvert", Resolution::Coarse), 2, 200, Resolution::Coarse);
    mode.set_course(at(6), ranges::with(&shutter, 2, |f| (f.attribute, f.unit) = ("Shutter1".to_owned(), sl_show::functions::Unit::None)));
    let line = mode.line_mut(at(7)).unwrap();
    line.functions = ranges::even_notches(&ranges::whole("Color1", "Couleurs"), 0, 8, |n| ["Blanc", "Rouge", "Orange", "Jaune", "Vert", "Bleu", "Rose", "Cyan"][usize::from(n) - 1].to_owned(), Resolution::Coarse);
    for (notch, color) in [[255; 3], [255, 0, 0], [255, 140, 0], [255, 230, 0], [0, 200, 0]].into_iter().enumerate() {
        draft.set_color(0, at(7), 0, notch, color);
    }
    draft
}

#[test]
fn images_of_the_fixture_editor() {
    let (mut show, mut patch, _) = stage();
    let size = Vec2::new(1500.0, 420.0);
    let mut picture = |name: &str, editor: &mut FixtureEditor, dmx_on: bool| {
        off_screen::picture(name, size, &[], |ui| panel(ui, &mut show, editor, &mut Around { patch: &mut patch, dmx_on }));
    };
    let sheet = |name: &str, pack: Option<&str>| sl_library::pack::Found {
        path: PathBuf::from(format!("{name}.gdtf")),
        pack: pack.map(|p| sl_library::pack::Card { name: p.to_owned(), tested: true, ..sl_library::pack::Card::default() }),
        sheet: Sheet { fixture_type: FixtureType { name: name.to_owned(), ..par() }, laser: false, motion: sl_gdtf::motion::Motion::default(), warnings: Vec::new() },
    };
    let mut editor = FixtureEditor { library: FixtureLibrary::of(vec![sheet("PAR 20", None), sheet("Barre 24", Some("Pack des amis"))]), ..FixtureEditor::default() };
    picture("editeur-etagere", &mut editor, false);
    editor.shelf.prepare();
    picture("editeur-pack", &mut editor, false);
    let mut open = Open::new(head(), Origin::default());
    course::choose(&mut open, at(6));
    editor.open = Some(open);
    picture("editeur-obturateur", &mut editor, false);
    if let Some(open) = &mut editor.open {
        open.trying = trying::Trying::started(Some(FixtureId(1)));
        course::choose(open, at(7));
    }
    picture("editeur-essai-couleurs", &mut editor, true);
    let mut bar = Draft::of(&builtin::types()[builtin::LED_BAR_RGB_16], false, sl_gdtf::motion::Motion::default());
    shelf::copy(&mut bar);
    editor.open = Some(Open::new(bar, Origin::default()));
    picture("editeur-barre", &mut editor, true);
}
