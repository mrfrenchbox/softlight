//! The lasers' rules on real shows: nothing lights up while the switch is
//! off, whatever the show asks; the blackout and the master at 0 cut them
//! at once, the blackout for good (it cuts the switch, and the switch
//! cannot be turned on during it); their shutter follows the intensity; a
//! laser is known by its
//! name or by the user's mark, kept in the show file, the switch never;
//! a mark is one undo step.

use std::path::Path;

use sl_engine::Frames;
use sl_show::{Address, Fixture, FixtureId, Position, builtin};

use crate::fixtures::Attribute;
use crate::history::History;
use crate::history::tests::Bench;
use crate::model::{Kind, Show};
use crate::patch_bridge::{Buffers, GroupChoice, add};
use crate::pixel_map::Sampled;
use crate::state::{Setting, Value};

/// A patch fixture of type `ty` (mode `mode`) at channel `channel` of
/// universe 1.
fn fixture(id: u32, ty: usize, mode: usize, channel: u16, name: &str) -> Fixture {
    Fixture { id: FixtureId(id), name: name.to_owned(), fixture_type: ty, mode, address: Some(Address { universe: 1, channel }), position: Position::default() }
}

/// A show with the built-in laser in « Motifs et rotations » at channel 1
/// (11 channels: the shutter, then pattern, rotation…), and an LED RGB at
/// channel 20.
fn rig() -> (Show, sl_show::Show) {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    add(&mut show, &mut patch, vec![fixture(1, builtin::LASER, 0, 1, "Laser jardin")], Kind::LedBar, &GroupChoice::Without).unwrap();
    add(&mut show, &mut patch, vec![fixture(2, builtin::RGB, 0, 20, "PAR")], Kind::LedBar, &GroupChoice::Without).unwrap();
    (show, patch)
}

/// The frames as each tick computes them.
fn dmx(show: &mut Show, patch: &sl_show::Show) -> Frames {
    crate::real_types::sync(show, patch);
    show.follow_lasers();
    crate::patch_bridge::frames(show, patch, &Sampled::default(), &mut Buffers::default())
}

/// The built-in laser cut: its shutter closed in the middle of « Fermé »
/// (0 to 49), every other channel at 0.
const CUT: [u8; 11] = [24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Channels `from..=to` of universe 1.
fn levels(frames: &Frames, channels: std::ops::RangeInclusive<u16>) -> Vec<u8> {
    let u = frames.universe(1).unwrap();
    channels.map(|c| u.levels.get(c).unwrap()).collect()
}

/// What a scene asks: the laser and the PAR lit, a pattern, a rotation.
fn lit(show: &mut Show) {
    for (setting, value) in [
        (Setting::FixtureIntensity(0), 1.0),
        (Setting::Attr(0, Attribute::Gobo1), 0.5),
        (Setting::Attr(0, Attribute::Gobo1Rotation), 0.8),
        (Setting::FixtureIntensity(1), 1.0),
    ] {
        show.output.set(setting, Value::Number(value));
    }
    show.output.set(Setting::FixtureColor(1), Value::Color(egui::Color32::WHITE));
}

#[test]
fn nothing_lights_up_while_the_switch_is_off_whatever_the_show_asks() {
    let (mut show, patch) = rig();
    lit(&mut show);
    let frames = dmx(&mut show, &patch);
    assert_eq!(levels(&frames, 1..=11), CUT, "every channel at 0, the shutter closed");
    assert_eq!(levels(&frames, 20..=22), [255; 3], "the other fixtures play");
    show.light_lasers();
    let frames = dmx(&mut show, &patch);
    assert_eq!(levels(&frames, 1..=3), [227, 128, 204], "open, its pattern, its rotation");
}

#[test]
fn the_blackout_cuts_the_switch_and_the_master_at_zero_holds_them() {
    let (mut show, patch) = rig();
    lit(&mut show);
    crate::real_types::sync(&mut show, &patch);
    show.light_lasers();
    show.blackout = true;
    let frames = dmx(&mut show, &patch);
    assert_eq!(levels(&frames, 1..=11), CUT);
    let mut out = sl_dmx::DmxFrame::default();
    frames.universe(1).unwrap().blacked_out_into(&mut out);
    assert_eq!(out.get(2), Ok(0), "the output's own blackout cuts the pattern too");
    show.blackout = false;
    assert!(!show.laser_on, "the blackout cut the switch: lifting it never lights them again");
    assert_eq!(levels(&dmx(&mut show, &patch), 1..=11), CUT, "still dark once the blackout is lifted");
    show.light_lasers();
    show.master = 0.0;
    assert_eq!(levels(&dmx(&mut show, &patch), 1..=11), CUT);
    assert!(show.laser_on, "the master at 0 holds them, the switch stays on");
    show.master = 0.4;
    assert_eq!(levels(&dmx(&mut show, &patch), 1..=1), [227], "above 0 the shutter opens");
}

#[test]
fn during_a_blackout_the_lasers_cannot_be_switched_on() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    show.blackout = true;
    show.light_lasers();
    assert!(!show.laser_on, "the blackout is lifted first");
    show.blackout = false;
    show.light_lasers();
    assert!(show.laser_on);
}

