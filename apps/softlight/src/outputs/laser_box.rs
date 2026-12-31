//! What a « Laser » output has of its own: the box that drives the laser,
//! how many points it draws a second, and the zones where its beam never
//! goes. The rest (power, turns, mirrors, corners) is the calibration every
//! output has.
//!
//! The field of a laser is a square, as large as its mirrors open: the
//! output's zone on the plan is one too.
//!
//! Plain values, saved with the show.

use egui::{Pos2, Rect};

/// Side of a new laser's zone, in metres.
pub const ZONE: f32 = 6.0;
/// The « picture size » of a laser's field: its corners move by thousandths.
pub const FIELD: (u32, u32) = (1000, 1000);
/// The power a new laser starts at.
pub const FIRST_LIGHT: f32 = 0.2;
/// Points per second offered: what mirrors can follow.
pub const SPEEDS: std::ops::RangeInclusive<u32> = 1_000..=60_000;
/// What most lasers follow (« 30K »).
pub const DEFAULT_SPEED: u32 = 30_000;
/// Smallest side of a forbidden zone, in the field.
const MIN_SIDE: f32 = 0.01;
/// Most forbidden zones.
pub const MAX_ZONES: usize = 16;

/// The box an output drives.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BoxId {
    /// What it is known by from one day to the next.
    pub id: String,
    /// Its name, for the user.
    pub name: String,
}

/// A rectangle of the field where the beam never goes: its sides from the
/// left and from the top of the field, 0..1, as the output's preview shows
/// it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Zone {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Zone {
    /// The lowest third of the field: where an audience is.
    pub const LOW: Self = Self { left: 0.0, top: 0.67, right: 1.0, bottom: 1.0 };

    /// Its sides in order and in the field. One that cannot be read covers
    /// the whole field: in doubt, no beam.
    #[must_use]
    pub fn repaired(self) -> Self {
        let sides = [self.left, self.top, self.right, self.bottom];
        if sides.iter().any(|v| !v.is_finite()) {
            return Self { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        }
        let span = |a: f32, b: f32| {
            let (low, high) = (a.min(b).clamp(0.0, 1.0 - MIN_SIDE), a.max(b).clamp(0.0, 1.0));
            (low, high.max(low + MIN_SIDE))
        };
        let ((left, right), (top, bottom)) = (span(self.left, self.right), span(self.top, self.bottom));
        Self { left, top, right, bottom }
    }

    #[must_use]
    pub const fn rect(self) -> Rect {
        Rect { min: Pos2::new(self.left, self.top), max: Pos2::new(self.right, self.bottom) }
    }

    /// In the laser's own directions (-1..1, y up).
    #[must_use]
    pub fn in_field(self) -> sl_laser::guard::Zone {
        sl_laser::guard::Zone { low: [self.left * 2.0 - 1.0, 1.0 - self.bottom * 2.0], high: [self.right * 2.0 - 1.0, 1.0 - self.top * 2.0] }
    }
}

/// A laser's settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LaserBox {
    /// `None`: only the preview shows what it would draw.
    pub device: Option<BoxId>,
    /// Points per second.
    pub speed: u32,
    /// Where the beam never goes.
    pub zones: Vec<Zone>,
}

impl Default for LaserBox {
    fn default() -> Self {
        Self { device: None, speed: DEFAULT_SPEED, zones: Vec::new() }
    }
}

impl LaserBox {
    /// Its values within bounds.
    #[must_use]
    pub fn repaired(self) -> Self {
        Self { speed: self.speed.clamp(*SPEEDS.start(), *SPEEDS.end()), zones: self.zones.into_iter().map(Zone::repaired).collect(), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outputs::{Destination, Output, OutputKind, Pattern};
    use egui::Vec2;

    #[test]
    fn a_new_laser_is_square_weak_and_on_no_screen() {
        let laser = Output::new_laser("Laser 1", Pos2::new(10.0, 6.0));
        assert_eq!((laser.kind, laser.destination, laser.resolution), (OutputKind::Laser, Destination::Preview, FIELD));
        assert!((laser.region.size() - Vec2::splat(ZONE)).length() < 1e-3);
        assert!((laser.settings.brightness - FIRST_LIGHT).abs() < 1e-6);
        assert_eq!(laser.laser_box(), LaserBox::default());
    }

    #[test]
    fn a_projector_turned_into_a_laser_leaves_its_screen_and_keeps_its_settings_the_other_way() {
        let mut output = Output::new("VP", OutputKind::Projector, Rect::from_min_size(Pos2::ZERO, Vec2::new(16.0, 9.0)), (1920, 1080));
        (output.destination, output.settings.pattern) = (Destination::Monitor(1), Pattern::White);
        output.set_kind(OutputKind::Laser);
        assert_eq!((output.destination, output.settings.pattern), (Destination::Preview, Pattern::Off));
        assert!((output.region.width() - output.region.height()).abs() < 1e-3, "a square field");
        let zone = Zone::LOW;
        output.laser = Some(LaserBox { zones: vec![zone], speed: 20_000, ..LaserBox::default() });
        output.settings.brightness = 0.9;
        output.set_kind(OutputKind::Projector);
        output.set_kind(OutputKind::Laser);
        assert_eq!((output.laser_box().speed, output.laser_box().zones), (20_000, vec![zone]));
        assert!((output.settings.brightness - 0.9).abs() < 1e-6, "already set by hand");
    }

    #[test]
    fn a_zone_that_cannot_be_read_forbids_everything() {
        let whole = Zone { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        assert_eq!(Zone { left: f32::NAN, ..Zone::LOW }.repaired(), whole);
        let crossed = Zone { left: 0.8, top: 3.0, right: 0.2, bottom: 0.5 }.repaired();
        assert_eq!((crossed.left, crossed.right, crossed.top, crossed.bottom), (0.2, 0.8, 0.5, 1.0));
        let low = Zone::LOW.in_field();
        assert_eq!((low.low, low.high[0]), ([-1.0, -1.0], 1.0));
        assert!((low.high[1] + 0.34).abs() < 1e-5, "y up: the bottom of the preview is the bottom of the field");
    }

    #[test]
    fn a_file_edited_by_hand_is_put_right() {
        let mut laser = Output::new_laser("Laser", Pos2::ZERO);
        laser.laser = Some(LaserBox { speed: 9_000_000, ..LaserBox::default() });
        (laser.resolution, laser.destination) = ((1920, 1080), Destination::Window);
        assert!(laser.repair().is_some());
        assert_eq!((laser.laser_box().speed, laser.resolution, laser.destination), (60_000, FIELD, Destination::Preview));
        assert_eq!(laser.repair(), None);
    }
}
