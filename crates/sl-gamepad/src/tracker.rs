//! The pads connected and where each one is now, followed from the changes
//! the reading threads send (`Incoming`), with the edges that matter to
//! a show: a pad came or went, a button was pressed or let go. A pad that
//! goes lets go of every button it held first, so nothing it pressed stays
//! held in the show.
//!
//! Used by the application's tick (`Tracker::apply` for each change
//! drained) and by the reading threads themselves, to send a pad's whole
//! state again after changes were lost. Plain data, no thread.

use crate::pad::{Button, Change, Incoming, PadId, PadInfo, PadState, Source};

/// The most pads followed at once (the rest are ignored).
pub const MAX_PADS: usize = 16;

/// One pad followed.
#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    /// Which pad.
    pub id: PadId,
    /// What it is.
    pub info: PadInfo,
    /// Where it is now.
    pub state: PadState,
}

/// What happened to a pad, for a show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// The pad appeared.
    Connected(PadId),
    /// The pad went (its buttons were let go just before).
    Disconnected(PadId),
    /// A button was pressed.
    Pressed(PadId, Button),
    /// A button was let go.
    Released(PadId, Button),
}

/// The pads connected (see the module's header).
#[derive(Debug, Clone, Default)]
pub struct Tracker {
    pads: Vec<Pad>,
}

impl Tracker {
    /// Applies one change; returns the edges it makes.
    pub fn apply(&mut self, incoming: Incoming) -> Vec<Edge> {
        let Incoming { pad, change } = incoming;
        match change {
            Change::Connected(info) => {
                let mut edges = self.remove(pad);
                if self.pads.len() < MAX_PADS {
                    self.pads.push(Pad { id: pad, info, state: PadState::default() });
                    edges.push(Edge::Connected(pad));
                }
                edges
            }
            Change::Disconnected => self.remove(pad),
            Change::Button(button, held) => {
                let Some(state) = self.state_mut(pad) else { return Vec::new() };
                let mut new = *state;
                new.set(button, held);
                replace(pad, state, new)
            }
            Change::Axis(axis, value) => {
                if let Some(state) = self.state_mut(pad) {
                    state.set_axis(axis, value);
                }
                Vec::new()
            }
            Change::Full(new) => {
                let Some(state) = self.state_mut(pad) else { return Vec::new() };
                replace(pad, state, new)
            }
        }
    }

    /// The pads connected, in the order they came.
    #[must_use]
    pub fn pads(&self) -> &[Pad] {
        &self.pads
    }

    /// One pad, if connected.
    #[must_use]
    pub fn get(&self, id: PadId) -> Option<&Pad> {
        self.pads.iter().find(|p| p.id == id)
    }

    /// A pad's state; a pad never said connected (its message was lost)
    /// is taken in with a plain name.
    fn state_mut(&mut self, id: PadId) -> Option<&mut PadState> {
        if !self.pads.iter().any(|p| p.id == id) {
            if self.pads.len() >= MAX_PADS {
                return None;
            }
            let info = PadInfo { name: "Manette".to_owned(), source: Source::System, vendor: None, product: None };
            self.pads.push(Pad { id, info, state: PadState::default() });
        }
        self.pads.iter_mut().find(|p| p.id == id).map(|p| &mut p.state)
    }

    /// Takes a pad out: each button it held let go, then gone.
    fn remove(&mut self, id: PadId) -> Vec<Edge> {
        let Some(place) = self.pads.iter().position(|p| p.id == id) else { return Vec::new() };
        let pad = self.pads.remove(place);
        let mut edges: Vec<Edge> = pad.state.held().map(|b| Edge::Released(id, b)).collect();
        edges.push(Edge::Disconnected(id));
        edges
    }
}