#[test]
fn its_shutter_follows_its_intensity() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    show.light_lasers();
    assert_eq!(levels(&dmx(&mut show, &patch), 1..=1), [24], "resting dark");
    show.output.set(Setting::FixtureIntensity(0), Value::Number(0.3));
    assert_eq!(levels(&dmx(&mut show, &patch), 1..=1), [227]);
    show.output.set(Setting::FixtureIntensity(0), Value::Number(0.0));
    assert_eq!(levels(&dmx(&mut show, &patch), 1..=1), [24], "closed where its table says");
}

#[test]
fn a_laser_is_offered_its_intensity_and_no_strobe_row() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    assert!(show.has_attribute(0, Attribute::Dimmer) && !show.has_attribute(0, Attribute::Strobe));
    assert_eq!(show.plan_strobe(0), crate::real_types::Flash::Steady, "never drawn as closed for a strobe nothing sets");
    // « Motifs et couleurs »: three channels nobody knows the use of.
    let mut patch = patch;
    add(&mut show, &mut patch, vec![fixture(3, builtin::LASER, 1, 40, "Laser cour")], Kind::LedBar, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    let real = show.real_types.of(2).unwrap();
    assert!(!real.others.iter().any(|n| n == "NoFeature"), "{:?}", real.others);
    assert!(!real.extras.iter().any(|a| matches!(a, sl_show::Attribute::Other(n) if n == "NoFeature")), "{:?}", real.extras);
}

#[test]
fn a_laser_is_known_by_its_name_or_by_the_user_s_mark() {
    let (mut show, mut patch) = rig();
    add(&mut show, &mut patch, vec![fixture(3, builtin::MOVING_HEAD, 0, 40, "Lyre")], Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    assert_eq!((show.is_laser(0), show.is_laser(1), show.is_laser(2)), (true, false, false));
    show.set_laser(&[2], true);
    show.set_laser(&[0], false);
    crate::real_types::sync(&mut show, &patch);
    assert_eq!((show.is_laser(0), show.is_laser(2)), (false, true), "marks win over names, at the next tick");
    assert!(show.real_types.drives_laser(3) && !show.real_types.drives_laser(1));
    assert!(show.real_types.of(2).unwrap().describe().ends_with(" · laser"));
}

#[test]
fn the_switch_goes_off_once_the_show_has_no_laser_left() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    show.light_lasers();
    assert!(show.laser_on);
    show.set_laser(&[0], false);
    dmx(&mut show, &patch);
    assert!(!show.laser_on);
    show.light_lasers();
    assert!(!show.laser_on, "nothing to light up");
}

#[test]
fn a_laser_of_the_patch_no_canvas_fixture_drives_is_cut_too() {
    let (mut show, mut patch) = rig();
    patch.apply(sl_show::Command::AddFixture(fixture(9, builtin::LASER, 0, 100, "Laser oublié"))).unwrap();
    let frames = dmx(&mut show, &patch);
    assert!(show.real_types.drives_laser(9));
    assert_eq!(levels(&frames, 100..=110), CUT);
}

#[test]
fn marks_are_kept_in_the_show_file_the_switch_never() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    show.set_laser(&[1], true);
    show.light_lasers();
    let text = crate::document::to_text(&show, &[]).unwrap();
    let (opened, _) = crate::document::from_text(&text, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!((opened.elements[0].laser, opened.elements[1].laser), (None, Some(true)), "guessed, then marked");
    assert!(!opened.laser_on, "off for every show opened");
    assert!(!text.contains("laser_on"));
    // A show saved before lasers: no mark at all, the laser guessed.
    let older = text.replace(",\"laser\":true", "");
    assert_ne!(older, text);
    let (opened, _) = crate::document::from_text(&older, Path::new("pas-de-materiaux"), &[]).unwrap();
    assert_eq!(opened.elements[1].laser, None);
}

