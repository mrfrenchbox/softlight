//! A change of the MIDI assignments, kept assignment by assignment (by the
//! key of what each drives), so that putting it back never loses an
//! assignment made since by a MIDI learn in the background, which is not a
//! step (`Show::note_learned`). The controllers' switches and profiles,
//! « Suivre l'horloge MIDI » and the gamepads' map are kept whole.
//!
//! Made by `step::diff`, put back by `step/put.rs`, on the window's thread.

use std::collections::BTreeSet;

use super::edit::{Pair, Way};
use crate::midi::MidiMap;
use crate::midi::assignments::{Assignment, DeviceSetting};
use crate::pads::mapping::PadMap;

/// One assignment as it was: its place in the list, and itself.
type Placed = Option<(usize, Assignment)>;

/// What changed of the MIDI map.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiEdit {
    /// Each assignment that changed, by its target's key, before and after
    /// (`None`: no assignment for that key).
    pub assignments: Vec<(String, Pair<Placed>)>,
    /// The controllers' settings, the clock switch and the gamepads'
    /// map, if they changed.
    pub rest: Option<Pair<(Vec<DeviceSetting>, bool, PadMap)>>,
}

/// The change from `before` to `after`, if any. An assignment that only
/// changed place because another one went is not a change.
pub fn midi_edit(before: &MidiMap, after: &MidiMap) -> Option<MidiEdit> {
    if before == after {
        return None;
    }
    let find = |map: &MidiMap, key: &str| map.assignments.iter().enumerate().find(|(_, a)| a.target.key == key).map(|(i, a)| (i, a.clone()));
    let keys: BTreeSet<&str> = before.assignments.iter().chain(&after.assignments).map(|a| a.target.key.as_str()).collect();
    let assignments = keys
        .into_iter()
        .filter_map(|key| {
            let pair = Pair { before: find(before, key), after: find(after, key) };
            let same = pair.before.as_ref().map(|(_, a)| a) == pair.after.as_ref().map(|(_, a)| a);
            (!same).then(|| (key.to_owned(), pair))
        })
        .collect();
    let rest = Pair { before: (before.devices.clone(), before.follow_clock, before.pads.clone()), after: (after.devices.clone(), after.follow_clock, after.pads.clone()) };
    let rest = (rest.before != rest.after).then_some(rest);
    Some(MidiEdit { assignments, rest })
}

/// Puts `edit` on `map` going `way`: each assignment it names taken out,
/// then put back at its place (in order), the others left as they are.
pub fn put_midi(map: &mut MidiMap, edit: &MidiEdit, way: Way) {
    for (key, _) in &edit.assignments {
        map.assignments.retain(|a| a.target.key != *key);
    }
    let mut back: Vec<&(usize, Assignment)> = edit.assignments.iter().filter_map(|(_, pair)| pair.to(way).as_ref()).collect();
    back.sort_by_key(|(place, _)| *place);
    for (place, assignment) in back {
        let at = (*place).min(map.assignments.len());
        map.assignments.insert(at, assignment.clone());
    }
    if let Some(rest) = &edit.rest {
        (map.devices, map.follow_clock, map.pads) = rest.to(way).clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::assignments::ControlRef;
    use crate::model::MidiTarget;
    use sl_midi::behaviour::Behaviour;
    use sl_midi::control::ControlKind;

    fn control(number: u16) -> ControlRef {
        ControlRef { device: Some("X-Touch".to_owned()), channel: 1, kind: ControlKind::Cc, number }
    }

    fn assign(map: &mut MidiMap, target: MidiTarget, number: u16) {
        map.assign(target, control(number), Behaviour::Direct, |_| String::new());
    }

    #[test]
    fn assignments_come_back_in_their_places_and_others_stay() {
        let mut before = MidiMap::default();
        assign(&mut before, MidiTarget::master(), 1);
        assign(&mut before, MidiTarget::go(), 2);
        assign(&mut before, MidiTarget::tap(), 3);
        let mut after = before.clone();
        after.remove("go");
        assign(&mut after, MidiTarget::master(), 9);
        after.follow_clock = true;
        let edit = midi_edit(&before, &after).unwrap();
        assert_eq!(edit.assignments.len(), 2, "go and master; tap only moved up");
        let mut map = after.clone();
        put_midi(&mut map, &edit, Way::Undo);
        assert_eq!(map, before);
        // A learn since adds the video switch: it stays whatever is undone.
        let mut map = after.clone();
        assign(&mut map, MidiTarget::video(), 5);
        put_midi(&mut map, &edit, Way::Undo);
        assert!(map.for_target("video").is_some() && map.for_target("go").is_some());
        put_midi(&mut map, &edit, Way::Redo);
        assert!(map.for_target("video").is_some() && map.for_target("go").is_none());
        assert!(midi_edit(&before, &before).is_none());
    }
}
