//! Tests of the fixtures' inspector as it is drawn, on made-up frames.

use super::*;
use crate::fixtures::{Attribute, Family};
use crate::state::Value;
use crate::motion::testing::{hero_show, sine};

#[test]
fn opening_the_manual_values_of_moving_heads_that_play_a_movement_changes_nothing() {
    // Seen at a party: the heads went to their end stops when this section
    // was opened on fixtures whose pan or tilt followed the tempo.
    for read_in_dialog in [false, true] {
        let (mut show, _patch) = hero_show(read_in_dialog);
        let heads: Vec<usize> = (0..show.elements.len()).collect();
        show.selection = heads.iter().copied().collect();
        for &head in &heads {
            for (attribute, value) in [(Attribute::Pan, 0.42), (Attribute::Tilt, 0.31)] {
                show.live.set(attr_setting(head, attribute), Value::Number(value));
                show.live.set(Setting::AttrFx(head, attribute), Value::Effect(sine(8.0)));
            }
        }
        show.update(1.0);
        let before = format!("{:?}", show.live);
        let rows = rules::rows(&show, &heads);
        assert!(rows.iter().any(|r| r.attribute == Attribute::Pan));
        let ctx = egui::Context::default();
        for _ in 0..4 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 4000.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                for row in &rows {
                    attr_row(ui, &mut show, &mut Pins::default(), heads.len(), row);
                }
            });
            output.textures_delta.clear();
        }
        assert_eq!(format!("{:?}", show.live), before);
    }
}

/// The demonstration show, « Lyres face » (its spots) selected.
fn spots() -> Show {
    let mut show = Show::demo(std::path::Path::new("pas-de-medias"), std::path::Path::new("pas-de-materiaux"));
    show.launch_scene(0);
    show.update(10.0);
    show.select_group(0);
    show
}

/// A right-click on `place`: moved there, pressed, let go.
fn right_click(place: egui::Pos2) -> Vec<Vec<egui::Event>> {
    let button = |pressed| egui::Event::PointerButton { pos: place, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    vec![vec![egui::Event::PointerMoved(place)], vec![button(true)], vec![button(false)]]
}

#[test]
fn images_of_the_fixture_inspector() {
    // The width the window gives the inspector at first (`main_panels.rs`).
    let size = Vec2::new(340.0, 1100.0);
    let picture = |name: &str, pins: &Pins, click: Option<&str>, prepare: &dyn Fn(&mut Show)| {
        let fresh = || {
            let mut show = spots();
            prepare(&mut show);
            show
        };
        let mut patch = sl_show::Show::new();
        let events = click.and_then(|text| crate::off_screen::place_of(size, text, |ui| fixtures_panel(ui, &mut fresh(), &mut patch, &mut pins.clone()))).map(right_click).unwrap_or_default();
        let (mut show, mut pins) = (fresh(), pins.clone());
        crate::off_screen::picture(name, size, &events, |ui| fixtures_panel(ui, &mut show, &mut patch, &mut pins));
    };
    let as_it_is = |_: &mut Show| {};
    picture("inspecteur-lyres", &Pins::default(), None, &as_it_is);
    let pinned = Pins::default().with_row_toggled(Attribute::Zoom).with_section_toggled(pins::Section::Family(Family::Color));
    picture("inspecteur-lyres-epingles", &pinned, None, &as_it_is);
    // Position pinned, open: the joystick, the presets, the motors' speed.
    picture("inspecteur-lyres-position", &Pins::default().with_section_toggled(pins::Section::Family(Family::Position)), None, &as_it_is);
    picture("inspecteur-lyres-menu", &Pins::default(), Some("Intensité"), &as_it_is);
    picture("inspecteur-lyres-menu-section", &Pins::default(), Some("POSITION"), &as_it_is);
    let nothing = Pins::default().with_row_toggled(Attribute::Dimmer);
    picture("inspecteur-lyres-rien-d-epingle", &nothing, None, &as_it_is);
    // A tempo effect on the intensity, the zoom awaiting a MIDI control.
    let driven = |show: &mut Show| {
        let rows = rules::rows(show, &show.selection_in_order());
        if let (Some(dimmer), Some(zoom)) = (rows.iter().find(|r| r.attribute == Attribute::Dimmer), rows.iter().find(|r| r.attribute == Attribute::Zoom)) {
            rules::set_effect(show, dimmer, Some(default_effect()), 1.0);
            show.midi_learn = Some(rules::midi_target(show, zoom));
        }
    };
    picture("inspecteur-lyres-effet-et-midi", &Pins::default().with_row_toggled(Attribute::Zoom), None, &driven);
}

/// The inspector of the spots with `pins`, frame after frame, as the
/// window draws it, and clicks on what it shows.
struct Panel {
    ctx: egui::Context,
    show: Show,
    pins: Pins,
    time: f64,
}

impl Panel {
    fn new(pins: Pins) -> Self {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        Self { ctx, show: spots(), pins, time: 0.0 }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.time += 0.03;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(340.0, 1600.0));
        let input = egui::RawInput { time: Some(self.time), events, screen_rect: Some(screen), ..Default::default() };
        let (show, pins) = (&mut self.show, &mut self.pins);
        let mut output = self.ctx.run_ui(input, |ui| fixtures_panel(ui, show, &mut sl_show::Show::new(), pins));
        output.textures_delta.clear();
        output
    }

    /// Where the texts holding `text` are drawn, top to bottom.
    fn places_of(&mut self, text: &str) -> Vec<egui::Pos2> {
        let output = self.frame(Vec::new());
        crate::off_screen::places_in(&output, text)
    }

    /// A click with `button` on the first text holding `text`.
    fn click(&mut self, text: &str, button: egui::PointerButton) {
        let at = *self.places_of(text).first().unwrap_or_else(|| panic!("« {text} » not drawn"));
        let press = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
    }

    /// `entry` of the right-click menu of the first text holding `text`.
    fn choose(&mut self, text: &str, entry: &str) {
        self.click(text, egui::PointerButton::Secondary);
        self.click(entry, egui::PointerButton::Primary);
        assert!(self.places_of(entry).is_empty(), "the menu closes after « {entry} »");
    }
}