#[test]
fn a_mark_is_one_undo_step() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    let history = History::new(&mut show, &patch, &[]);
    let mut bench = Bench { show, patch, history };
    bench.show.set_laser(&[0], false);
    assert!(bench.look());
    crate::real_types::sync(&mut bench.show, &bench.patch);
    assert!(!bench.show.is_laser(0));
    assert!(crate::history::tests::done(&bench.undo()));
    crate::real_types::sync(&mut bench.show, &bench.patch);
    assert!(bench.show.is_laser(0), "the mirror follows what the undo put back");
}

#[test]
fn images_of_the_lasers() {
    use egui::{Pos2, Vec2};
    let (mut show, mut patch) = rig();
    add(&mut show, &mut patch, vec![fixture(3, builtin::MOVING_HEAD, 0, 40, "Lyre")], Kind::MovingHead, &GroupChoice::Without).unwrap();
    show.set_laser(&[2], true);
    crate::real_types::sync(&mut show, &patch);
    let (mut listen, mut sound, mut palette) = (crate::listen::Listen::without_devices(), crate::sound::Sound::default(), false);
    let mut bar = |show: &mut Show, name: &str, width: f32| {
        crate::off_screen::picture(name, Vec2::new(width, 44.0), &[], |ui| {
            crate::bars::top_bar(ui, show, (&mut listen, &mut sound), &mut palette, crate::bars::DmxState::Off, crate::bars::Steps::default());
        });
    };
    bar(&mut show, "laser-barre-1900", 1900.0);
    bar(&mut show, "laser-barre-1680", 1680.0);
    show.light_lasers();
    bar(&mut show, "laser-barre-1900-allume", 1900.0);
    bar(&mut show, "laser-barre-1680-allume", 1680.0);
    show.cut_lasers();
    crate::off_screen::picture("laser-question", Vec2::new(700.0, 320.0), &[], |ui| {
        crate::laser_ui::ask(ui.ctx());
        crate::laser_ui::serve(ui.ctx(), &mut show);
    });
    // The inspector of the laser, the scene asking for its light.
    lit(&mut show);
    show.selection = std::iter::once(0).collect();
    crate::off_screen::picture("laser-inspecteur", Vec2::new(380.0, 640.0), &[], |ui| crate::inspector_fixtures::fixtures_panel(ui, &mut show, &mut patch, &mut crate::inspector_fixtures::pins::Pins::default()));
    // The plan: the two lasers, cut then lit.
    show.output.set(Setting::FixtureIntensity(2), Value::Number(1.0));
    show.output.set(Setting::Attr(2, Attribute::Pan), Value::Number(0.3));
    for (name, on) in [("laser-plan-coupe", false), ("laser-plan-allume", true)] {
        if on {
            show.light_lasers();
        }
        let (layers, sampled) = (crate::layers::Layers::default(), Sampled::default());
        let mut placed = crate::pixel_map::Placements::default();
        crate::off_screen::picture(name, Vec2::new(520.0, 360.0), &[], |ui| {
            let painter = ui.painter();
            let t = crate::canvas_draw::Transform { origin: Pos2::new(40.0, -260.0), zoom: 60.0 };
            let scene = crate::canvas_draw::Scene { show: &show, layers: &layers, t, time: 1.0 };
            let map = crate::pixel_map::PixelMap::new(&show, &sampled, &mut placed);
            for index in 0..show.elements.len() {
                crate::canvas_draw::draw_element(painter, &scene, &map, index, crate::canvas_draw::Highlight { selected: false, hovered: false, locating: false });
            }
        });
    }
}

#[test]
fn the_laser_cut_target_cuts_them_lights_while_they_may_shine_and_never_lights_them() {
    use sl_midi::feedback::Led;
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    let cut = crate::model::MidiTarget::laser_cut();
    assert_eq!(cut.drives.led(&show), Led::Off, "cut: nothing to cut");
    show.light_lasers();
    assert_eq!(cut.drives.led(&show), Led::On, "lit while the lasers may shine");
    cut.drives.fire(&mut show, 0.0);
    assert!(!show.laser_on);
    assert_eq!(cut.drives.led(&show), Led::Off);
    cut.drives.fire(&mut show, 0.0);
    cut.drives.set_unit(&mut show, 1.0);
    assert!(!show.laser_on, "pressed again, or a fader at the top: never lit");
    assert!(cut.drives.fires() && cut.drives.unit(&show).is_none() && cut.drives.exists(&show));
}

