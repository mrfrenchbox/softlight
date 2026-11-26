//! The movement limits of the show's fixture types, saved with the show
//! (canvas field `motion`, absent when empty): one entry per type, by maker
//! and model as the patch names them (a fixture « hors patch » by its
//! profile's name, maker empty), holding the limits in use and what the
//! GDTF file said, to go back to it. A type without an entry turns at the
//! prudent speeds, over the travel its patch type gives, else the prudent
//! defaults (`Show::motion_limits`).
//!
//! Read on every tick (`Show::motion_limits`) and by the inspector; changed
//! when a GDTF file is read (`deferred.rs`) and by the inspector, on the
//! window's thread.

use serde::{Deserialize, Serialize};

use super::limits::Limits;

/// Most types a show file may list: more is a damaged file.
pub const MAX_TYPES: usize = 4096;

/// Whether a borrowed table has nothing to save: the show file then has
/// no `motion` field, as before it existed (serde's `skip_serializing_if`).
#[must_use]
#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference to the borrowed field
pub fn nothing_to_save(table: &&MotionTable) -> bool {
    table.is_empty()
}

/// Where a type's limits come from, as the inspector says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The prudent defaults: nothing known.
    Prudent,
    /// What its GDTF file says (defaults where it says nothing).
    File,
    /// Typed in the inspector.
    Hand,
}

/// One fixture type's limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeMotion {
    /// The maker, as the patch names it (empty « hors patch »).
    pub maker: String,
    /// The model, as the patch names it (the profile's name « hors patch »).
    pub model: String,
    /// The limits in use.
    pub limits: Limits,
    /// What the GDTF file said, when it was read with this softlight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<Limits>,
}

/// Every type's limits (see the module doc).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MotionTable {
    types: Vec<TypeMotion>,
}

impl MotionTable {
    /// Whether no type has limits of its own (nothing to save).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    /// A type's entry, if it has one.
    #[must_use]
    pub fn entry(&self, maker: &str, model: &str) -> Option<&TypeMotion> {
        self.types.iter().find(|t| t.maker == maker && t.model == model)
    }

    /// Where a type's limits come from.
    #[must_use]
    pub fn source(&self, maker: &str, model: &str) -> Source {
        match self.entry(maker, model) {
            None => Source::Prudent,
            Some(t) if Some(t.limits) == t.file => Source::File,
            Some(t) if t.file.is_none() && t.limits == Limits::PRUDENT => Source::Prudent,
            Some(_) => Source::Hand,
        }
    }

    /// Limits typed in the inspector for a type.
    pub fn set(&mut self, maker: &str, model: &str, limits: Limits) {
        let limits = limits.repaired().0;
        match self.types.iter_mut().find(|t| t.maker == maker && t.model == model) {
            Some(entry) => entry.limits = limits,
            None => self.types.push(TypeMotion { maker: maker.to_owned(), model: model.to_owned(), limits, file: None }),
        }
    }

    /// What a GDTF file read now says of a type: its limits follow, unless
    /// they were typed by hand. A file that says nothing changes nothing.
    pub fn learn_file(&mut self, maker: &str, model: &str, motion: &sl_gdtf::motion::Motion) {
        if !motion.is_known() {
            return;
        }
        let read = Limits::from_gdtf(motion);
        match self.types.iter_mut().find(|t| t.maker == maker && t.model == model) {
            Some(entry) => {
                let by_hand = Some(entry.limits) != entry.file && !(entry.file.is_none() && entry.limits == Limits::PRUDENT);
                if !by_hand {
                    entry.limits = read;
                }
                entry.file = Some(read);
            }
            None => self.types.push(TypeMotion { maker: maker.to_owned(), model: model.to_owned(), limits: read, file: Some(read) }),
        }
    }

    /// Back to what the file said, or to the prudent defaults.
    pub fn reset(&mut self, maker: &str, model: &str) {
        if let Some(entry) = self.types.iter_mut().find(|t| t.maker == maker && t.model == model) {
            entry.limits = entry.file.unwrap_or(Limits::PRUDENT);
        }
        self.types.retain(|t| t.file.is_some() || t.limits != Limits::PRUDENT);
    }

    /// The table of a show file, read entry by entry: an entry that cannot
    /// be read is left out with a warning, never the rest, and what is not
    /// a list at all is one warning; then put right (`repaired`). Absent:
    /// empty.
    #[must_use]
    pub fn read(saved: Option<serde_json::Value>, warnings: &mut Vec<String>) -> Self {
        let entries = match saved {
            None | Some(serde_json::Value::Null) => return Self::default(),
            Some(serde_json::Value::Array(entries)) => entries,
            Some(_) => {
                warnings.push("vitesses des lyres illisibles : vitesses prudentes par défaut".to_owned());
                return Self::default();
            }
        };
        let total = entries.len();
        let types: Vec<TypeMotion> = entries.into_iter().filter_map(|e| serde_json::from_value(e).ok()).collect();
        let unread = total - types.len();
        if unread > 0 {
            warnings.push(format!("{unread} vitesse(s) de lyre illisible(s) laissée(s) de côté"));
        }
        let (table, repairs) = Self { types }.repaired();
        warnings.extend(repairs);
        table
    }

