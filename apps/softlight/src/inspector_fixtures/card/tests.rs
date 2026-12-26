//! The card as it is drawn, frame after frame, with the undo history
//! around it as the window has it: what is typed, picked and answered.

use super::*;
use crate::fixture_change::tests::{bars_at, element};
use crate::history::tests::{Bench, done};
use crate::model::Mode as Working;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};

/// Modes of the 16-pixel bars, as the menu lists them.
const PIXELS: &str = "Pixels (48 canaux)";
const ONE_COLOUR: &str = "Une couleur (3 canaux)";
/// The step the bars' arrival is, before any other.
const ADDED: &str = "Ajouter des projecteurs";
/// The address's number, by the word in front of it.
const CHANNEL: &str = "adresse ";

/// The card of the show's selection in the inspector's column.
struct Column {
    ctx: egui::Context,
    bench: Bench,
    time: f64,
}

impl Column {
    /// Bars at these channels (`bars_at`), the ones numbered `ids` selected.
    fn of(channels: &[u16], ids: &[u32]) -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut column = Self { ctx, bench: bars_at(channels), time: 0.0 };
        column.select(ids);
        column
    }

    fn select(&mut self, ids: &[u32]) {
        self.bench.show.selection = ids.iter().map(|id| element(&self.bench, *id)).collect();
        self.frame(Vec::new());
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.03;
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(340.0, 500.0));
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
        let Bench { show, patch, history } = &mut self.bench;
        let mut output = self.ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            history.frame_begins(&ctx, show, patch, &[]);
            let selected = show.selection_in_order();
            card(ui, show, patch, &selected);
            history.frame_ends(&ctx, show, patch, &[]);
        });
        output.textures_delta.clear();
        output
    }

    /// Every text the card shows, top to bottom.
    fn texts(&mut self) -> Vec<String> {
        let mut texts = crate::off_screen::texts_in(&self.frame(Vec::new()));
        texts.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        texts.into_iter().map(|(text, _)| text).collect()
    }

    fn says(&mut self, text: &str) -> bool {
        self.texts().iter().any(|t| t.contains(text))
    }

    /// A click on the lowest text that is `text`.
    fn click(&mut self, text: &str) {
        let output = self.frame(Vec::new());
        let texts = crate::off_screen::texts_in(&output);
        let at = texts.iter().filter(|(whole, _)| whole == text).map(|(_, area)| area.center()).max_by(|a, b| a.y.total_cmp(&b.y));
        self.click_at(at.unwrap_or_else(|| panic!("« {text} » not drawn: {texts:?}")));
    }

    fn click_at(&mut self, at: Pos2) {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new()] {
            self.frame(events);
        }
    }

    /// Letters one by one, in the field that has the keyboard.
    fn write(&mut self, letters: &str) {
        for letter in letters.chars() {
            self.frame(vec![Event::Text(letter.to_string())]);
        }
    }

    fn tap(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
        }
    }

    /// Picks `mode` in the menu that shows `now`.
    fn pick(&mut self, now: &str, mode: &str) {
        self.click(now);
        self.click(mode);
    }

    fn fixture(&self, id: u32) -> &Fixture {
        self.bench.patch.patch().fixture(FixtureId(id)).unwrap()
    }

    /// Where fixture `id` is: « 1.004 ».
    fn place(&self, id: u32) -> String {
        self.fixture(id).address.map_or_else(|| "nulle part".to_owned(), place_text)
    }
}

