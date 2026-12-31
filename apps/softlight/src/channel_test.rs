//! « Essayer les canaux » in the fixture editor: raw levels, one per DMX
//! channel, sent to a real fixture in the place of what the show gives it,
//! to see what each of its channels does before its description is right.
//!
//! The levels have the last word over scenes, cues and hands, never over
//! what cuts the light: nothing of a test goes out during the blackout,
//! with the master at 0, in Live, or for a laser while the lasers may not
//! light up (`Show::lasers_armed`). A test only touches the channels of the
//! fixture it is for: those of the other fixtures stay theirs, even when
//! the description being tried is longer than the real fixture.
//!
//! The editor (`fixture_editor`) puts the test in `Show::channel_test` in
//! every frame it is drawn; the bottom panel takes it away once another
//! panel is chosen, the tick once in Live, and a new show has none: the
//! editor then ends the trial, which never starts again by itself. `apply` runs at the end of
//! every tick (`tick.rs`), under the application's lock, on the window's
//! thread or the playback thread. Never saved.

use sl_engine::{ChannelMask, Frames, UniverseFrame};
use sl_show::{Address, FixtureId, Patch};

use crate::model::{Mode, Show};

/// The levels being tried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelTest {
    /// Where the fixture's first channel is.
    pub address: Address,
    /// The fixture of the patch it is; `None`: one not in the patch.
    pub fixture: Option<FixtureId>,
    /// One level per channel, from the address on.
    pub levels: Vec<u8>,
    /// The type being described is a laser.
    pub laser: bool,
}

/// Why a test sends nothing right now, for the user; `None` when it does.
#[must_use]
pub fn held(show: &Show, test: &ChannelTest) -> Option<&'static str> {
    let laser = test.laser || test.fixture.is_some_and(|id| show.real_types.drives_laser(id.0));
    if show.mode == Mode::Live {
        Some("pas d'essai en Live : repasse en Édition (touche E)")
    } else if show.blackout {
        Some("retenu par le noir d'urgence")
    } else if show.master <= 0.0 {
        Some("retenu par le master à 0")
    } else if laser && !show.lasers_armed() {
        Some("c'est un laser : allume d'abord « Laser » en haut")
    } else {
        None
    }
}

/// The channels of `test`'s universe that belong to other fixtures.
fn taken(patch: &Patch, test: &ChannelTest) -> ChannelMask {
    let mut taken = ChannelMask::default();
    let others = patch.fixtures.iter().filter(|f| Some(f.id) != test.fixture);
    for fixture in others {
        let Some(at) = fixture.address.filter(|a| a.universe == test.address.universe) else { continue };
        let footprint = patch.types.get(fixture.fixture_type).and_then(|t| t.modes.get(fixture.mode)).map_or(0, sl_show::Mode::footprint);
        (at.channel..at.channel.saturating_add(footprint)).for_each(|channel| taken.insert(channel));
    }
    taken
}

