//! The map of a universe: who takes each channel, what a click selects,
//! which universe it shows.

use super::*;
use crate::fixture_change::tests::bars_at;
use crate::history::tests::Bench;
use crate::history::tests::screen::Screen;
use crate::model::Focus;
use egui::Modifiers;
use sl_show::{Command, Fixture, FixtureId, Position, builtin};

/// A bar of 3 channels at `channel` of `universe`.
fn bar(id: u32, universe: u16, channel: u16) -> Fixture {
    Fixture { id: FixtureId(id), name: format!("Barre {id}"), fixture_type: builtin::RGB, mode: 0, address: Some(Address { universe, channel }), position: Position::default() }
}

/// A patch holding these as they are, checked against nothing.
fn patch_of(fixtures: Vec<Fixture>) -> Patch {
    Patch { types: builtin::types(), fixtures }
}

/// The runs of universe 1: first channel, last, who is there.
fn runs_of(patch: &Patch) -> Vec<(u16, u16, Vec<usize>)> {
    runs(patch, 1).into_iter().map(|r| (r.first, r.last, r.holders)).collect()
}

/// The map alone over bars of universe 1 at these channels, numbered from
/// 11 (`bars_at`), the patch changed by `changed`.
fn map_of(channels: &[u16], changed: impl FnOnce(&mut Bench)) -> Screen {
    let mut bench = bars_at(channels);
    changed(&mut bench);
    let mut state = MapState::default();
    Screen::new(bench, Vec2::new(1300.0, 300.0), move |ui, bench| {
        let plan = super::super::on_plan(&bench.show);
        universe_map(ui, &mut bench.show, bench.patch.patch(), &plan, &mut state);
    })
}

/// As a show written elsewhere can be: no address refused.
fn unchecked(bench: &mut Bench, change: impl FnOnce(&mut Vec<Fixture>)) {
    let mut data = bench.patch.data();
    change(&mut data.patch.fixtures);
    bench.patch = sl_show::Show::from_data(data);
}

/// The plan's fixtures selected.
fn selected(screen: &Screen) -> Vec<usize> {
    let show = &screen.bench.show;
    (0..show.elements.len()).filter(|i| show.is_selected(*i)).collect()
}

#[test]
fn a_universe_is_cut_where_a_fixture_starts_or_ends() {
    let pixels = Fixture { fixture_type: builtin::LED_BAR_RGB_16, ..bar(3, 1, 10) };
    let patch = patch_of(vec![bar(2, 1, 4), bar(1, 1, 1), pixels, bar(4, 2, 7), Fixture { address: None, ..bar(5, 1, 1) }]);
    assert_eq!(runs_of(&patch), [(1, 3, vec![1]), (4, 6, vec![0]), (7, 9, vec![]), (10, 57, vec![2]), (58, 512, vec![])]);
    assert_eq!(runs_of(&patch_of(Vec::new())), [(1, 512, vec![])]);
    assert_eq!(runs_of(&patch_of(vec![bar(1, 1, 510)])), [(1, 509, vec![]), (510, 512, vec![0])]);
}

#[test]
fn channels_several_fixtures_take_are_a_run_of_their_own() {
    let patch = patch_of(vec![bar(1, 1, 1), bar(2, 1, 3)]);
    assert_eq!(runs_of(&patch), [(1, 2, vec![0]), (3, 3, vec![0, 1]), (4, 5, vec![1]), (6, 512, vec![])]);
    assert_eq!(runs_of(&patch_of(vec![bar(1, 1, 1), bar(2, 1, 1)])), [(1, 3, vec![0, 1]), (4, 512, vec![])]);
}

#[test]
fn a_broken_address_never_leaves_the_universe() {
    let broken = Fixture { fixture_type: 999, ..bar(4, 1, 9) };
    let patch = patch_of(vec![bar(1, 1, 511), bar(2, 1, 0), bar(3, 1, u16::MAX), broken]);
    assert_eq!(runs_of(&patch), [(1, 2, vec![1]), (3, 8, vec![]), (9, 9, vec![3]), (10, 510, vec![]), (511, 512, vec![0])]);
}

#[test]
fn a_run_is_drawn_on_each_row_it_crosses() {
    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 160.0));
    let run = |first, last| Run { first, last, holders: Vec::new() };
    let of = |first, last| pieces(area, &run(first, last)).iter().map(|r| (r.min, r.max)).collect::<Vec<_>>();
    assert_eq!(of(1, 64), [(Pos2::ZERO, Pos2::new(640.0, 20.0))]);
    assert_eq!(of(60, 66), [(Pos2::new(590.0, 0.0), Pos2::new(640.0, 20.0)), (Pos2::new(0.0, 20.0), Pos2::new(20.0, 40.0))]);
    assert_eq!(of(512, 512), [(Pos2::new(630.0, 140.0), Pos2::new(640.0, 160.0))]);
    assert_eq!(of(1, 512).len(), 8);
}

#[test]
fn a_channel_says_who_takes_it_or_how_much_room_is_there() {
    let patch = patch_of(vec![bar(1, 1, 1), bar(2, 1, 3), bar(3, 1, 10)]);
    let said = |channel: u16| says(&patch, runs(&patch, 1).iter().find(|r| (r.first..=r.last).contains(&channel)).unwrap(), channel);
    assert_eq!(said(2), "Canal 2 : Barre 1");
    assert_eq!(said(3), "Canal 3 : Barre 1, Barre 2 (sur les mêmes canaux)");
    assert_eq!(said(8), "Canal 8 : libre (6 → 9, 4 canaux)");
}

