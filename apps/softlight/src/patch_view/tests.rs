//! The Patch view as it is drawn, frame after frame: one selection with
//! the plan, what each row asks, « Supprimer ».

use super::*;
use crate::fixture_change::tests::bars_at;
use crate::history::tests::screen::Screen;
use crate::history::tests::{Bench, done};
use crate::model::{Focus, Mode, View};
use egui::{Key, Modifiers, Shape, Vec2};
use sl_show::{Fixture, Position, builtin};

/// The crosshair of a row's « Localiser ».
const LOCATE: &str = icon::CROSSHAIR;

/// The Patch view of `bench`, with « Supprimer » served as the window does.
fn view_of(mut bench: Bench) -> Screen {
    bench.show.view = View::Patch;
    let mut state = PatchViewState::default();
    Screen::new(bench, Vec2::new(1400.0, 7000.0), move |ui, bench| {
        patch_view(ui, &mut bench.show, &mut bench.patch, &mut state);
        crate::fixture_delete::serve(ui.ctx(), &mut bench.show, &mut bench.patch, true);
    })
}

/// The same over bars at these channels, numbered from 11 (`bars_at`).
fn view(channels: &[u16]) -> Screen {
    view_of(bars_at(channels))
}

/// The plan's fixtures selected, when the inspector shows them.
fn selected(screen: &Screen) -> Vec<usize> {
    let show = &screen.bench.show;
    (0..show.elements.len()).filter(|i| show.is_selected(*i)).collect()
}

/// Whether the text of the table that is `text` is drawn as selected.
fn lit(screen: &mut Screen, text: &str) -> bool {
    let drawn = screen.frame(Vec::new());
    // The last one: the map, above, has the names too.
    let (_, area) = crate::off_screen::texts_in(&drawn).into_iter().rfind(|(whole, _)| whole == text).unwrap();
    drawn.shapes.iter().any(|s| matches!(&s.shape, Shape::Rect(r) if r.fill == theme::ACCENT_SOFT && r.rect.contains_rect(area)))
}

/// A fixture of the patch no plan fixture drives, as an old show has.
fn forgotten(screen: &mut Screen) {
    let fixture = Fixture { id: FixtureId(30), name: "Oublié".to_owned(), fixture_type: builtin::RGB, mode: 0, address: None, position: Position::default() };
    screen.bench.patch.apply(Command::AddFixture(fixture)).unwrap();
}

#[test]
fn the_canvas_column_is_worked_out_in_one_pass() {
    let mut show = Bench::demo().show;
    let head = show.kind_members(Kind::MovingHead).next().unwrap();
    let bar = show.kind_members(Kind::LedBar).next().unwrap();
    show.elements[head].fixture = Some(7);
    show.elements[bar].fixture = Some(7);
    let other = show.kind_members(Kind::LedBar).nth(1).unwrap();
    show.elements[other].fixture = Some(8);
    let plan = on_plan(&show);
    assert_eq!([7, 8].map(|n| tabs(&show, &plan[&n])), ["Lyres, Fixes", "Fixes"]);
    assert!(!plan.contains_key(&9));
}

#[test]
fn a_click_on_a_row_selects_the_fixture_everywhere() {
    let mut view = view(&[1, 4, 7]);
    let [a, b, c] = [11, 12, 13].map(|id| view.bench.element(id));
    view.bench.show.focus = Focus::Surface(0);
    view.click("Barre 12");
    assert_eq!(selected(&view), [b], "on the plan, in the lists, in the inspector");
    view.click("  13");
    assert_eq!(selected(&view), [c], "by its number too");
    for held in [Modifiers::COMMAND, Modifiers::SHIFT] {
        view.click_with("Barre 11", held);
        assert_eq!(selected(&view), [a, c]);
        view.click_with("Barre 11", held);
        assert_eq!(selected(&view), [c]);
    }
    // Live locks the patch, not the selection.
    view.bench.show.mode = Mode::Live;
    view.click("Barre 12");
    assert_eq!(selected(&view), [b]);
}

#[test]
fn what_is_selected_anywhere_shows_in_the_table() {
    let mut view = view(&[1, 4]);
    view.select(&[12]);
    let rows = ["  11", "Barre 11", "  12", "Barre 12"];
    assert_eq!(rows.map(|text| lit(&mut view, text)), [false, false, true, true]);
    view.bench.show.focus = Focus::Surface(0);
    assert_eq!(rows.map(|text| lit(&mut view, text)), [false; 4], "the inspector shows the surface");
}

#[test]
fn a_clash_colours_the_channels_of_both_rows() {
    // A show written elsewhere: 12 starts on the last channel of 11.
    let mut data = bars_at(&[1, 4, 7]).patch.data();
    data.patch.fixtures[1].address = Some(Address { universe: 1, channel: 3 });
    let mut view = view(&[1, 4, 7]);
    view.bench.patch = sl_show::Show::from_data(data);
    let drawn = view.frame(Vec::new());
    let warned = |text: &str| drawn.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == text && t.galley.job.sections[0].format.color == theme::WARN));
    assert_eq!(["1 → 3, 3 canaux", "3 → 5, 3 canaux", "7 → 9, 3 canaux"].map(warned), [true, true, false]);
}

