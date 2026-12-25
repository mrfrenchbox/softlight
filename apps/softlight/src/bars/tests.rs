//! The bars' tests: the status bar's lights and frame rate, the beat, and
//! the top bar on one row or two as the window is resized, with its
//! pictures (`SOFTLIGHT_IMAGES=<dossier> cargo test -p softlight
//! images_of_the_top_bar`).

use super::*;

#[test]
fn the_ai_shows_in_the_status_bar_only_when_allowed() {
    use crate::ai_bridge::Status;
    assert!(ai_status(Status::Off).is_none());
    assert_eq!(ai_status(Status::Waiting).map(|s| s.1), Some("IA · en attente"));
    assert_eq!(ai_status(Status::Connected(2)).map(|s| s.1), Some("IA connectée"));
}

#[test]
fn the_frame_rate_says_when_softlight_is_held_back_behind() {
    let (usual, hint) = frame_rate_text(59.6, false);
    assert_eq!(usual.text(), "60 img/s");
    assert!(hint.starts_with("Performances"));
    let (slowed, hint) = frame_rate_text(15.2, true);
    assert!(slowed.text().ends_with("15 img/s · arrière-plan"), "{}", slowed.text());
    assert_eq!(hint, crate::perf_window::BEHIND_ADVICE, "the reason and what to do, on hover");
}

/// The top bar's panel as the window draws it (`DesignApp::top_panel`),
/// eight frames for each width in turn, as a window being resized.
/// Returns where the bar's fit settled at each width.
fn resized(widths: &[f32]) -> Vec<crate::bar_fit::Fit> {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let (mut listen, mut sound, mut palette) = (crate::listen::Listen::without_devices(), crate::sound::Sound::default(), false);
    let mut time = 0.0;
    widths
        .iter()
        .map(|&width| {
            for _ in 0..8 {
                time += 0.1;
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 700.0))), time: Some(time), ..Default::default() };
                let mut shown = ctx.run_ui(input, |ui| {
                    egui::Panel::top("top")
                        .exact_size(top_bar_height(ui.ctx()))
                        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)))
                        .show(ui, |ui| top_bar(ui, &mut show, (&mut listen, &mut sound), &mut palette, DmxState::Off, Steps::default()));
                });
                // No graphics card here to take the letters' pictures.
                shown.textures_delta.clear();
            }
            crate::bar_fit::read(&ctx, fit_id())
        })
        .collect()
}

#[test]
fn the_top_bar_takes_one_row_two_or_short_labels_as_the_window_allows() {
    // 1900: a wide screen; 1470: a 14-inch laptop; 1100: the narrowest
    // window softlight lets itself be made.
    let [wide, laptop, narrow] = resized(&[1900.0, 1470.0, 1100.0])[..] else { unreachable!() };
    assert!(!wide.short && !wide.two_rows, "full labels on one row: {wide:?}");
    assert!(laptop.short && !laptop.two_rows, "short labels on one row: {laptop:?}");
    assert!(narrow.short && narrow.two_rows, "short labels on two rows: {narrow:?}");
}

#[test]
fn the_top_bar_comes_back_to_one_row_when_the_window_widens() {
    let [narrow, laptop, wide] = resized(&[1100.0, 1470.0, 1900.0])[..] else { unreachable!() };
    assert!(narrow.two_rows);
    assert!(laptop.short && !laptop.two_rows, "one row again: {laptop:?}");
    assert!(!wide.short && !wide.two_rows, "the full labels again: {wide:?}");
}

#[test]
fn the_top_bars_panel_grows_only_on_two_rows() {
    let ctx = egui::Context::default();
    assert!((top_bar_height(&ctx) - ONE_ROW).abs() < f32::EPSILON, "one row until the bar was measured");
    // Too wide for 1100 points, then still too wide with short labels.
    for needed in [1500.0, 1300.0] {
        crate::bar_fit::keep(&ctx, fit_id(), crate::bar_fit::read(&ctx, fit_id()), needed, 1100.0);
    }
    assert!((top_bar_height(&ctx) - TWO_ROWS).abs() < f32::EPSILON);
}

/// The top bar of an empty show, as its panel holds it: full, short,
/// then on two rows (`bar_fit.rs`). The designed window is 1680 points
/// wide, a 14-inch laptop's about 1470, the narrowest 1100. Then with
/// the guest mode on, and with a laser: its switch joins the first row.
#[test]
fn images_of_the_top_bar() {
    use sl_show::{Address, Fixture, FixtureId, Position, builtin};
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let (mut listen, mut sound, mut palette) = (crate::listen::Listen::without_devices(), crate::sound::Sound::default(), false);
    let laser = Fixture { id: FixtureId(1), name: "Laser".to_owned(), fixture_type: builtin::LASER, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() };
    let pictures = [("1900", 1900.0, false), ("1680", 1680.0, false), ("1470", 1470.0, false), ("1280", 1280.0, false), ("1100", 1100.0, false), ("1100-invite", 1100.0, true), ("1100-laser", 1100.0, false), ("1470-laser", 1470.0, false)];
    for (name, width, guest) in pictures {
        if name == "1100-laser" {
            let mut patch = sl_show::Show::new();
            crate::patch_bridge::add(&mut show, &mut patch, vec![laser.clone()], crate::model::Kind::LedBar, &crate::patch_bridge::GroupChoice::Without).unwrap();
            crate::real_types::sync(&mut show, &patch);
        }
        show.guest_mode = guest;
        crate::off_screen::picture(&format!("barre-{name}"), Vec2::new(width, 100.0), &[], |ui| {
            // The panel's room inside its margins (`panel_frame`).
            let room = Vec2::new(ui.available_width(), top_bar_height(ui.ctx()) - 16.0);
            ui.allocate_ui(room, |ui| top_bar(ui, &mut show, (&mut listen, &mut sound), &mut palette, DmxState::Off, Steps::default()));
        });
    }
}

#[test]
fn beat_cycles_through_four_beats() {
    assert_eq!(beat_index(0.0), 0);
    assert_eq!(beat_index(1.0), 1);
    assert_eq!(beat_index(3.5), 3);
    assert_eq!(beat_index(4.0), 0);
}