#[test]
fn a_block_is_coloured_by_what_matters_most() {
    let mut bench = bars_at(&[1, 4, 7]);
    bench.patch.apply(Command::AddFixture(bar(30, 1, 20))).unwrap();
    unchecked(&mut bench, |fixtures| fixtures[2].address = fixtures[1].address);
    let colours = |bench: &Bench| {
        let (plan, patch) = (super::super::on_plan(&bench.show), bench.patch.patch());
        runs(patch, 1).iter().filter(|r| !r.holders.is_empty()).map(|r| colour(&bench.show, &plan, patch, r).0).collect::<Vec<_>>()
    };
    assert_eq!(colours(&bench), [FIXED, theme::DANGER, ON_NO_PLAN]);
    let [first, second] = [11, 12].map(|id| bench.element(id));
    bench.show.elements[first].kind = Kind::MovingHead;
    assert_eq!(colours(&bench), [MOVING, theme::DANGER, ON_NO_PLAN]);
    bench.show.click_fixtures(&[first, second], false);
    assert_eq!(colours(&bench), [theme::ACCENT, theme::DANGER, ON_NO_PLAN], "a clash is said even when selected");
}

#[test]
fn a_block_too_narrow_for_the_name_says_the_number() {
    let mut map = map_of(&[1, 4, 7], |bench| {
        unchecked(bench, |fixtures| {
            fixtures[1].name = "Barre du fond de scène".to_owned();
            fixtures[2].address = Some(Address { universe: 1, channel: 6 });
        });
    });
    let texts = map.texts();
    for text in ["Barre 11", "12", "13"] {
        assert!(texts.iter().any(|t| t == text), "« {text} » in {texts:?}");
    }
    assert!(!texts.iter().any(|t| t.contains("fond de scène")), "never cut, nor over the next block");
    assert!(texts.iter().any(|t| t == icon::WARNING), "one channel for two: only the sign fits");
}

#[test]
fn the_title_counts_the_channels_taken() {
    assert!(map_of(&[1, 4, 7], |_| {}).says("Univers 1 : 9 canaux pris sur 512"));
    let clash = |bench: &mut Bench| unchecked(bench, |fixtures| fixtures[1].address = Some(Address { universe: 1, channel: 3 }));
    assert!(map_of(&[1, 4], clash).says("Univers 1 : 5 canaux pris sur 512"), "a channel two take counts once");
    let unpatched = |bench: &mut Bench| unchecked(bench, |fixtures| fixtures[0].address = None);
    assert!(map_of(&[1], unpatched).says("Univers 1 : 0 canal pris sur 512"));
}

#[test]
fn a_click_on_a_block_selects_its_fixture_everywhere() {
    let mut map = map_of(&[1, 4, 7], |_| {});
    let [a, b, c] = [11, 12, 13].map(|id| map.bench.element(id));
    let step = |map: &Screen| map.bench.history.next_undo().map(str::to_owned);
    let before = step(&map);
    map.bench.show.focus = Focus::Surface(0);
    map.click("Barre 12");
    assert_eq!(selected(&map), [b]);
    map.click_with("Barre 11", Modifiers::COMMAND);
    assert_eq!(selected(&map), [a, b]);
    map.click("Barre 13");
    assert_eq!(selected(&map), [c]);
    // The last row is free: a click there changes nothing.
    let (_, last_row) = crate::off_screen::texts_in(&map.frame(Vec::new())).into_iter().find(|(text, _)| text == "449").unwrap();
    map.click_at(last_row.right_center() + Vec2::new(60.0, 0.0), Modifiers::NONE);
    assert_eq!(selected(&map), [c]);
    assert_eq!(step(&map), before, "choosing is nothing to undo");
}

#[test]
fn a_click_where_two_clash_selects_both() {
    // 12 on the very channels of 11.
    let mut map = map_of(&[1, 4], |bench| unchecked(bench, |fixtures| fixtures[1].address = fixtures[0].address));
    let both = [11, 12].map(|id| map.bench.element(id));
    map.click(&format!("{} 11, 12", icon::WARNING));
    assert_eq!(selected(&map), both, "their card offers to put them one after the other");
}

#[test]
fn a_fixture_on_no_plan_is_shown_but_not_selected() {
    let mut map = map_of(&[1], |bench| bench.patch.apply(Command::AddFixture(bar(30, 1, 7))).unwrap());
    let first = map.bench.element(11);
    map.click("Barre 11");
    map.click("Barre 30");
    assert_eq!(selected(&map), [first]);
}

#[test]
fn the_map_goes_to_the_universe_of_what_is_selected() {
    let mut map = map_of(&[1, 4, 7], |bench| {
        for (id, universe) in [(12, 3), (13, 5)] {
            bench.patch.apply(Command::SetAddress(FixtureId(id), Some(Address { universe, channel: 1 }))).unwrap();
        }
    });
    assert!(map.says("Univers 1 :"), "the first one used");
    map.select(&[12]);
    assert!(map.says("Univers 3 :"));
    // Another one picked by hand stays, until something else is selected.
    map.click("U5");
    assert!(map.says("Univers 5 :"));
    map.select(&[11, 13]);
    assert!(map.says("Univers 5 :"), "one of them is there");
    map.select(&[11]);
    assert!(map.says("Univers 1 :"));
    // The universe shown is emptied: the first one still used.
    map.click("U5");
    map.bench.patch.apply(Command::SetAddress(FixtureId(13), None)).unwrap();
    assert!(map.says("Univers 1 :") && !map.says("U5"));
}
