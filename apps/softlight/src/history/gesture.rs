//! When a gesture is over, so the history makes it one step: a drag ends
//! when the button is let go, a typed name when its field is left, a
//! nudge when the arrow key is released. Pure rules on what the window's
//! input says (`Signs`), tested without a window.
//!
//! - At the start of a frame where a button is pressed, a new gesture
//!   begins: what is pending is noted first. While a field is being typed
//!   in, the show as it is then is kept aside (`Start::KeepAside`): the
//!   press may leave the field, and the name typed is a step of its own,
//!   not one with what the press does.
//! - At the end of a frame: a field left (by a click, Tab, Enter or
//!   Escape) closes its step; a frame with nothing held and something
//!   done (a click, a key, a drop) is looked at; and every
//!   `LOOK_EVERY` seconds with nothing held, so what came from elsewhere
//!   (a MIDI learn completed, a file read) is a step of its own too.
//!
//! `Watch` is kept by the history, asked by `DesignApp::history_before`
//! and `history_after` every frame, on the window's thread.

/// Seconds between two looks while nothing happens on the screen.
pub const LOOK_EVERY: f64 = 0.5;

/// What the window's input says this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Signs {
    /// A pointer button went down this frame.
    pub pressed: bool,
    /// A pointer button is down.
    pub down: bool,
    /// An arrow key is held (the plan's nudge).
    pub arrows: bool,
    /// The text field being typed in, if any (egui's id).
    pub typing: Option<egui::Id>,
    /// Something happened besides the pointer moving: a click, a key, a
    /// character, a file dropped.
    pub active: bool,
}

/// What to do at the start of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Nothing.
    Wait,
    /// A gesture begins: note what is pending first.
    Look,
    /// A gesture begins while a field is typed in: keep the show as it is
    /// aside, in case the press leaves the field.
    KeepAside,
}

/// What to do at the end of a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct End {
    /// A field was left: its typing is a step (the show kept aside at the
    /// press, if any, else the show now).
    pub left_field: bool,
    /// Look at the show now.
    pub look: bool,
}

/// What the last frames said.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    /// The field typed in at the end of the last frame.
    typing: Option<egui::Id>,
    /// Nothing was held at the end of the last frame.
    settled: bool,
    /// A button or an arrow was held at the end of the last frame: a drag
    /// or a nudge is going on (the AI's settings wait, `ai_bridge`).
    held: bool,
    /// When the history last looked, in seconds.
    looked: f64,
}

impl Watch {
    /// The start of a frame.
    pub fn start(&self, signs: Signs) -> Start {
        match (signs.pressed, self.typing.is_some()) {
            (false, _) => Start::Wait,
            (true, false) => Start::Look,
            (true, true) => Start::KeepAside,
        }
    }

    /// The end of a frame, at `now` (seconds).
    pub fn end(&mut self, signs: Signs, now: f64) -> End {
        let left_field = self.typing.is_some() && signs.typing != self.typing;
        let settled = !signs.down && !signs.arrows && signs.typing.is_none();
        let look = settled && (signs.active || !self.settled || now - self.looked >= LOOK_EVERY);
        self.typing = signs.typing;
        self.settled = settled;
        self.held = Self::busy(signs);
        if look || left_field {
            self.looked = now;
        }
        End { left_field, look }
    }

    /// Whether a drag or a nudge was going on at the end of the last frame.
    #[must_use]
    pub const fn held(&self) -> bool {
        self.held
    }

    /// Whether a drag or a nudge is in progress: a button or an arrow
    /// held. Undo then waits. (A field typed in never sees Ctrl+Z reach the
    /// history: the field takes it; what it holds is noted before an undo
    /// asked from a menu.)
    #[must_use]
    pub const fn busy(signs: Signs) -> bool {
        signs.down || signs.arrows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> Option<egui::Id> {
        Some(egui::Id::new("nom"))
    }

    #[test]
    fn a_drag_is_looked_at_once_released() {
        let mut watch = Watch::default();
        let press = Signs { pressed: true, down: true, active: true, ..Signs::default() };
        assert_eq!(watch.start(press), Start::Look);
        assert!(!watch.end(press, 0.0).look);
        let held = Signs { down: true, ..Signs::default() };
        assert!(!watch.end(held, 0.1).look, "still dragging");
        let released = Signs { active: true, ..Signs::default() };
        assert_eq!(watch.end(released, 0.2), End { left_field: false, look: true });
        assert!(!watch.end(Signs::default(), 0.3).look, "nothing new");
        assert!(watch.end(Signs::default(), 0.8).look, "now and then, for what came from elsewhere");
    }

    #[test]
    fn a_drag_is_seen_held_until_released() {
        let mut watch = Watch::default();
        assert!(!watch.held());
        watch.end(Signs { pressed: true, down: true, active: true, ..Signs::default() }, 0.0);
        assert!(watch.held(), "the AI's settings wait");
        watch.end(Signs { arrows: true, ..Signs::default() }, 0.1);
        assert!(watch.held(), "a nudge too");
        watch.end(Signs { typing: field(), ..Signs::default() }, 0.2);
        assert!(!watch.held(), "a field typed in holds nothing");
    }

    #[test]
    fn a_name_typed_is_a_step_when_its_field_is_left() {
        let mut watch = Watch::default();
        let typing = Signs { typing: field(), active: true, ..Signs::default() };
        assert_eq!(watch.end(typing, 0.0), End::default());
        assert_eq!(watch.end(typing, 1.0), End::default(), "never while typing");
        // A press elsewhere: the show is kept aside before it acts.
        let press = Signs { pressed: true, down: true, active: true, ..Signs::default() };
        assert_eq!(watch.start(press), Start::KeepAside);
        assert_eq!(watch.end(press, 1.1), End { left_field: true, look: false });
    }

    #[test]
    fn tab_to_the_next_field_ends_the_first_field_s_step() {
        let mut watch = Watch::default();
        watch.end(Signs { typing: field(), ..Signs::default() }, 0.0);
        let next = Signs { typing: Some(egui::Id::new("autre")), active: true, ..Signs::default() };
        assert_eq!(watch.end(next, 0.1), End { left_field: true, look: false });
    }

    #[test]
    fn a_held_arrow_is_one_nudge() {
        let mut watch = Watch::default();
        let held = Signs { arrows: true, active: true, ..Signs::default() };
        assert!(!watch.end(held, 0.0).look);
        assert!(Watch::busy(held));
        assert!(watch.end(Signs { active: true, ..Signs::default() }, 0.5).look);
        assert!(!Watch::busy(Signs::default()));
    }
}
