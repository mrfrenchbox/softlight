//! What the movement rules keep from one tick to the next, never saved:
//! the simulated motors, the cycles the effects play, the fixtures whose
//! « Vitesse P/T » is held at its fastest, this tick's limits of each
//! fixture (worked out once per type), and what GDTF files read in the add
//! dialog said, until fixtures of that type are added.
//!
//! Held in `Show::motion_live`; written by `Show::update` on every tick and
//! by the add dialog, under the application's lock.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

use super::cycles::Cycles;
use super::limits::Limits;
use super::motors::Motors;
use crate::model::Element;

/// A GDTF file read but whose type has no fixture added yet: maker,
/// model, and what it said of the movement.
pub type Pending = (String, String, sl_gdtf::motion::Motion);

/// Most files kept waiting (a user browsing many files in the dialog).
pub const MAX_PENDING: usize = 64;

/// See the module doc.
#[derive(Debug, Default)]
pub struct Runtime {
    /// Where each head is on the plan.
    pub motors: Motors,
    /// The cycle and offset of each pan or tilt effect playing.
    pub cycles: Cycles,
    /// The fixtures (by identity) whose speed channel was held last tick.
    pub held: BTreeSet<u64>,
    /// Each fixture's identity this tick, by index.
    pub keys: Vec<u64>,
    /// Each fixture's limits this tick, by index.
    pub limits: Vec<Limits>,
    /// GDTF files read in the add dialog, newest last.
    pub pending: Vec<Pending>,
    /// Movements growing or shrinking (the Palettes panel).
    pub ramps: super::ramps::Ramps,
}

impl Runtime {
    /// Keeps what a GDTF file said until fixtures of its type are added
    /// (`motion::adopt_pending`); a newer reading of the same type replaces
    /// the older.
    pub fn file_read(&mut self, maker: &str, model: &str, motion: sl_gdtf::motion::Motion) {
        self.pending.retain(|(m, n, _)| !(m == maker && n == model));
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push((maker.to_owned(), model.to_owned(), motion));
    }
}

/// A fixture's identity for the motors and the effects: its name and its
/// patch number, so its head and its effects follow it when fixtures
/// before it are deleted or put back.
#[must_use]
pub fn identity(element: &Element) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    element.name.hash(&mut hasher);
    element.fixture.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_gdtf::motion::{Axis, Motion};

    #[test]
    fn a_file_read_again_replaces_the_older_reading_and_the_list_is_bounded() {
        let mut live = Runtime::default();
        let wide = Motion { pan: Axis { degrees: Some(630.0), speed: None }, ..Motion::default() };
        live.file_read("Varytec", "Hero Spot 90", Motion::default());
        live.file_read("Varytec", "Hero Spot 90", wide);
        assert_eq!(live.pending, [("Varytec".to_owned(), "Hero Spot 90".to_owned(), wide)]);
        for i in 0..100 {
            live.file_read("M", &i.to_string(), wide);
        }
        assert_eq!(live.pending.len(), MAX_PENDING);
    }
}