#[test]
fn the_name_shows_everywhere_at_each_letter_and_is_one_step() {
    let mut column = Column::of(&[1, 4], &[12]);
    let bar = element(&column.bench, 12);
    column.click("Barre 12");
    // Typed over, then emptied: the name it had comes back, not the last
    // letter.
    column.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
    column.write("X");
    assert_eq!(column.bench.show.elements[bar].name, "X");
    column.tap(Key::Backspace);
    assert_eq!(column.bench.show.elements[bar].name, "Barre 12", "never without a name");
    for (letters, name) in [("Cour", "Cour"), (" ", "Cour"), ("haut", "Cour haut")] {
        column.write(letters);
        assert_eq!((column.bench.show.elements[bar].name.as_str(), column.fixture(12).name.as_str()), (name, name));
    }
    assert_eq!(column.bench.history.next_undo(), Some(ADDED), "no step while it is typed");
    column.tap(Key::Enter);
    assert_eq!(column.bench.history.next_undo(), Some("Nom du projecteur"));
    assert!(done(&column.bench.undo()));
    assert_eq!((column.bench.show.elements[bar].name.as_str(), column.bench.history.next_undo()), ("Barre 12", Some(ADDED)));
    assert!(column.says("Barre 12"), "the field follows");
}

#[test]
fn a_mode_that_does_not_fit_waits_for_the_answer() {
    let mut column = Column::of(&[1, 4, 7], &[12]);
    assert!(column.says("4 → 6 · levier 3"));
    let before = column.bench.saved();
    column.pick(ONE_COLOUR, PIXELS);
    assert!(column.says("« Pixels » prend 48 canaux et chevauche « Barre 13 ». La première place libre est 1.010."));
    assert!(column.says(PIXELS), "the menu shows what is asked");
    assert_eq!(column.bench.saved(), before, "nothing changes until the answer");
    column.click("Ne rien changer");
    assert!(!column.says("Ne rien changer") && column.says(ONE_COLOUR));
    column.pick(ONE_COLOUR, PIXELS);
    column.click("Le mettre en 1.010");
    assert_eq!((column.fixture(12).mode, column.place(12).as_str()), (0, "1.010"));
    assert!(column.says("10 → 57 · leviers 2, 4") && !column.says("Ne rien changer"));
    assert_eq!(column.bench.history.next_undo(), Some("Mode du projecteur"));
    assert!(done(&column.bench.undo()));
    assert_eq!(column.bench.saved(), before, "the mode and the place, one step");
}

#[test]
fn the_question_goes_with_what_it_was_asked_of() {
    let ask = || {
        let mut column = Column::of(&[1, 4, 7], &[12]);
        column.pick(ONE_COLOUR, PIXELS);
        assert!(column.says("Ne rien changer"));
        column
    };
    let mut column = ask();
    column.select(&[11]);
    column.select(&[12]);
    assert!(!column.says("Ne rien changer"), "another selection: forgotten, not only hidden");
    let mut column = ask();
    column.bench.patch.apply(sl_show::Command::SetAddress(FixtureId(13), None)).unwrap();
    assert!(!column.says("Ne rien changer"), "the patch changed: it may fit now");
    let mut column = ask();
    column.bench.show.mode = Working::Live;
    assert!(!column.says("Ne rien changer"), "Live asks nothing");
}

#[test]
fn an_address_typed_is_taken_or_asks() {
    let mut column = Column::of(&[1, 4, 7], &[12]);
    let type_channel = |column: &mut Column, channel: &str| {
        column.click(CHANNEL);
        column.write(channel);
        column.tap(Key::Enter);
    };
    type_channel(&mut column, "52");
    assert_eq!((column.place(12).as_str(), column.bench.history.next_undo()), ("1.052", Some("Adresse DMX")));
    assert!(column.says("52 → 54 · leviers 3, 5, 6"));
    type_channel(&mut column, "6");
    assert_eq!(column.place(12), "1.052");
    assert!(column.says("1.006 chevauche « Barre 13 ». La première place libre est 1.004."));
    column.click("Le mettre en 1.004");
    assert_eq!(column.place(12), "1.004");
    assert!(column.says("4 → 6 · levier 3"));
}