#[test]
fn a_pinned_row_is_at_the_top_and_nowhere_else() {
    let mut panel = Panel::new(Pins::default().with_row_toggled(Attribute::Zoom));
    panel.click("VALEURS MANUELLES", egui::PointerButton::Primary);
    panel.click("DIMMER", egui::PointerButton::Primary);
    assert!(!panel.places_of("Strobe").is_empty(), "the sections open with a click on their title");
    let (zoom, intensity) = (panel.places_of("Zoom"), panel.places_of("Intensité"));
    assert_eq!((zoom.len(), intensity.len()), (1, 1), "each once, though their sections are open");
    let first_title = panel.places_of("DIMMER")[0];
    assert!(zoom[0].y < first_title.y && intensity[0].y < zoom[0].y, "pinned above the sections, in the order they were pinned");
}

#[test]
fn the_right_click_of_a_row_gives_its_tempo_effect_its_midi_and_its_pin() {
    let mut panel = Panel::new(Pins::default());
    let first = panel.show.selection_in_order()[0];
    panel.choose("Intensité", "Effet au tempo");
    assert!(panel.show.live.effect(Setting::AttrFx(first, Attribute::Dimmer)).is_some(), "the effect runs");
    assert_eq!(panel.places_of(&format!("{} Intensité", icon::METRONOME)).len(), 1, "the metronome in front of its name");
    panel.click("Arrêter l'effet", egui::PointerButton::Primary);
    assert!(panel.show.live.effect(Setting::AttrFx(first, Attribute::Dimmer)).is_none(), "stopped from under its settings");
    assert!(panel.places_of(icon::METRONOME).is_empty());
    panel.choose("Intensité", "Effet au tempo");
    panel.choose("Intensité", "Arrêter l'effet au tempo");
    assert!(panel.show.live.effect(Setting::AttrFx(first, Attribute::Dimmer)).is_none(), "or from its right-click");
    assert!(panel.places_of(icon::PIANO_KEYS).is_empty(), "nothing assigned: no piano");
    panel.choose("Intensité", "Assigner au MIDI");
    let target = rules::midi_target(&panel.show, &rules::rows(&panel.show, &panel.show.selection_in_order())[0]);
    assert_eq!(panel.show.midi_learn.as_ref().map(|t| t.key.clone()), Some(target.key), "it awaits a control");
    assert_eq!(panel.places_of(&format!("{} Intensité", icon::PIANO_KEYS)).len(), 1, "and says so with the piano in front of its name");
    panel.show.midi_learn = None;
    panel.choose("Intensité", "Ne plus épingler");
    assert!(panel.pins.rows().is_empty());
    assert!(!panel.places_of("Épingle ici").is_empty(), "nothing pinned: how to pin");
    panel.click("DIMMER", egui::PointerButton::Primary);
    panel.choose("Intensité", "Épingler en haut");
    assert_eq!(panel.pins.rows(), [Attribute::Dimmer], "pinned again from its section");
}

