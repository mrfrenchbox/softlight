//! Proof that a show made before pixel cells existed sends exactly the
//! same DMX as before: a patch of every older built-in type and a GDTF
//! type, saved, opened again, then played from the canvas. The expected
//! frames were captured with softlight as it was before cells (commit
//! c0324b0). That a file of the older format (2) opens to the very same
//! patch is tested in `sl-store`
//! (`a_show_saved_before_pixels_opens_and_sends_exactly_as_before`).
//!
//! Test only: run by `cargo test`, never by the program.

use std::path::Path;

use sl_engine::Frames;
use sl_show::{Address, Fixture, FixtureId, Position, ShowData, builtin};

use super::{Buffers, GroupChoice, add, frames};
use crate::model::{Kind, Show};
use crate::state::{Setting, Value};

/// What `frames` sent for the show below before cells existed: per
/// universe, every channel above 0 (`channel:value`), then the channels
/// the blackout cuts.
const BEFORE: &str = "U1 1:204 2:102 3:102 4:204 6:204 10:204 11:204 12:255 14:255 16:89 17:153 18:153 19:153 21:163 22:255 25:51 26:128 \
                      | intensités 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 21\n\
                      U2 1:204 3:204 | intensités 1 2 3 4\n";

/// Every channel above 0 and the intensity channels of each universe.
fn picture(frames: &Frames) -> String {
    let mut text = String::new();
    for universe in &frames.universes {
        text.push_str(&format!("U{}", universe.universe));
        for channel in 1..=sl_dmx::DMX_SLOT_COUNT {
            let level = universe.levels.get(channel).unwrap_or(0);
            if level > 0 {
                text.push_str(&format!(" {channel}:{level}"));
            }
        }
        text.push_str(" | intensités");
        for channel in (1..=sl_dmx::DMX_SLOT_COUNT).filter(|c| universe.intensities.contains(*c)) {
            text.push_str(&format!(" {channel}"));
        }
        text.push('\n');
    }
    text
}

/// A fixture of `ty` in `mode` at `channel` of `universe` (`None`: not
/// patched).
fn fixture(id: u32, ty: usize, mode: usize, at: Option<(u16, u16)>) -> Fixture {
    let address = at.map(|(universe, channel)| Address { universe, channel });
    Fixture { id: FixtureId(id), name: format!("F{id}"), fixture_type: ty, mode, address, position: Position::default() }
}

/// The patch: the four older built-in types in each of their modes, the
/// generic RGBW GDTF file kept in the repository, one fixture left
/// unpatched. Returns the patch and the canvas holding its fixtures.
fn old_rig() -> (Show, sl_show::Show) {
    let gdtf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import/Generic@RGBW8@test.gdtf");
    let rgbw8 = sl_gdtf::read_file(&gdtf).unwrap().fixture_type;
    let mut types: Vec<sl_show::FixtureType> = builtin::types().into_iter().take(4).collect();
    types.push(rgbw8);
    let data = ShowData { patch: sl_show::Patch { types, fixtures: Vec::new() }, master: 1.0, ..ShowData::default() };
    let mut patch = sl_show::Show::from_data(data);
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    let fixtures = vec![
        fixture(1, builtin::DIMMER, 0, Some((1, 1))),
        fixture(2, builtin::DIMMER, 1, Some((1, 2))),
        fixture(3, builtin::RGB, 0, Some((1, 4))),
        fixture(4, builtin::RGBW, 0, Some((1, 7))),
        fixture(5, builtin::RGBW, 1, Some((1, 11))),
        fixture(6, builtin::MOVING_HEAD, 0, Some((1, 16))),
        fixture(7, 4, 0, Some((2, 1))),
        fixture(8, builtin::MOVING_HEAD, 0, None),
    ];
    add(&mut show, &mut patch, fixtures, Kind::LedBar, &GroupChoice::Without).unwrap();
    (show, patch)
}

/// The canvas settings played: intensities, colours (one per fixture),
/// a moving head placed, pixel mapping off, master at 80 %.
fn play(show: &mut Show) {
    let colors = [(255, 140, 38), (255, 255, 255), (255, 0, 255), (255, 255, 255), (255, 0, 255), (255, 255, 255), (255, 0, 255), (0, 255, 0)];
    let levels = [1.0, 0.5, 1.0, 1.0, 1.0, 0.8, 1.0, 1.0];
    for (index, ((r, g, b), level)) in colors.into_iter().zip(levels).enumerate() {
        show.output.set(Setting::FixtureIntensity(index), Value::Number(level));
        show.output.set(Setting::FixtureColor(index), Value::Color(egui::Color32::from_rgb(r, g, b)));
        show.output.set(Setting::FixturePixelMap(index), Value::Flag(false));
    }
    for (attribute, value) in [(crate::fixtures::Attribute::Pan, 0.35), (crate::fixtures::Attribute::Tilt, 0.6), (crate::fixtures::Attribute::Zoom, 0.2)] {
        show.output.set(Setting::Attr(5, attribute), Value::Number(value));
    }
    show.master = 0.8;
}

#[test]
fn an_old_show_sends_the_same_frames_as_before() {
    let (mut show, patch) = old_rig();
    // Saved, then opened again.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ancien.softlight");
    sl_store::save(&path, &sl_store::ShowFile { data: patch.data(), parts: std::collections::BTreeMap::new() }).unwrap();
    let opened = sl_show::Show::from_data(sl_store::load(&path).unwrap().data);
    play(&mut show);
    crate::real_types::sync(&mut show, &opened);
    assert_eq!(picture(&frames(&show, &opened, &crate::pixel_map::Sampled::default(), &mut Buffers::default())), BEFORE);
}