#[test]
fn a_fixture_without_an_address_is_patched_at_the_first_free_place() {
    let mut column = Column::of(&[1, 4, 7], &[12]);
    column.bench.patch.apply(sl_show::Command::SetAddress(FixtureId(12), None)).unwrap();
    assert!(column.says("Aucune") && !column.says("levier"));
    column.click("Patcher");
    assert_eq!(column.place(12), "1.004");
}

#[test]
fn several_take_one_mode_and_are_addressed_in_a_row() {
    let mut column = Column::of(&[1, 4, 7, 300], &[13, 11, 12]);
    // Their waves go the other way: the addresses still follow the numbers.
    column.bench.show.groups.last_mut().unwrap().members.reverse();
    assert_eq!(column.bench.show.selection_in_order().first(), Some(&element(&column.bench, 13)));
    assert!(column.says("3 × Générique") && column.says("9 en tout") && !column.says("Nom"));
    column.pick(ONE_COLOUR, PIXELS);
    assert!(column.says("« Pixels » prend 48 canaux : « Barre 12 » chevauche « Barre 11 »."));
    column.click("Les mettre à partir de 1.001");
    assert_eq!([11, 12, 13].map(|id| column.place(id)), ["1.001", "1.049", "1.097"]);
    assert!(column.says("144 en tout"));
    // Another start, kept while it is chosen, then asked with the button.
    column.click(CHANNEL);
    column.write("200");
    column.tap(Key::Enter);
    assert_eq!(column.place(11), "1.001", "only the button moves them");
    column.click("Adresser à la suite à partir de 1.200");
    assert!(column.says("À partir de 1.200, « Barre 13 » chevauche « Barre 14 »."));
    column.click("Ne rien changer");
    column.click(CHANNEL);
    column.write("310");
    // Leaving the field by the button itself takes the number too.
    column.click("Adresser à la suite à partir de 1.310");
    assert_eq!([11, 12, 13].map(|id| column.place(id)), ["1.310", "1.358", "1.406"]);
    assert_eq!(column.bench.history.next_undo(), Some("Adresses DMX"));
}

