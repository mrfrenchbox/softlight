//! Deleting fixtures with their patch, on the demonstration show with
//! patched bars: one undo step that puts back exactly what was saved, the
//! DMX of the fixtures left unchanged, Live and padlocks refusing.

use std::path::Path;

use sl_show::{Address, Fixture, FixtureId, Position, builtin};

use super::*;
use crate::history::{Answer, History};
use crate::model::{Kind, Mode};
use crate::patch_bridge::{Buffers, GroupChoice, add};
use crate::pixel_map::Sampled;
use crate::state::{Setting, Value};

/// The demo show, `count` patched RGB bars after its own fixtures, and a
/// new history.
struct Bench {
    show: Show,
    patch: sl_show::Show,
    history: History,
}

fn bars(count: u32) -> Vec<Fixture> {
    (1..=count)
        .map(|id| {
            let channel = u16::try_from((id - 1) * 3 + 1).unwrap_or(1);
            Fixture { id: FixtureId(id), name: format!("Barre patchée {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() }
        })
        .collect()
}

impl Bench {
    fn new() -> Self {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        add(&mut show, &mut patch, bars(4), Kind::LedBar, &GroupChoice::New("Barres patchées".to_owned())).unwrap();
        show.update(0.0);
        let history = History::new(&mut show, &patch, &[]);
        Self { show, patch, history }
    }

    /// The canvas as saved, and the patch.
    fn saved(&mut self) -> (String, sl_show::ShowData) {
        crate::real_types::sync(&mut self.show, &self.patch);
        crate::patch_bridge::sync_addresses(&mut self.show, &self.patch);
        (crate::document::to_text(&self.show, &[]).unwrap(), self.patch.data())
    }

    /// The patched bars' canvas numbers.
    fn patched(&self) -> Vec<usize> {
        (0..self.show.elements.len()).filter(|i| self.show.elements[*i].fixture.is_some()).collect()
    }

    fn delete(&mut self, indices: &[usize]) -> Result<String, String> {
        let done = delete(&mut self.show, &mut self.patch, indices);
        self.history.look(&mut self.show, &mut self.patch, &[]);
        done
    }

    fn undo(&mut self) -> Answer {
        self.history.undo(&mut self.show, &mut self.patch, &[])
    }

    fn redo(&mut self) -> Answer {
        self.history.redo(&mut self.show, &mut self.patch, &[])
    }

    /// The DMX the canvas gives now.
    fn dmx(&mut self) -> sl_engine::Frames {
        self.show.update(1.0);
        crate::real_types::sync(&mut self.show, &self.patch);
        crate::patch_bridge::frames(&self.show, &self.patch, &Sampled::default(), &mut Buffers::default())
    }
}

fn done(answer: &Answer) -> bool {
    matches!(answer, Answer::Done { .. })
}

#[test]
fn one_undo_puts_back_exactly_what_was_deleted() {
    let last = Bench::new().show.elements.len() - 1;
    let patched = Bench::new().patched();
    let cases: Vec<Vec<usize>> = vec![vec![0], vec![12], vec![last], vec![0, 7, patched[1], last], patched.clone()];
    for gone in cases {
        let mut bench = Bench::new();
        bench.show.set_by_hand(Setting::FixtureIntensity(patched[2]), Value::Number(0.6));
        bench.history.look(&mut bench.show, &mut bench.patch, &[]);
        let held = |b: &Bench, name: &str| b.show.elements.iter().position(|e| e.name == name).is_some_and(|i| b.show.held_by_hand(Setting::FixtureIntensity(i)));
        let held_name = bench.show.elements[patched[2]].name.clone();
        let before = bench.saved();
        let line = bench.delete(&gone).unwrap();
        assert!(line.contains("supprimé") && line.contains("Ctrl+Z"), "{line}");
        let after = bench.saved();
        assert_eq!(bench.show.elements.len(), 30 - gone.len(), "{gone:?}");
        let label = bench.history.next_undo().unwrap_or_default().to_owned();
        assert!(label.starts_with("Supprimer"), "{gone:?}: one step « {label} »");
        assert!(done(&bench.undo()), "{gone:?}");
        assert_eq!(bench.saved(), before, "{gone:?}: canvas and patch as before");
        assert_eq!(bench.history.next_undo(), Some("Intensité"), "{gone:?}: the deletion was one step");
        assert!(held(&bench, &held_name), "{gone:?}: the hold is back on its fixture");
        assert!(done(&bench.redo()), "{gone:?}");
        assert_eq!(bench.saved(), after, "{gone:?}: deleted again");
    }
}

#[test]
fn the_fixtures_left_send_the_same_dmx() {
    let mut bench = Bench::new();
    let patched = bench.patched();
    for (k, index) in patched.iter().enumerate() {
        bench.show.live.set(Setting::FixtureIntensity(*index), Value::Number(1.0));
        let level = u8::try_from(40 * (k + 1)).unwrap();
        bench.show.live.set(Setting::FixtureColor(*index), Value::Color(egui::Color32::from_rgb(level, 255 - level, 7)));
    }
    let before = bench.dmx().universes.remove(0).levels;
    // A demo fixture before them and the second patched bar.
    bench.delete(&[3, patched[1]]).unwrap();
    let after = bench.dmx().universes.remove(0).levels;
    for channel in (1..=12).filter(|c| !(4..=6).contains(c)) {
        assert_eq!(after.get(channel), before.get(channel), "channel {channel}");
    }
    assert!((4..=6).all(|c| after.get(c) == Ok(0)), "the deleted bar is no longer sent");
    assert!(bench.patch.patch().fixture(FixtureId(2)).is_none(), "out of the patch too");
}

#[test]
fn live_refuses_and_nothing_changes() {
    let mut bench = Bench::new();
    bench.show.mode = Mode::Live;
    let before = bench.saved();
    let why = bench.delete(&[0]).unwrap_err();
    assert!(why.contains("Live") && why.contains("Édition"), "{why}");
    assert_eq!(bench.saved(), before);
}

#[test]
fn a_padlock_refuses_and_nothing_changes() {
    let mut bench = Bench::new();
    bench.show.elements[2].locked = true;
    let before = bench.saved();
    let why = bench.delete(&[1, 2]).unwrap_err();
    assert!(why.contains("verrouillé") && why.contains(&bench.show.elements[2].name), "{why}");
    assert_eq!(bench.saved(), before);
    // A group's padlock counts too.
    bench.show.elements[2].locked = false;
    let group = bench.show.groups.iter().position(|g| g.members.contains(&crate::model::Member::Fixture(5))).unwrap();
    bench.show.groups[group].locked = true;
    assert!(bench.delete(&[5]).is_err());
}

#[test]
fn a_fixture_already_out_of_the_patch_is_deleted_from_the_plan() {
    let mut bench = Bench::new();
    let bar = bench.patched()[0];
    bench.patch.apply(sl_show::Command::RemoveFixture(FixtureId(1))).unwrap();
    bench.history.look(&mut bench.show, &mut bench.patch, &[]);
    let count = bench.show.elements.len();
    assert!(bench.delete(&[bar]).is_ok());
    assert_eq!(bench.show.elements.len(), count - 1);
}

#[test]
fn the_question_names_one_fixture_or_counts_them() {
    assert_eq!(question(&["Spot 1".to_owned()]), "Supprimer le projecteur « Spot 1 » ?");
    assert_eq!(question(&["A".to_owned(), "B".to_owned(), "C".to_owned()]), "Supprimer 3 projecteurs ?");
    assert_eq!(done_message(3), "3 projecteurs supprimés (Ctrl+Z pour annuler)");
}
