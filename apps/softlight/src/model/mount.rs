//! How a fixture is fixed in the room, which the plan, seen from above,
//! does not show: its height, hung or standing, which way it leans. Only
//! the 3D export uses it (`export_3d.rs`); nothing on the plan or in the
//! DMX depends on it. Changed in the inspector's « En 3D » section.
//!
//! Pure functions, on the window's thread, under the application's lock.

use super::normalized;

/// How a fixture is fixed. Kept in `Element::mount`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Mount {
    /// Metres above the floor.
    pub height: f32,
    /// Standing, its light up at rest, instead of hung.
    pub standing: bool,
    /// Degrees away from straight down (hung) or straight up (standing),
    /// towards the audience before the fixture is turned. A fixed fixture
    /// only: a moving head has its tilt.
    pub tilt: f32,
    /// Degrees around the vertical, clockwise on the plan. A moving head
    /// only: a fixed fixture has `Bar::angle`, drawn on the plan.
    pub turn: f32,
}

impl Default for Mount {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Mount {
    /// Every fixture until it is said otherwise: hung over the stage.
    pub const DEFAULT: Self = Self { height: 4.0, standing: false, tilt: 0.0, turn: 0.0 };
    /// The highest a fixture may be, in metres.
    pub const MAX_HEIGHT: f32 = 100.0;

    /// Whether it is the default (then not written in the show file).
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::DEFAULT
    }

    /// The same with anything a file could make impossible put right.
    #[must_use]
    pub fn repaired(self) -> Self {
        let angle = |v: f32| if v.is_finite() { normalized(v) } else { 0.0 };
        Self {
            height: if self.height.is_finite() { self.height.clamp(0.0, Self::MAX_HEIGHT) } else { Self::DEFAULT.height },
            standing: self.standing,
            tilt: angle(self.tilt),
            turn: angle(self.turn),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_impossible_mount_is_put_right() {
        let broken = Mount { height: f32::NAN, standing: true, tilt: f32::INFINITY, turn: 270.0 };
        assert_eq!(broken.repaired(), Mount { height: 4.0, standing: true, tilt: 0.0, turn: -90.0 });
        assert_eq!(Mount { height: -3.0, ..Mount::DEFAULT }.repaired().height, 0.0);
        assert_eq!(Mount::DEFAULT.repaired(), Mount::DEFAULT);
    }

    #[test]
    fn an_older_show_has_its_fixtures_hung_and_nothing_more_is_written() {
        let root = std::path::Path::new("pas-de-materiaux");
        let mut show = crate::model::Show::demo(root, root);
        let mut text = serde_json::to_value(&show.elements[0]).unwrap();
        assert!(text.get("mount").is_none(), "the default is not written: {text}");
        show.elements[0].mount = Mount { height: 2.5, standing: true, tilt: 15.0, turn: 0.0 };
        let changed = serde_json::to_value(&show.elements[0]).unwrap();
        let back: crate::model::Element = serde_json::from_value(changed).unwrap();
        assert_eq!(back.mount, show.elements[0].mount);
        text["mount"] = serde_json::json!({ "height": 6.0 });
        let partial: crate::model::Element = serde_json::from_value(text).unwrap();
        assert_eq!(partial.mount, Mount { height: 6.0, ..Mount::DEFAULT });
    }
}
