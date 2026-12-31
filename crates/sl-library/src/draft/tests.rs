use sl_show::builtin;
use sl_show::fixture_type::{mode, pixel_mode};

use super::*;

fn at(row: usize) -> Place {
    Place { pixel: false, row }
}

fn in_pixel(row: usize) -> Place {
    Place { pixel: true, row }
}

/// « Pan/Fin/Dimmer | 3 x Rouge Vert »: the lines, and the pixel's.
fn seen(mode: &DraftMode) -> String {
    let word = |place: &Place| match mode.row(*place) {
        Some(Row::Channel(line)) => crate::names::of(&line.attribute).to_owned(),
        Some(Row::Fine(_)) => format!("{}+", crate::names::of(&mode.line(*place).unwrap().attribute)),
        None => "?".to_owned(),
    };
    mode.places().iter().map(|p| if p.pixel { format!("*{}", word(p)) } else { word(p) }).collect::<Vec<_>>().join(" ")
}

#[test]
fn every_built_in_type_comes_back_the_same() {
    for made in builtin::types() {
        let draft = Draft::of(&made, false, Motion::default());
        assert_eq!(draft.problems(), Vec::<String>::new(), "{}", made.name);
        let back = draft.build();
        assert_eq!((&back.manufacturer, &back.name), (&made.manufacturer, &made.name));
        for (back, made) in back.modes.iter().zip(&made.modes) {
            let sorted = |m: &Mode| {
                let mut channels = m.channels.clone();
                channels.sort_by_key(|c| c.offset);
                channels
            };
            assert_eq!(sorted(back), sorted(made));
        }
    }
}

#[test]
fn a_bar_shows_one_pixel_and_their_number() {
    use Resolution::{Coarse, Fine};
    let bar = pixel_mode("48 canaux", &[(Attribute::Dimmer, Coarse, Home::ZERO)], &[(Attribute::Red, Fine, Home::ZERO), (Attribute::Green, Coarse, Home::ZERO)], 16);
    let draft = DraftMode::of(&bar);
    assert_eq!(seen(&draft), "Intensité *Rouge *Rouge+ *Vert");
    assert_eq!(draft.pixels.as_ref().map(|p| (p.after, p.count)), Some((1, 16)));
    assert_eq!((draft.count(), draft.first(in_pixel(2)), draft.build()), (49, 3, bar));
}

#[test]
fn pixels_that_are_not_alike_stay_written_out() {
    let mut bar = pixel_mode("M", &[], &[(Attribute::Red, Resolution::Coarse, Home::ZERO), (Attribute::Green, Resolution::Coarse, Home::ZERO)], 2);
    bar.channels[3].attribute = Attribute::Blue;
    let draft = DraftMode::of(&bar);
    assert!(draft.pixels.is_none());
    assert_eq!((seen(&draft).as_str(), draft.build()), ("Rouge Vert Rouge Bleu", bar));
}

#[test]
fn fine_bytes_set_apart_and_holes_are_kept() {
    let split = |attribute, offset, fine| Channel::plain(attribute, offset, Resolution::Split(fine), Home::HALF, 0);
    let head = Mode { name: "M".to_owned(), channels: vec![split(Attribute::Pan, 0, 2), split(Attribute::Tilt, 1, 3), Channel::plain(Attribute::Dimmer, 5, Resolution::Coarse, Home::ZERO, 0)] };
    let mut draft = DraftMode::of(&head);
    assert_eq!(seen(&draft), "Pan Tilt Pan+ Tilt+ Inutilisé (laissé à 0) Intensité");
    assert_eq!(draft.resting(), [128, 128, 0, 0, 0, 0]);
    assert_eq!(draft.build().channels.iter().filter(|c| c.attribute != Attribute::Other(UNUSED.to_owned())).cloned().collect::<Vec<_>>(), head.channels);
    // Tilt's fine byte moved before everything: still its own.
    for row in (1..=3).rev() {
        draft.shift(at(row), false);
    }
    assert_eq!(seen(&draft), "Tilt+ Pan Tilt Pan+ Inutilisé (laissé à 0) Intensité");
    draft.remove(at(2));
    assert_eq!(seen(&draft), "Pan Pan+ Inutilisé (laissé à 0) Intensité", "gone with its fine byte");
}

