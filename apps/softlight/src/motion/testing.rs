//! Shows for the movement tests: fixtures « hors patch », a patched Hero
//! Spot 90 from the hand-written description in `gdtf-a-tester`.

use std::path::Path;

use super::fit::BEATS_PER_BAR;
use crate::fixtures::{AttributeEffect, Profile, Wave};
use crate::model::{Element, Kind, Show};

/// A show with fixtures « hors patch » of these profiles, at 120 BPM.
pub fn show_of(profiles: &[Profile]) -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    for (i, profile) in profiles.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)] // a few fixtures
        let x = i as f32;
        show.elements.push(Element { name: format!("Lyre {}", i + 1), kind: Kind::MovingHead, profile: *profile, group: None, pos: egui::Pos2::new(x, 1.0), address: String::new(), locked: false, fixture: None, bar: crate::model::Bar::DEFAULT, laser: None, mount: crate::model::Mount::DEFAULT });
    }
    show.bpm = 120.0;
    show
}

/// A sine over `beats`, full travel, from the start of its cycle.
pub fn sine(beats: f32) -> AttributeEffect {
    AttributeEffect { wave: Wave::Sine, bars: beats / BEATS_PER_BAR, size: 1.0, phase: 0.0, adapt: true }
}

/// What a sine of `beats` per cycle around the middle gives at `beat`.
pub fn sine_at(beat: f32, beats: f32) -> f32 {
    0.5 + (beat / beats * std::f32::consts::TAU).sin() * 0.5
}

/// The hand-written description of the Varytec Hero Spot 90, read. The
/// file is in the repository: missing, the test fails.
pub fn hero_description() -> sl_gdtf::Description {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gdtf-a-tester/Varytec@Hero_Spot_90@softlight/description.xml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    sl_gdtf::description::parse(&text).unwrap()
}

/// A show with one Hero Spot 90 in its 16-channel mode, patched, added
/// through the add dialog's path (`patch_bridge::add`). `read_in_dialog`:
/// its file was read with « Fichier GDTF… » just before (what it says of
/// the movement waits for the fixtures to be added).
pub fn hero_show(read_in_dialog: bool) -> (Show, sl_show::Show) {
    use crate::patch_bridge::{GroupChoice, add};
    let read = hero_description();
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    if read_in_dialog {
        show.motion_live.file_read(&read.fixture_type.manufacturer, &read.fixture_type.name, read.motion);
    }
    let mut patch = sl_show::Show::new();
    patch.apply(sl_show::Command::AddType(read.fixture_type)).unwrap();
    let index = patch.patch().types.len() - 1;
    let fixture = sl_show::Fixture { id: sl_show::FixtureId(1), name: "Hero".to_owned(), fixture_type: index, mode: 0, address: None, position: sl_show::Position::default() };
    add(&mut show, &mut patch, vec![fixture], Kind::MovingHead, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    (show, patch)
}