#[test]
fn several_types_each_have_their_mode() {
    let mut column = Column::of(&[1, 4], &[11, 12]);
    let par = Fixture { id: FixtureId(30), name: "PAR".to_owned(), fixture_type: sl_show::builtin::RGB, mode: 0, address: None, position: sl_show::Position::default() };
    crate::patch_bridge::add(&mut column.bench.show, &mut column.bench.patch, vec![par], crate::model::Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
    column.select(&[11, 12, 30]);
    let texts = column.texts();
    assert_eq!(texts.iter().filter(|t| *t == "Type").count(), 2, "{texts:?}");
    column.pick(ONE_COLOUR, PIXELS);
    column.click("Les mettre à partir de 1.001");
    assert_eq!([11, 12].map(|id| column.fixture(id).mode), [0, 0]);
    // One of the two back alone: they no longer share a mode.
    column.select(&[12]);
    column.pick(PIXELS, ONE_COLOUR);
    column.select(&[11, 12]);
    assert!(column.says("Plusieurs modes"));
}

#[test]
fn in_live_only_localiser_answers() {
    let mut column = Column::of(&[1, 4, 7], &[12]);
    column.bench.show.mode = Working::Live;
    column.bench.show.view = crate::model::View::Patch;
    let before = column.bench.saved();
    assert!(column.says(crate::edit_rules::PATCH_LOCKED));
    for greyed in ["Barre 12", ONE_COLOUR, CHANNEL] {
        column.click(greyed);
        column.write("9");
    }
    assert!(!column.says(PIXELS), "the menu stays closed");
    assert_eq!(column.bench.saved(), before);
    column.click(&format!("{}  Localiser", icon::CROSSHAIR));
    let located = crate::fixture_menu::take_locate(&column.ctx);
    assert_eq!(located, Some([element(&column.bench, 12)].into()));
    assert_eq!(column.bench.show.view, crate::model::View::Canvas, "on the plan");
}

#[test]
fn a_fixture_off_the_patch_keeps_its_name_and_says_why_it_gets_nothing() {
    let mut column = Column::of(&[1], &[11]);
    column.bench.show.selection = [0].into();
    let texts = column.texts();
    assert!(texts.iter().any(|t| t.starts_with("Hors patch : il est sur le plan")), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Adresse" || t == "Mode"), "{texts:?}");
    let bar = element(&column.bench, 11);
    column.bench.show.selection = [0, bar].into();
    assert!(column.says("Hors patch, sans DMX : 1 des 2."));
}

#[test]
fn a_show_written_elsewhere_says_what_is_wrong_where_it_is() {
    let mut column = Column::of(&[1, 4], &[12]);
    let mut data = column.bench.patch.data();
    data.patch.fixtures[1].address = Some(Address { universe: 1, channel: 2 });
    column.bench.patch = sl_show::Show::from_data(data);
    assert!(column.says("Chevauche le n° 11 « Barre 11 »"));
}

/// To look at them: `SOFTLIGHT_IMAGES=<folder> cargo test -p softlight images_of`.
#[test]
fn images_of_the_card() {
    use crate::inspector_fixtures::fixtures_panel;
    use crate::inspector_fixtures::pins::{Pins, Section};
    let size = Vec2::new(340.0, 640.0);
    let rig = || {
        let mut bench = bars_at(&[1, 52, 100, 300]);
        let par = Fixture { id: FixtureId(30), name: "PAR cour".to_owned(), fixture_type: sl_show::builtin::RGB, mode: 0, address: None, position: sl_show::Position::default() };
        crate::patch_bridge::add(&mut bench.show, &mut bench.patch, vec![par], crate::model::Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
        bench
    };
    let picture = |name: &str, ids: &[u32], open: &str, prepare: &dyn Fn(&mut Ui, &mut Bench)| {
        let fresh = || {
            let mut bench = rig();
            bench.show.focus = crate::model::Focus::Fixtures;
            bench.show.selection = ids.iter().map(|id| element(&bench, *id)).collect();
            bench
        };
        let draw = |ui: &mut Ui, bench: &mut Bench| {
            // As every frame of the window: the mirror of the patch first.
            crate::real_types::sync(&mut bench.show, &bench.patch);
            prepare(ui, bench);
            let mut pins = Pins::default().with_section_toggled(Section::Card);
            fixtures_panel(ui, &mut bench.show, &mut bench.patch, &mut pins);
        };
        let mut bench = fresh();
        let events = crate::off_screen::place_of(size, open, |ui| draw(ui, &mut bench)).filter(|_| !open.is_empty()).map(crate::off_screen::click).unwrap_or_default();
        let mut bench = fresh();
        crate::off_screen::picture(name, size, &events, |ui| draw(ui, &mut bench));
    };
    let as_it_is = |_: &mut Ui, _: &mut Bench| {};
    picture("fiche-un", &[12], "", &as_it_is);
    picture("fiche-menu", &[12], ONE_COLOUR, &as_it_is);
    picture("fiche-question", &[12], "", &|ui, bench| {
        let wanted = Wanted { fixtures: vec![FixtureId(12)], mode: Some(1), start: None };
        let wanted = Wanted { start: Some(Address { universe: 1, channel: 60 }), ..wanted };
        if let Err(refusal) = fixture_change::change(&mut bench.show, &mut bench.patch, &wanted) {
            Question::keep(ui, &bench.patch, vec![FixtureId(12)], wanted, refusal);
        }
    });
    picture("fiche-plusieurs", &[11, 12, 13], "", &as_it_is);
    picture("fiche-plusieurs-types", &[11, 12, 30], "", &as_it_is);
    picture("fiche-sans-adresse", &[30], "", &as_it_is);
    picture("fiche-live", &[12], "", &|_, bench| bench.show.mode = Working::Live);
    picture("fiche-hors-patch", &[], "", &|_, bench| bench.show.selection = [0].into());
}
