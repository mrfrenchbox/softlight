//! Names, modes and addresses changed under fixtures of the plan: what is
//! refused, what the question says, and one step of the history each.

use super::*;
use crate::history::tests::{Bench, done};
use crate::model::{Kind, Mode};
use crate::patch_bridge::{GroupChoice, add};
use sl_show::{Position, builtin};

/// Modes of the built-in LED bars.
const PIXELS: usize = 0;
const ONE_COLOUR: usize = 2;

fn at(universe: u16, channel: u16) -> Address {
    Address { universe, channel }
}

/// The demonstration show and 16-pixel bars « Une couleur » (3 channels),
/// numbered from 11, at these channels of universe 1.
pub fn bars_at(channels: &[u16]) -> Bench {
    let mut bench = Bench::with_bars(0);
    let bars = channels.iter().zip(11..).map(|(channel, id)| Fixture { id: FixtureId(id), name: format!("Barre {id}"), fixture_type: builtin::LED_BAR_RGB_16, mode: ONE_COLOUR, address: Some(at(1, *channel)), position: Position::default() });
    add(&mut bench.show, &mut bench.patch, bars.collect(), Kind::LedBar, &GroupChoice::New("Barres".to_owned())).unwrap();
    bench.look();
    bench
}

fn fixture(bench: &Bench, id: u32) -> &Fixture {
    bench.patch.patch().fixture(FixtureId(id)).unwrap()
}

/// The plan's fixture driving patch fixture `id`.
pub fn element(bench: &Bench, id: u32) -> usize {
    bench.show.elements.iter().position(|e| e.fixture == Some(id)).unwrap()
}

/// What was asked of these fixtures.
fn wanted(ids: &[u32], mode: Option<usize>, start: Option<Address>) -> Wanted {
    Wanted { fixtures: ids.iter().copied().map(FixtureId).collect(), mode, start }
}

impl Bench {
    fn change(&mut self, wanted: &Wanted) -> Result<(), Refusal> {
        super::change(&mut self.show, &mut self.patch, wanted)
    }
}

#[test]
fn a_name_changes_on_the_plan_and_in_the_patch_in_one_step() {
    let mut bench = bars_at(&[1, 4]);
    let bar = element(&bench, 12);
    rename(&mut bench.show, &mut bench.patch, bar, "  Cour haut ");
    assert_eq!((bench.show.elements[bar].name.as_str(), fixture(&bench, 12).name.as_str()), ("Cour haut", "Cour haut"));
    assert!(bench.look() && !bench.look());
    assert_eq!(bench.history.next_undo(), Some("Nom du projecteur"));
    assert!(done(&bench.undo()));
    assert_eq!((bench.show.elements[bar].name.as_str(), fixture(&bench, 12).name.as_str()), ("Barre 12", "Barre 12"));
}

#[test]
fn a_name_is_bounded_never_empty_and_kept_in_live() {
    let mut bench = bars_at(&[1]);
    let (bar, revision) = (element(&bench, 11), bench.patch.revision());
    rename(&mut bench.show, &mut bench.patch, bar, "   ");
    rename(&mut bench.show, &mut bench.patch, bar, "Barre 11");
    rename(&mut bench.show, &mut bench.patch, 9999, "Personne");
    bench.show.mode = Mode::Live;
    rename(&mut bench.show, &mut bench.patch, bar, "En plein show");
    assert!(!bench.look() && bench.patch.revision() == revision, "nothing changed");
    bench.show.mode = Mode::Edit;
    rename(&mut bench.show, &mut bench.patch, bar, &"é".repeat(200));
    assert_eq!(fixture(&bench, 11).name.chars().count(), MAX_NAME);
    // « Hors patch »: the plan's name alone.
    rename(&mut bench.show, &mut bench.patch, 0, "Dessin");
    assert_eq!(bench.show.elements[0].name, "Dessin");
}

#[test]
fn a_mode_is_listed_with_what_it_takes() {
    let types = builtin::types();
    let texts = [(builtin::LED_BAR_RGB_16, PIXELS), (builtin::RGB, 0), (builtin::DIMMER, 0)].map(|(ty, mode)| mode_text(&types[ty].modes[mode]));
    assert_eq!(texts[..2], ["Pixels (48 canaux)", "3 canaux"], "a mode named by its count says it once");
    assert!(texts[2].contains("1 canal"), "{}", texts[2]);
}

#[test]
fn a_mode_that_fits_changes_where_the_fixture_is() {
    let mut bench = bars_at(&[100, 200]);
    let bar = element(&bench, 11);
    let before = (bench.show.elements[bar].pos, bench.show.elements[bar].group, bench.show.groups.clone());
    assert_eq!(bench.change(&wanted(&[11], Some(PIXELS), None)), Ok(()));
    assert_eq!((fixture(&bench, 11).mode, fixture(&bench, 11).address), (PIXELS, Some(at(1, 100))));
    assert_eq!((bench.show.elements[bar].pos, bench.show.elements[bar].group, bench.show.groups.clone()), before);
    assert_eq!(bench.show.real_types.of(bar).map(|t| t.channels), Some(48));
    bench.look();
    assert_eq!(bench.history.next_undo(), Some("Mode du projecteur"));
    // Asked again, or in the mode it is in: nothing, not even a step.
    let revision = bench.patch.revision();
    assert_eq!(bench.change(&wanted(&[11], Some(PIXELS), Some(at(1, 100)))), Ok(()));
    assert_eq!(bench.patch.revision(), revision);
}

