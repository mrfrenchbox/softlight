//! Lasers: which canvas fixtures are lasers, the one switch that lets them
//! light up (« Laser » in the top bar, `laser_ui.rs`), and what softlight
//! gives them.
//!
//! A fixture is a laser when the user said so (`Element::laser`: the add
//! dialog's « C'est un laser », the right-click menu), else when its type
//! is named so: « laser » in its maker or its model, even in a show saved
//! before softlight knew lasers, so such a fixture stays dark until the
//! user switches the lasers on. A fixture « hors patch » is one only when
//! marked (nothing is sent to it anyway). A patch fixture no canvas
//! fixture drives is one when its type is named so: it is cut as well.
//!
//! The switch (`Show::laser_on`) is off at launch, for every show opened,
//! once the show has no laser left and at a blackout (`follow_lasers`, at
//! every tick); it is never saved. Only a click on the top bar, then a
//! confirmation, turns it on, never during a blackout: no MIDI control,
//! phone, gamepad or AI can. Lifting the blackout therefore never lights
//! the lasers again: a human switches them back on (the user's choice of
//! 25 December 2026, safer than lasers coming back on their own). The
//! master at 0 only holds them: they come back when it rises, like the
//! rest of the light. While the
//! lasers may not light up (switch off, blackout, master at 0: `armed`),
//! every channel of every laser is at 0 but those that move it, its
//! shutter closed where its file says (`sl_show::Lasers`, the last word
//! before the DMX, whatever scenes, cues, timelines and hands ask).
//!
//! A « Laser » output (`outputs::OutputKind::Laser`, through its box) obeys
//! the same switch: `laser_output.rs` sends the dark while the lasers may
//! not light up.
//!
//! What a laser is offered (`offered`): its intensity whenever its shutter
//! can open, even without a dimmer, and no Strobe row unless its shutter
//! strobes. Its shutter then opens with the intensity and closes at 0
//! (`shutter`).
//!
//! Which fixtures are lasers is worked out with the mirror of the patch
//! (`real_types::RealTypes::sync`, when the patch or a mark changes);
//! `gather` hands the list to the DMX at every tick
//! (`patch_bridge::frames`), under the application's lock, on the window's
//! thread or the playback thread.

use sl_show::{FixtureId, Lasers};

use crate::fixtures::{AttrSet, Attribute};
use crate::model::{Show, attr_setting};
use crate::real_types::RealType;
use crate::real_types::courses::{Courses, unit};

/// Whether a fixture type is a laser by its name: « laser » in its maker or
/// its model, whatever the case.
#[must_use]
pub fn named(maker: &str, model: &str) -> bool {
    [maker, model].iter().any(|name| name.to_lowercase().contains("laser"))
}

/// What a laser of a mode is offered, from what any fixture of that mode
/// would be (`patch_bridge::offered`) and its channels' courses: its
/// intensity as soon as its shutter can open; its strobe only when its
/// shutter strobes (a party laser's first channel is no strobe).
#[must_use]
pub fn offered(attributes: AttrSet, courses: &Courses) -> AttrSet {
    let with_light = if courses.shutter_open.is_some() { attributes.with(Attribute::Dimmer) } else { attributes };
    let strobes = courses.get(Attribute::Strobe).and_then(|c| c.shutter.as_ref()).is_some_and(|s| s.strobe.is_some());
    if strobes { with_light } else { with_light.without(Attribute::Strobe) }
}

/// What a laser's shutter channel is given (0..1): closed while its
/// intensity is at 0 (where its file says, else 0), open above it, or the
/// canvas' strobe when its shutter strobes and the canvas sets one. With no
/// open position known: the canvas' strobe if it sets one, else nothing
/// (its resting value). `real`: its type, a laser's.
#[must_use]
pub fn shutter(show: &Show, index: usize, real: &RealType) -> Option<f32> {
    let strobe = (real.attributes.has(Attribute::Strobe) && show.output.contains(attr_setting(index, Attribute::Strobe))).then(|| show.attr(index, Attribute::Strobe));
    let Some(open) = real.courses.shutter_open else { return strobe };
    if show.attr(index, Attribute::Dimmer) <= 0.0 {
        return Some(real.courses.shutter_closed.map_or(0.0, unit));
    }
    Some(strobe.unwrap_or_else(|| unit(open)))
}

/// The lasers of the patch and whether they may light up, for the DMX of
/// this tick (`render_cells`). Allocates nothing once `lasers` has held as
/// many.
pub fn gather(show: &Show, lasers: &mut Lasers) {
    lasers.reset(show.lasers_armed());
    for (number, closed) in show.real_types.lasers() {
        lasers.add(FixtureId(*number), *closed);
    }
}

impl Show {
    /// Whether canvas fixture `index` is a laser (see the module doc).
    #[must_use]
    pub fn is_laser(&self, index: usize) -> bool {
        match self.real_types.of(index) {
            Some(real) => real.laser,
            None => self.elements.get(index).is_some_and(|e| e.laser == Some(true)),
        }
    }

    /// Whether the patch has a laser, or an output is one: the top bar then
    /// shows the switch.
    #[must_use]
    pub fn has_laser(&self) -> bool {
        !self.real_types.lasers().is_empty() || self.outputs.iter().any(|o| o.kind == crate::outputs::OutputKind::Laser)
    }

    /// Whether the lasers may light up now: the switch on, no blackout, the
    /// master above 0.
    #[must_use]
    pub fn lasers_armed(&self) -> bool {
        self.laser_on && !self.blackout && self.master > 0.0
    }

    /// The fixtures `fixtures` are lasers (`true`) or not, as the user says:
    /// kept whatever their type's name. The mirror of the patch, which
    /// lists the lasers, is built again at the next tick.
    pub fn set_laser(&mut self, fixtures: &[usize], laser: bool) {
        for &index in fixtures {
            if let Some(element) = self.elements.get_mut(index) {
                element.laser = Some(laser);
            }
        }
        self.real_types.outdated();
    }

    /// The switch off: every laser cut at once.
    pub fn cut_lasers(&mut self) {
        self.laser_on = false;
    }

    /// The switch on, when the show has a laser and no blackout is on (the
    /// blackout would cut it at the next tick). Only the top bar's question
    /// calls it (`laser_ui.rs`).
    pub fn light_lasers(&mut self) {
        self.laser_on = self.has_laser() && !self.blackout;
    }

    /// The switch goes off once the show has no laser left (one removed,
    /// unmarked, or another type patched): it never waits, on, for the
    /// next one. It goes off at a blackout too, whatever set it (keyboard,
    /// button, gamepad, MIDI, phone, AI): once lifted, the lasers stay
    /// dark until a human switches them on again. Called at every tick,
    /// once the mirror of the patch is up to date.
    pub fn follow_lasers(&mut self) {
        if self.laser_on && (self.blackout || !self.has_laser()) {
            self.laser_on = false;
        }
    }
}

#[cfg(test)]
mod tests;