#[test]
fn localiser_makes_the_fixture_of_the_row_flash_on_the_plan() {
    let mut view = view(&[1, 4, 7]);
    let [a, b, c] = [11, 12, 13].map(|id| view.bench.element(id));
    view.select(&[11, 13]);
    view.click_in_row("Barre 12", LOCATE);
    assert_eq!(crate::fixture_menu::take_locate(&view.ctx), Some([b].into()));
    assert_eq!((view.bench.show.view, selected(&view)), (View::Canvas, vec![b]), "its card is beside the plan");
    // One of several selected: they stay selected, as with a right-click.
    view.select(&[11, 13]);
    view.click_in_row("Barre 13", LOCATE);
    assert_eq!(crate::fixture_menu::take_locate(&view.ctx), Some([c].into()));
    assert_eq!(selected(&view), [a, c]);
}

#[test]
fn supprimer_takes_the_selection_out_of_the_patch_and_off_the_plan() {
    let mut view = view(&[1, 4, 7]);
    let (count, before) = (view.bench.show.elements.len(), view.bench.saved());
    let supprimer = |n: usize| format!("{} Supprimer ({n})", icon::TRASH);
    view.select(&[11, 13]);
    view.click(&supprimer(2));
    assert!(crate::fixture_delete::asking(&view.ctx), "the question first");
    assert_eq!(view.bench.show.elements.len(), count);
    view.tap(Key::Enter);
    assert_eq!(view.bench.show.elements.len(), count - 2);
    assert_eq!(view.bench.patch.patch().fixtures.iter().map(|f| f.id.0).collect::<Vec<_>>(), [12]);
    assert!(selected(&view).is_empty() && !view.says("Supprimer ("));
    assert!(done(&view.bench.undo()));
    assert_eq!(view.bench.saved(), before);
}

#[test]
fn a_fixture_on_no_plan_can_only_be_deleted_from_its_row() {
    let mut view = view(&[1, 4]);
    forgotten(&mut view);
    let (count, bar) = (view.bench.show.elements.len(), view.bench.element(11));
    view.select(&[11]);
    view.click("Oublié");
    assert_eq!(selected(&view), [bar], "the plan has nothing to select for it");
    view.click_in_row("Oublié", "Supprimer");
    assert!(crate::fixture_delete::asking(&view.ctx));
    view.tap(Key::Enter);
    let left: Vec<u32> = view.bench.patch.patch().fixtures.iter().map(|f| f.id.0).collect();
    assert_eq!((left, view.bench.show.elements.len()), (vec![11, 12], count), "out of the patch, nothing off the plan");
}

#[test]
fn patcher_goes_on_to_the_next_universe_when_one_is_full() {
    // 170 bars of 3 channels: 2 channels are left in universe 1.
    let mut view = view_of(Bench::with_bars(171));
    for id in [5, 171] {
        view.bench.patch.apply(Command::SetAddress(FixtureId(id), None)).unwrap();
    }
    view.click_in_row("Barre 5", "Patcher");
    view.click_in_row("Barre 171", "Patcher");
    assert_eq!([5, 171].map(|id| view.place(id)), ["1.013", "2.001"]);
}

#[test]
fn the_fixtures_off_the_patch_are_selected_and_located_in_their_list_too() {
    let mut view = view(&[1]);
    let name = view.bench.show.elements[0].name.clone();
    let title = view.texts().into_iter().find(|t| t.starts_with("Sur le plan, hors patch")).unwrap();
    view.click(&title);
    view.frame(Vec::new());
    view.click(&name);
    assert_eq!(selected(&view), [0]);
    view.click_in_row(&name, LOCATE);
    assert_eq!(crate::fixture_menu::take_locate(&view.ctx), Some([0].into()));
}

/// To look at them: `SOFTLIGHT_IMAGES=<folder> cargo test -p softlight images_of`.
#[test]
fn images_of_the_patch_view() {
    let rig = || {
        let mut bench = Bench::with_bars(3);
        let at = |universe, channel| Some(Address { universe, channel });
        let head = |id: u32, channel| Fixture { id: FixtureId(id), name: format!("Lyre {id}"), fixture_type: builtin::MOVING_HEAD, mode: 0, address: at(1, channel), position: Position::default() };
        let heads = vec![head(21, 52), head(22, 63), head(23, 74)];
        crate::patch_bridge::add(&mut bench.show, &mut bench.patch, heads, Kind::MovingHead, &crate::patch_bridge::GroupChoice::New("Lyres".to_owned())).unwrap();
        let bar = Fixture { id: FixtureId(30), name: "Barre du fond de scène".to_owned(), fixture_type: builtin::LED_BAR_RGB_16, mode: 0, address: at(2, 1), position: Position::default() };
        crate::patch_bridge::add(&mut bench.show, &mut bench.patch, vec![bar], Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
        // A show written elsewhere: two on the same channels, one on no plan.
        let mut data = bench.patch.data();
        data.patch.fixtures[4].address = at(1, 60);
        data.patch.fixtures.push(Fixture { id: FixtureId(31), name: "Oublié".to_owned(), address: None, ..data.patch.fixtures[0].clone() });
        bench.patch = sl_show::Show::from_data(data);
        bench.show.view = View::Patch;
        bench.show.click_fixtures(&[bench.element(2), bench.element(22)], false);
        bench
    };
    for (name, width) in [("patch-large", 1290.0), ("patch-etroit", 770.0)] {
        let (mut bench, mut state) = (rig(), PatchViewState::default());
        let mut draw = |ui: &mut Ui| patch_view(ui, &mut bench.show, &mut bench.patch, &mut state);
        let size = Vec2::new(width, 700.0);
        // The pointer on a block of the map: what its tooltip says.
        let at = crate::off_screen::place_of(size, "Lyre 23", &mut draw).unwrap();
        crate::off_screen::picture(name, size, &[vec![egui::Event::PointerMoved(at)]], draw);
    }
}