#[test]
fn lines_are_added_moved_and_taken_away() {
    let mut draft = Draft::new().modes.remove(0);
    let pan = draft.add(Some(at(0)), &Attribute::Pan);
    draft.set_fine(pan, true);
    let red = draft.add(None, &Attribute::Red);
    assert_eq!((seen(&draft).as_str(), red), ("Intensité Pan Pan+ Rouge", at(3)));
    assert_eq!(draft.line(at(2)).map(|l| l.attribute.clone()), Some(Attribute::Pan), "through its fine byte");
    assert_eq!(draft.shift(at(0), true), at(1));
    assert_eq!(seen(&draft), "Pan Intensité Pan+ Rouge");
    assert_eq!(draft.build().channels[0].resolution, Resolution::Split(2));
    draft.remove(at(2));
    assert_eq!(seen(&draft), "Pan Intensité Rouge", "8 bits again");
    assert_eq!((draft.shift(at(0), false), draft.shift(at(2), true)), (at(0), at(2)), "nowhere to go");
    draft.remove(at(9));
    assert_eq!(draft.count(), 3);
}

#[test]
fn lines_become_the_pixels_of_a_bar_and_back() {
    use Resolution::Coarse;
    let layout = [(Attribute::Dimmer, Coarse, Home::ZERO), (Attribute::Red, Coarse, Home::ZERO), (Attribute::Green, Coarse, Home::ZERO), (Attribute::Shutter, Coarse, Home::ZERO)];
    let mut draft = DraftMode::of(&mode("M", &layout));
    assert!(draft.repeat(1, 2, 4));
    assert_eq!((seen(&draft).as_str(), draft.count(), draft.first(at(1))), ("Intensité *Rouge *Vert Obturateur et strobe", 10, 9));
    assert!(!draft.repeat(0, 0, 2), "one block of pixels only");
    // A line added after the last one before the pixels stays before them;
    // the last line of all is after them.
    draft.add(Some(at(0)), &Attribute::Zoom);
    draft.add(Some(in_pixel(1)), &Attribute::Blue);
    draft.add(None, &Attribute::Iris);
    assert_eq!(seen(&draft), "Intensité Zoom *Rouge *Vert *Bleu Obturateur et strobe Iris");
    // Jumping over the block, both ways.
    assert_eq!(draft.shift(at(1), true), at(1));
    assert_eq!(seen(&draft), "Intensité *Rouge *Vert *Bleu Zoom Obturateur et strobe Iris");
    draft.shift(at(1), false);
    draft.remove(at(0));
    assert_eq!(seen(&draft), "Zoom *Rouge *Vert *Bleu Obturateur et strobe Iris");
    let before = draft.build();
    assert_eq!(before.cells(), 4);
    draft.unfold();
    assert_eq!((draft.pixels.is_none(), draft.count(), draft.build()), (true, 15, before));
}

#[test]
fn a_pixel_never_parts_a_channel_from_its_fine_byte() {
    let mut draft = DraftMode::of(&mode("M", &[(Attribute::Red, Resolution::Fine, Home::ZERO), (Attribute::Green, Resolution::Coarse, Home::ZERO)]));
    assert!(!draft.repeat(1, 2, 4));
    assert!(!draft.repeat(0, 0, 4));
    assert!(draft.repeat(0, 1, 4));
    assert_eq!(draft.build().check(), Ok(()));
}

#[test]
fn what_is_missing_is_said() {
    let mut draft = Draft::new();
    assert_eq!(draft.problems(), ["il manque la marque", "il manque le modèle"]);
    draft.manufacturer = " Marque ".to_owned();
    draft.name = "Modèle".to_owned();
    assert!(draft.problems().is_empty());
    draft.modes.push(draft.modes[0].clone());
    draft.modes.push(DraftMode { name: " ".to_owned(), ..DraftMode::default() });
    assert_eq!(draft.problems(), ["deux modes s'appellent « Mode 1 »", "le mode 3 n'a pas de nom", "le mode «  » n'a aucun canal"]);
    draft.modes.truncate(1);
    assert!(draft.modes[0].repeat(0, 0, 600));
    assert_eq!(draft.problems(), ["le mode « Mode 1 » prend 600 canaux, un univers en a 512"]);
}