#[test]
fn a_right_click_that_slips_still_opens_the_menu_of_its_row() {
    // « Je n'arrive pas à faire clic droit sur la light » : egui's own
    // menus wanted a still mouse, and MIDI and tempo are only in this one.
    let mut panel = Panel::new(Pins::default());
    let at = panel.places_of("Intensité")[0];
    let slipped = at + Vec2::new(40.0, 12.0);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    panel.frame(vec![egui::Event::PointerMoved(at)]);
    panel.frame(vec![button(at, true)]);
    panel.frame(vec![egui::Event::PointerMoved(slipped)]);
    panel.frame(vec![button(slipped, false)]);
    assert!(!panel.places_of("Effet au tempo").is_empty(), "the menu opened where the button was let go");
}

#[test]
fn a_section_is_pinned_open_from_its_title_and_unpinned_the_same_way() {
    let mut panel = Panel::new(Pins::default());
    assert!(panel.places_of("Relatif").is_empty(), "Position is folded at first");
    panel.choose("POSITION", "Épingler en haut");
    assert_eq!(panel.pins.sections(), [pins::Section::Family(Family::Position)]);
    assert!(!panel.places_of("Relatif").is_empty(), "pinned, it is open: the joystick shows");
    assert_eq!(panel.places_of("POSITION").len(), 1, "once, at the top");
    panel.choose("POSITION", "Ne plus épingler");
    assert!(panel.pins.sections().is_empty());
    assert!(panel.places_of("Relatif").is_empty(), "back with the folded sections");
}

#[test]
fn the_card_is_folded_with_the_others_but_open_in_the_patch_view() {
    let mut panel = Panel::new(Pins::default());
    assert!(!panel.places_of("FICHE").is_empty() && panel.places_of("Localiser").is_empty(), "folded at first");
    panel.show.view = View::Patch;
    assert!(!panel.places_of("Localiser").is_empty(), "the table's fixtures are edited there");
    panel.show.view = View::Canvas;
    assert!(panel.places_of("Localiser").is_empty(), "still folded on the plan");
    panel.choose("FICHE", "Épingler en haut");
    assert_eq!(panel.pins.sections(), [pins::Section::Card]);
    assert!(!panel.places_of("Localiser").is_empty(), "pinned: open everywhere");
}

#[test]
fn the_sections_shown_follow_what_is_pinned() {
    let show = spots();
    let selected = show.selection_in_order();
    let rows = rules::rows(&show, &selected);
    let titles = |pins: &Pins| sections_of(&rows, pins, false).iter().map(|s| s.title()).collect::<Vec<_>>();
    assert_eq!(titles(&Pins::default()), ["Fiche", "Dimmer", "Position", "Couleur", "Gobo", "Faisceau"], "the shutter keeps Dimmer");
    let both = Pins::default().with_row_toggled(Attribute::Strobe);
    assert_eq!(titles(&both), ["Fiche", "Position", "Couleur", "Gobo", "Faisceau"], "both its rows pinned: no Dimmer below");
    let laser = sections_of(&rows, &Pins::default(), true);
    assert_eq!(laser.last(), Some(&pins::Section::Laser), "lasers: their rows in « Laser », after the families");
    assert!(!laser.contains(&pins::Section::Family(Family::Gobo)));
}