#[test]
fn the_right_click_of_the_laser_button_assigns_a_control_that_cuts_them() {
    let (mut show, patch) = rig();
    crate::real_types::sync(&mut show, &patch);
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let mut time = 0.0;
    let mut frame = |show: &mut Show, events: Vec<egui::Event>| {
        time += 0.03;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(400.0, 300.0));
        let input = egui::RawInput { time: Some(time), events, screen_rect: Some(screen), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| crate::laser_ui::top_button(ui, show, false));
        output.textures_delta.clear();
        output
    };
    let click = |at: egui::Pos2, button: egui::PointerButton| {
        let press = move |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
        [vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)]]
    };
    let switch = crate::off_screen::places_in(&frame(&mut show, Vec::new()), "Laser coupé").first().copied().expect("the switch is drawn");
    for events in click(switch, egui::PointerButton::Secondary) {
        frame(&mut show, events);
    }
    let entry = crate::off_screen::places_in(&frame(&mut show, Vec::new()), "Assigner au MIDI").first().copied().expect("its right-click offers a control");
    for events in click(entry, egui::PointerButton::Primary) {
        frame(&mut show, events);
    }
    assert_eq!(show.midi_learn.as_ref().map(|target| target.key.as_str()), Some("laser:cut"), "the next control moved will cut them");
    assert!(!show.laser_on && !crate::laser_ui::asking(&ctx), "the right-click neither lights them nor asks to");
}

/// A ShowNET laser in mode `mode` at channel 1, everything a scene can ask
/// of it at full: every row it is offered.
fn shownet(mode: usize) -> (Show, sl_show::Show) {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    add(&mut show, &mut patch, vec![fixture(1, builtin::SHOWNET, mode, 1, "Jardin")], Kind::LedBar, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    (show, patch)
}

#[test]
fn a_shownet_laser_is_dark_until_the_switch_then_follows_intensity_and_colour() {
    for (mode, channels) in [(0, 19), (1, 34)] {
        let (mut show, patch) = shownet(mode);
        assert!(show.is_laser(0), "known by its name");
        show.output.set(Setting::FixtureIntensity(0), Value::Number(1.0));
        show.output.set(Setting::FixtureColor(0), Value::Color(egui::Color32::from_rgb(255, 0, 0)));
        show.output.set(Setting::Attr(0, Attribute::Gobo1), Value::Number(1.0));
        assert_eq!(levels(&dmx(&mut show, &patch), 1..=channels), vec![0; usize::from(channels)], "cut");
        show.light_lasers();
        let sent = levels(&dmx(&mut show, &patch), 1..=channels);
        assert_eq!(sent[..2], [255, 255], "its intensity, its pattern");
        if mode == 1 {
            assert_eq!(sent[2..9], [128, 128, 0, 128, 0, 128, 0], "normal speed, centred, straight");
            assert_eq!(sent[12..16], [255, 255, 0, 0], "the scene's red");
        }
        show.output.set(Setting::FixtureIntensity(0), Value::Number(0.0));
        assert_eq!(levels(&dmx(&mut show, &patch), 1..=1), [0]);
    }
}

#[test]
fn nothing_a_show_asks_reaches_the_settings_of_a_shownet_laser() {
    for (mode, rows, left) in [(0, 13, 14..=17), (1, 11, 18..=34)] {
        let (mut show, patch) = shownet(mode);
        show.light_lasers();
        let offered: Vec<Attribute> = Attribute::ALL.into_iter().filter(|a| show.has_attribute(0, *a)).collect();
        assert_eq!(offered.len(), rows, "every line of the chart but those left alone has its row: {offered:?}");
        for attribute in offered {
            show.output.set(Setting::Attr(0, attribute), Value::Number(1.0));
        }
        show.output.set(Setting::FixtureIntensity(0), Value::Number(1.0));
        let sent = levels(&dmx(&mut show, &patch), left.clone());
        assert!(sent.iter().all(|v| *v == 0), "{left:?}: {sent:?}");
    }
}
