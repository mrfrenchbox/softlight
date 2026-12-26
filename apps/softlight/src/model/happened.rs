//! What happened in the show that another program may follow
//! (`crate::osc`): scenes launched, bar lines placed by a tap, colours
//! given by hand. Counted, whoever did it (a click, Go, the rotation, a
//! timeline, MIDI, a phone, a gamepad, the AI), so a reader sees what is
//! new since it last looked. Never saved: an opened show starts from
//! nothing.
//!
//! Counted where it happens: `launch` (`playback.rs`), `tap` (`tempo.rs`)
//! and `set_by_hand` (`by_hand.rs`), on whichever thread plays the show,
//! under the application's lock.

use super::*;
use crate::real_types::channels::Mixing;

/// See the module's header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Happened {
    /// Scenes launched.
    pub launches: u64,
    /// Bar lines placed by a tap that counted.
    pub downbeats: u64,
    /// Colours given by hand to a fixture that shows a hue (not a white
    /// emitter alone, not a colour wheel's slot), and the last of them.
    pub colors: u64,
    pub color: [u8; 3],
}

impl Show {
    /// What happened so far.
    #[must_use]
    pub const fn happened(&self) -> Happened {
        self.happened
    }

    /// Counts a colour given by hand (`set_by_hand`), when it is one.
    pub(super) fn note_hand_color(&mut self, setting: Setting, value: &Value) {
        let (Setting::FixtureColor(index), Value::Color(color)) = (setting, value) else { return };
        let white_only = self.real_types.of(index).is_some_and(|real| real.color.mixing == Mixing::White);
        if !white_only {
            self.happened.colors = self.happened.colors.wrapping_add(1);
            self.happened.color = [color.r(), color.g(), color.b()];
        }
    }

    /// Counts a scene launched (`launch`).
    pub(super) const fn note_launched(&mut self) {
        self.happened.launches = self.happened.launches.wrapping_add(1);
    }

    /// Counts a bar line placed by a tap (`tap`).
    pub(super) const fn note_downbeat(&mut self) {
        self.happened.downbeats = self.happened.downbeats.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_taps_and_colours_by_hand_are_counted_whoever_makes_them() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        let before = show.happened();
        show.launch_scene(0);
        show.go();
        assert_eq!(show.happened().launches, before.launches + 2);
        show.tap(10.0);
        show.tap(10.5);
        show.tap(10.55);
        assert_eq!(show.happened().downbeats, before.downbeats + 2, "a tap bounced places nothing");
        show.downbeat_at(11.0);
        assert_eq!(show.happened().downbeats, before.downbeats + 2, "another program's is not counted");
        // Out of the patch: shown on the plan in the colour given.
        let fixture = 0;
        assert!(show.real_types.of(fixture).is_none());
        show.set_from_controller(Setting::FixtureColor(fixture), Value::Color(Color32::from_rgb(255, 40, 0)));
        assert_eq!(show.happened().colors, before.colors + 1);
        assert_eq!(show.happened().color, [255, 40, 0]);
        show.set_by_hand(Setting::FixtureIntensity(fixture), Value::Number(0.5));
        assert_eq!(show.happened().colors, before.colors + 1, "not a colour");
    }
}