/// Puts `new` in place of `state`; the buttons that changed, as edges.
fn replace(pad: PadId, state: &mut PadState, new: PadState) -> Vec<Edge> {
    let edges = crate::pad::changes(state, &new)
        .into_iter()
        .filter_map(|change| match change {
            Change::Button(b, true) => Some(Edge::Pressed(pad, b)),
            Change::Button(b, false) => Some(Edge::Released(pad, b)),
            _ => None,
        })
        .collect();
    *state = new;
    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad::Axis;

    fn info() -> PadInfo {
        PadInfo { name: "DualSense Wireless Controller".to_owned(), source: Source::Hid, vendor: Some(0x054c), product: Some(0x0ce6) }
    }

    fn incoming(pad: u64, change: Change) -> Incoming {
        Incoming { pad: PadId(pad), change }
    }

    #[test]
    fn a_pad_comes_presses_and_lets_go() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.apply(incoming(1, Change::Connected(info()))), vec![Edge::Connected(PadId(1))]);
        assert_eq!(tracker.apply(incoming(1, Change::Button(Button::South, true))), vec![Edge::Pressed(PadId(1), Button::South)]);
        assert!(tracker.apply(incoming(1, Change::Button(Button::South, true))).is_empty(), "held already");
        tracker.apply(incoming(1, Change::Axis(Axis::LeftX, 0.5)));
        assert_eq!(tracker.get(PadId(1)).map(|p| p.state.axis(Axis::LeftX)), Some(0.5));
        assert_eq!(tracker.apply(incoming(1, Change::Button(Button::South, false))), vec![Edge::Released(PadId(1), Button::South)]);
    }

    #[test]
    fn a_pad_that_goes_lets_go_of_its_buttons_first() {
        let mut tracker = Tracker::default();
        tracker.apply(incoming(1, Change::Connected(info())));
        tracker.apply(incoming(1, Change::Button(Button::East, true)));
        tracker.apply(incoming(1, Change::Axis(Axis::RightY, 1.0)));
        assert_eq!(tracker.apply(incoming(1, Change::Disconnected)), vec![Edge::Released(PadId(1), Button::East), Edge::Disconnected(PadId(1))]);
        assert!(tracker.pads().is_empty());
        assert!(tracker.apply(incoming(1, Change::Disconnected)).is_empty());
    }

    #[test]
    fn a_whole_state_after_lost_changes_gives_the_missing_edges() {
        let mut tracker = Tracker::default();
        tracker.apply(incoming(2, Change::Connected(info())));
        tracker.apply(incoming(2, Change::Button(Button::L1, true)));
        let mut now = PadState::default();
        now.set(Button::R1, true);
        now.set_axis(Axis::LeftY, -1.0);
        let edges = tracker.apply(incoming(2, Change::Full(now)));
        assert_eq!(edges, vec![Edge::Released(PadId(2), Button::L1), Edge::Pressed(PadId(2), Button::R1)]);
        assert_eq!(tracker.get(PadId(2)).map(|p| p.state), Some(now));
    }

    #[test]
    fn a_pad_whose_arrival_was_lost_is_taken_in() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.apply(incoming(3, Change::Button(Button::North, true))), vec![Edge::Pressed(PadId(3), Button::North)]);
        assert_eq!(tracker.get(PadId(3)).map(|p| p.info.name.as_str()), Some("Manette"));
    }

    #[test]
    fn no_more_than_the_limit_are_followed() {
        let mut tracker = Tracker::default();
        for n in 0..40 {
            tracker.apply(incoming(n, Change::Connected(info())));
            tracker.apply(incoming(100 + n, Change::Axis(Axis::L2, 1.0)));
        }
        assert_eq!(tracker.pads().len(), MAX_PADS);
    }

    #[test]
    fn a_pad_connected_again_starts_at_rest() {
        let mut tracker = Tracker::default();
        tracker.apply(incoming(1, Change::Connected(info())));
        tracker.apply(incoming(1, Change::Button(Button::West, true)));
        let edges = tracker.apply(incoming(1, Change::Connected(info())));
        assert_eq!(edges, vec![Edge::Released(PadId(1), Button::West), Edge::Disconnected(PadId(1)), Edge::Connected(PadId(1))]);
        assert_eq!(tracker.get(PadId(1)).map(|p| p.state), Some(PadState::default()));
    }
}