/// Puts the show's test, if it has one that may go out, over what the show
/// gives.
pub fn apply(show: &Show, patch: &Patch, frames: &mut Frames) {
    let Some(test) = show.channel_test.as_ref().filter(|t| held(show, t).is_none()) else { return };
    let taken = taken(patch, test);
    let universe = test.address.universe;
    if frames.universe(universe).is_none() {
        frames.universes.push(UniverseFrame::new(universe));
    }
    let Some(frame) = frames.universes.iter_mut().find(|u| u.universe == universe) else { return };
    for (channel, level) in (test.address.channel..).zip(&test.levels) {
        if !taken.contains(channel) {
            // Cut as if there was no test: many boxes repeat for ever the
            // look sent, light cut, when the output stops.
            let without = if frame.intensities.contains(channel) { frame.cut.get(channel) } else { frame.levels.get(channel) };
            // Past 512, there is nothing to set.
            let _ = frame.cut.set(channel, without.unwrap_or(0));
            frame.intensities.insert(channel);
            let _ = frame.levels.set(channel, *level);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sl_show::{Command, Fixture, Position, builtin};

    use super::*;

    fn fixture(id: u32, fixture_type: usize, channel: u16) -> Command {
        Command::AddFixture(Fixture { id: FixtureId(id), name: "P".to_owned(), fixture_type, mode: 0, address: Some(Address { universe: 1, channel }), position: Position::default() })
    }

    /// Two RGB at 1 and 4, and a test of six channels on the first.
    fn stage() -> (Show, sl_show::Show) {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut patch = sl_show::Show::new();
        patch.apply(fixture(1, builtin::RGB, 1)).unwrap();
        patch.apply(fixture(2, builtin::RGB, 4)).unwrap();
        show.master = 1.0;
        show.channel_test = Some(ChannelTest { address: Address { universe: 1, channel: 1 }, fixture: Some(FixtureId(1)), levels: vec![10, 20, 30, 40, 50, 60, 70], laser: false });
        (show, patch)
    }

    fn sent(show: &Show, patch: &sl_show::Show) -> Vec<u8> {
        let mut frames = Frames { universes: vec![UniverseFrame::new(1)] };
        apply(show, patch.patch(), &mut frames);
        (1..=8).map(|c| frames.universe(1).unwrap().levels.get(c).unwrap()).collect()
    }

    #[test]
    fn a_test_reaches_its_fixture_and_nobody_else_s_channels() {
        let (mut show, patch) = stage();
        assert_eq!(sent(&show, &patch), [10, 20, 30, 0, 0, 0, 70, 0], "4 to 6 are the second fixture's");
        show.channel_test.as_mut().unwrap().address.channel = 510;
        let mut frames = Frames::default();
        apply(&show, patch.patch(), &mut frames);
        assert_eq!(frames.universe(1).unwrap().levels.get(512), Ok(30), "its universe is made, and ends at 512");
        show.channel_test = None;
        assert_eq!(sent(&show, &patch), [0; 8]);
    }

    #[test]
    fn the_look_left_when_the_output_stops_has_nothing_of_a_test() {
        let (show, patch) = stage();
        // The show gives 1 a light, 2 a place, 3 a shutter that closes at 20.
        let mut before = UniverseFrame::new(1);
        [(1, 200), (2, 128), (3, 90)].into_iter().for_each(|(c, v)| before.levels.set(c, v).unwrap());
        [1, 3].into_iter().for_each(|c| before.intensities.insert(c));
        before.cut.set(3, 20).unwrap();
        let mut frames = Frames { universes: vec![before.clone()] };
        apply(&show, patch.patch(), &mut frames);
        assert_ne!(frames.universes[0].levels, before.levels);
        let dark = |frame: &UniverseFrame| {
            let mut out = sl_dmx::DmxFrame::default();
            frame.blacked_out_into(&mut out);
            out
        };
        assert_eq!(dark(&frames.universes[0]), dark(&before));
        // At an address where the show has nothing.
        let mut show = show;
        show.channel_test = Some(ChannelTest { address: Address { universe: 2, channel: 1 }, fixture: None, levels: vec![255; 4], laser: false });
        let mut frames = Frames::default();
        apply(&show, patch.patch(), &mut frames);
        assert_eq!(dark(frames.universe(2).unwrap()), sl_dmx::DmxFrame::default());
    }

    #[test]
    fn what_cuts_the_light_cuts_a_test() {
        let (show, patch) = stage();
        let cut = |change: &dyn Fn(&mut Show)| {
            let mut show = Show::empty(Path::new("pas-de-materiaux"));
            show.master = 1.0;
            show.channel_test.clone_from(&stage().0.channel_test);
            change(&mut show);
            sent(&show, &patch) == [0; 8]
        };
        assert_ne!(sent(&show, &patch), [0; 8]);
        assert!(cut(&|s| s.blackout = true));
        assert!(cut(&|s| s.master = 0.0));
        assert!(cut(&|s| s.mode = Mode::Live));
        assert!(cut(&|s| s.channel_test.as_mut().unwrap().laser = true), "a laser with the switch off");
        assert!(!cut(&|_| {}));
    }

    #[test]
    fn a_laser_of_the_patch_stays_cut_whatever_the_draft_says() {
        let (mut show, mut patch) = stage();
        patch.apply(fixture(3, builtin::LASER, 100)).unwrap();
        crate::real_types::sync(&mut show, &patch);
        let test = ChannelTest { address: Address { universe: 1, channel: 100 }, fixture: Some(FixtureId(3)), levels: vec![255], laser: false };
        assert!(held(&show, &test).is_some());
        show.laser_on = true;
        assert_eq!(held(&show, &test), None);
    }
}