#[test]
fn a_mode_that_does_not_fit_asks_with_the_first_free_place() {
    let mut bench = bars_at(&[1, 4, 7]);
    let before = bench.saved();
    let refused = bench.change(&wanted(&[12], Some(PIXELS), None)).unwrap_err();
    assert_eq!(refused.why, "« Pixels » prend 48 canaux et chevauche « Barre 13 ». La première place libre est 1.010.");
    assert_eq!(bench.saved(), before, "nothing changed until the answer");
    let instead = refused.instead.unwrap();
    assert_eq!(instead, wanted(&[12], Some(PIXELS), Some(at(1, 10))));
    assert_eq!(bench.change(&instead), Ok(()));
    assert_eq!((fixture(&bench, 12).mode, fixture(&bench, 12).address), (PIXELS, Some(at(1, 10))));
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Mode du projecteur"), "the mode and the place, one step");
    assert!(done(&bench.undo()));
    assert_eq!(bench.saved(), before);
}

#[test]
fn a_mode_running_past_the_universe_goes_to_the_next_free_place() {
    let mut bench = bars_at(&[510]);
    let refused = bench.change(&wanted(&[11], Some(PIXELS), None)).unwrap_err();
    assert_eq!(refused.why, "« Pixels » prend 48 canaux et dépasse le canal 512. La première place libre est 1.001.");
    // Holes of 42 channels: 48 fit only where a bar leaves its own.
    let mut full = bars_at(&[10, 55, 100, 145, 190, 235, 280, 325, 370, 415, 460, 505]);
    let refused = full.change(&wanted(&[11], Some(PIXELS), None)).unwrap_err();
    assert_eq!(refused.instead.and_then(|w| w.start), Some(at(1, 1)));
    let refused = full.change(&wanted(&[11, 13], Some(PIXELS), None)).unwrap_err();
    assert_eq!(refused.instead.and_then(|w| w.start), Some(at(2, 1)), "96 in a row: the next universe");
}

#[test]
fn an_address_taken_says_by_whom_and_where_there_is_room() {
    let mut bench = bars_at(&[1, 33]);
    let refused = bench.change(&wanted(&[11], None, Some(at(1, 32)))).unwrap_err();
    assert_eq!(refused.why, "1.032 chevauche « Barre 12 ». La première place libre est 1.001.");
    let refused = bench.change(&wanted(&[11], None, Some(at(3, 511)))).unwrap_err();
    assert_eq!(refused.why, "3.511 dépasse le canal 512. La première place libre est 3.001.");
    assert_eq!(bench.change(&wanted(&[11], None, Some(at(3, 510)))), Ok(()));
    assert_eq!(fixture(&bench, 11).address, Some(at(3, 510)));
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Adresse DMX"));
}

#[test]
fn several_go_one_after_the_other_even_over_their_own_places() {
    let mut bench = bars_at(&[1, 4, 7, 100]);
    assert_eq!(bench.change(&wanted(&[13, 11, 12], None, Some(at(1, 2)))), Ok(()));
    let places = [13, 11, 12].map(|id| fixture(&bench, id).address);
    assert_eq!(places, [Some(at(1, 2)), Some(at(1, 5)), Some(at(1, 8))], "in the order asked");
    assert!(bench.look());
    assert_eq!(bench.history.next_undo(), Some("Adresses DMX"));
    let refused = bench.change(&wanted(&[11, 12], None, Some(at(1, 95)))).unwrap_err();
    assert_eq!(refused.why, "À partir de 1.095, « Barre 12 » chevauche « Barre 14 ». La première place libre est 1.005.");
    // A mode for several, each where it is, then all in a row.
    let refused = bench.change(&wanted(&[11, 12], Some(PIXELS), None)).unwrap_err();
    assert_eq!(refused.why, "« Pixels » prend 48 canaux : « Barre 12 » chevauche « Barre 11 ». La première place libre est 1.103.");
    assert_eq!(bench.change(&refused.instead.unwrap()), Ok(()));
    assert_eq!([11, 12].map(|id| fixture(&bench, id).address), [Some(at(1, 103)), Some(at(1, 151))]);
}

#[test]
fn a_fixture_without_an_address_changes_mode_and_gets_a_place() {
    let mut bench = bars_at(&[1, 4]);
    bench.patch.apply(Command::SetAddress(FixtureId(12), None)).unwrap();
    assert_eq!(first_place(bench.patch.patch(), &[FixtureId(12)], 1), Some(at(1, 4)));
    assert_eq!(bench.change(&wanted(&[12], Some(PIXELS), None)), Ok(()));
    assert_eq!((fixture(&bench, 12).mode, fixture(&bench, 12).address), (PIXELS, None));
    assert_eq!(first_place(bench.patch.patch(), &[FixtureId(12)], 1), Some(at(1, 4)));
}

#[test]
fn live_and_what_is_not_there_change_nothing() {
    let mut bench = bars_at(&[1]);
    let before = bench.saved();
    bench.show.mode = Mode::Live;
    let refused = bench.change(&wanted(&[11], Some(PIXELS), None)).unwrap_err();
    assert_eq!((refused.why.as_str(), refused.instead), (crate::edit_rules::PATCH_LOCKED, None));
    bench.show.mode = Mode::Edit;
    for nothing in [wanted(&[], Some(PIXELS), Some(at(1, 1))), wanted(&[], None, None)] {
        assert_eq!(bench.change(&nothing), Ok(()));
    }
    for wrong in [wanted(&[11], Some(9), None), wanted(&[404], Some(PIXELS), None), wanted(&[11, 404], None, Some(at(1, 1)))] {
        assert_eq!(bench.change(&wrong).unwrap_err().instead, None, "{wrong:?}");
    }
    assert_eq!(bench.saved(), before);
    assert!(!bench.look());
}