#[test]
fn a_colour_makes_the_wheel_it_needs() {
    let mut draft = Draft::new();
    let wheel = draft.modes[0].add(None, &Attribute::ColorWheel);
    let line = draft.modes[0].line_mut(wheel).unwrap();
    line.functions = ranges::even_notches(&ranges::whole("Color1", "Couleurs"), 0, 3, |n| format!("Couleur {n}"), Resolution::Coarse);
    draft.set_color(0, wheel, 0, 1, [255, 0, 0]);
    draft.set_color(0, wheel, 0, 2, [0, 255, 0]);
    draft.set_color(0, wheel, 0, 1, [255, 128, 0]);
    let function = draft.modes[0].line(wheel).unwrap().functions.all()[0].clone();
    assert_eq!(draft.wheels.len(), 1);
    assert_eq!(draft.wheels[0].slots.iter().map(|s| (s.name.as_str(), s.color)).collect::<Vec<_>>(), [("Couleur 2", Some([255, 128, 0])), ("Couleur 3", Some([0, 255, 0]))]);
    assert_eq!(function.sets.iter().map(|s| draft.color(function.wheel, s.slot)).collect::<Vec<_>>(), [None, Some([255, 128, 0]), Some([0, 255, 0])]);
}

#[test]
fn a_channel_becomes_another_one_with_its_ranges() {
    let mut draft = Draft::new().modes.remove(0);
    draft.set_attribute(at(0), "ColorAdd_WW");
    let line = draft.line(at(0)).unwrap();
    assert_eq!((&line.attribute, line.gdtf()), (&Attribute::White, "ColorAdd_WW"));
    draft.set_attribute(at(0), "Pan");
    assert_eq!(draft.line(at(0)).map(|l| (l.gdtf().to_owned(), l.functions.all()[0].attribute.clone())), Some(("Pan".to_owned(), "Pan".to_owned())));
    // A range that does something else keeps doing it.
    draft.set_attribute(at(0), "Dimmer");
    let line = draft.line_mut(at(0)).unwrap();
    line.functions = ranges::with(&ranges::split(&line.functions, 0, "Strobe", Resolution::Coarse), 1, |f| f.attribute = "Shutter1Strobe".to_owned());
    draft.set_attribute(at(0), "Color1");
    assert_eq!(draft.line(at(0)).unwrap().functions.all().iter().map(|f| f.attribute.as_str()).collect::<Vec<_>>(), ["Color1", "Shutter1Strobe"]);
}

#[test]
fn a_shutter_rests_open_once_its_course_says_where() {
    let mut draft = Draft::new().modes.remove(0);
    draft.set_attribute(at(0), "Shutter1");
    let closed = ranges::whole("Shutter1", "Fermé");
    draft.set_course(at(0), closed.clone());
    assert_eq!(draft.line(at(0)).unwrap().home, Home::ZERO);
    let course = ranges::begin_at(&ranges::split(&closed, 0, "Ouvert", Resolution::Coarse), 1, 200, Resolution::Coarse);
    draft.set_course(at(0), course.clone());
    assert_eq!(draft.line(at(0)).unwrap().home, Home::exact(200 * 257));
    // Chosen by hand: it stays.
    draft.line_mut(at(0)).unwrap().home = Home::exact(257);
    draft.set_course(at(0), course);
    assert_eq!(draft.line(at(0)).unwrap().home, Home::exact(257));
}

#[test]
fn fixtures_find_their_mode_again() {
    let mut draft = Draft::of(&builtin::types()[builtin::MOVING_HEAD], false, Motion::default());
    let old = draft.modes[0].name.clone();
    draft.modes.insert(0, DraftMode { name: "Nouveau".to_owned(), ..draft.modes[0].clone() });
    draft.modes[0].was = None;
    draft.modes[1].name = "Renommé".to_owned();
    assert_eq!(draft.mode_for(0, &old, true), Some(1));
    assert_eq!((draft.mode_for(0, &old, false), draft.mode_for(0, "Nouveau", false)), (None, Some(0)), "another type: by name");
}