    /// The table of a show file put right: impossible numbers back within
    /// range, at most `MAX_TYPES` types, the first of two entries for one
    /// type kept. One warning line per kind of repair.
    #[must_use]
    pub fn repaired(self) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let total = self.types.len();
        let mut types: Vec<TypeMotion> = Vec::with_capacity(total.min(MAX_TYPES));
        let mut fixed = 0;
        for mut entry in self.types {
            if types.len() >= MAX_TYPES || types.iter().any(|t| t.maker == entry.maker && t.model == entry.model) {
                continue;
            }
            let (limits, changed) = entry.limits.repaired();
            entry.limits = limits;
            entry.file = entry.file.map(|f| f.repaired().0);
            fixed += usize::from(changed);
            types.push(entry);
        }
        if fixed > 0 {
            warnings.push(format!("{fixed} type(s) de lyre avec une vitesse ou une course impossible : ramenée(s) dans les limites"));
        }
        if types.len() < total {
            warnings.push(format!("{} vitesse(s) de lyre en double ou en trop ignorée(s)", total - types.len()));
        }
        (Self { types }, warnings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::limits::AxisLimits;
    use sl_gdtf::motion::{Axis, Motion};

    /// A type's limits: its own, else the prudent defaults.
    fn limits_of(table: &MotionTable, maker: &str, model: &str) -> Limits {
        table.entry(maker, model).map_or(Limits::PRUDENT, |t| t.limits)
    }

    fn hero() -> Motion {
        Motion { pan: Axis { degrees: Some(540.0), speed: None }, tilt: Axis { degrees: Some(270.0), speed: None }, speed_fast_end: None }
    }

    #[test]
    fn a_type_without_an_entry_turns_at_the_prudent_defaults() {
        let table = MotionTable::default();
        assert_eq!(limits_of(&table, "Varytec", "Hero Spot 90"), Limits::PRUDENT);
        assert_eq!(table.source("Varytec", "Hero Spot 90"), Source::Prudent);
        assert!(table.is_empty());
    }

    #[test]
    fn a_gdtf_file_gives_its_limits_and_a_hand_typed_value_wins_over_it() {
        let mut table = MotionTable::default();
        let fast_tilt = Motion { tilt: Axis { degrees: Some(220.0), speed: Some(200.0) }, ..hero() };
        table.learn_file("Varytec", "Hero Spot 90", &fast_tilt);
        assert_eq!(limits_of(&table, "Varytec", "Hero Spot 90").tilt, AxisLimits { degrees: 220.0, speed: 200.0 });
        assert_eq!(table.source("Varytec", "Hero Spot 90"), Source::File);
        // Typed by hand: read again, the file does not undo it.
        let mut mine = limits_of(&table, "Varytec", "Hero Spot 90");
        mine.pan.speed = 300.0;
        table.set("Varytec", "Hero Spot 90", mine);
        table.learn_file("Varytec", "Hero Spot 90", &hero());
        assert_eq!(limits_of(&table, "Varytec", "Hero Spot 90").pan.speed, 300.0);
        assert_eq!(table.source("Varytec", "Hero Spot 90"), Source::Hand);
        // Back to the file, as read last.
        table.reset("Varytec", "Hero Spot 90");
        assert_eq!(limits_of(&table, "Varytec", "Hero Spot 90"), Limits::from_gdtf(&hero()));
        assert_eq!(table.source("Varytec", "Hero Spot 90"), Source::File);
    }

    #[test]
    fn a_file_that_says_nothing_adds_nothing() {
        let mut table = MotionTable::default();
        table.learn_file("Générique", "Lyre", &Motion::default());
        assert!(table.is_empty());
    }

    #[test]
    fn going_back_to_the_defaults_leaves_no_entry() {
        let mut table = MotionTable::default();
        let mut limits = Limits::PRUDENT;
        limits.tilt.speed = 90.0;
        table.set("", "Wash", limits);
        assert_eq!(table.source("", "Wash"), Source::Hand);
        table.reset("", "Wash");
        assert!(table.is_empty());
    }

    #[test]
    fn a_damaged_table_is_put_right_with_warnings() {
        let mut broken = Limits::PRUDENT;
        broken.pan.speed = -4.0;
        let entry = |model: &str, limits: Limits| TypeMotion { maker: "M".to_owned(), model: model.to_owned(), limits, file: None };
        let table = MotionTable { types: vec![entry("A", broken), entry("A", Limits::PRUDENT), entry("B", Limits::PRUDENT)] };
        let (fixed, warnings) = table.repaired();
        assert_eq!(fixed.types.len(), 2, "the second « A » is dropped");
        assert_eq!(limits_of(&fixed, "M", "A").pan.speed, 1.0);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        let many = MotionTable { types: (0..MAX_TYPES + 3).map(|i| entry(&i.to_string(), Limits::PRUDENT)).collect() };
        assert_eq!(many.repaired().0.types.len(), MAX_TYPES);
    }

    #[test]
    fn the_table_is_saved_as_a_plain_list() {
        let mut table = MotionTable::default();
        table.learn_file("Varytec", "Hero Spot 90", &hero());
        let text = serde_json::to_string(&table).unwrap();
        assert!(text.starts_with(r#"[{"maker":"Varytec","model":"Hero Spot 90","limits":{"pan":{"degrees":540.0"#), "{text}");
        assert_eq!(serde_json::from_str::<MotionTable>(&text).unwrap(), table);
    }
}
