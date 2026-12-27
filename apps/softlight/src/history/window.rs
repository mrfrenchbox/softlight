//! The history in the window: when gestures begin and end (read from
//! egui's input, `gesture.rs`), and undo or redo asked by a shortcut, the
//! ☰ menu or the palette, with a line in the status bar.
//!
//! On the window's thread, under the application's lock:
//! `History::frame_begins` at the start of every frame, `frame_ends` once
//! the panels and the actions of the frame are done, both called by
//! `DesignApp` (`history_before`, `history_after`); its `undo_or_redo` for
//! Ctrl+Z, Ctrl+Y and Ctrl+Maj+Z, the ☰ menu's entries and the palette's;
//! `step_history` for those and the AI's (`ai_bridge`).

use egui::{Event, Key};

use super::{Answer, History, Monitor, Show, Signs, Start, Watch, Way};

/// The keys that move what is selected on the plan while held.
const ARROWS: [Key; 4] = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown];

/// What egui's input says of the gesture going on.
fn signs(ctx: &egui::Context) -> Signs {
    let typing = if ctx.text_edit_focused() { ctx.memory(egui::Memory::focused) } else { None };
    ctx.input(|i| Signs {
        pressed: i.pointer.any_pressed(),
        down: i.pointer.any_down(),
        arrows: ARROWS.iter().any(|k| i.key_down(*k)),
        typing,
        active: !i.raw.dropped_files.is_empty() || i.raw.events.iter().any(changes_something),
    })
}

/// Whether an input event may change the show: not the pointer moving,
/// leaving, or scrolling and zooming the view.
const fn changes_something(event: &Event) -> bool {
    !matches!(event, Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone | Event::WindowFocused(_) | Event::MouseWheel { .. } | Event::Zoom(_) | Event::Rotate(_))
}

impl History {
    /// The start of a frame: a press begins a gesture, what is pending
    /// before it is noted first.
    pub fn frame_begins(&mut self, ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) {
        match self.watch.start(signs(ctx)) {
            Start::Wait => {}
            Start::Look => {
                self.look(show, patch, monitors);
            }
            Start::KeepAside => self.keep_aside(show, patch, monitors),
        }
    }

    /// The end of a frame: a gesture over is a step. A patch change (one
    /// command, made at once) is one too, whatever is held; but not while a
    /// field is typed in: a fixture's name changes in the patch at each
    /// letter, and is one step once its field is left.
    pub fn frame_ends(&mut self, ctx: &egui::Context, show: &mut Show, patch: &mut sl_show::Show, monitors: &[Monitor]) {
        let signs = signs(ctx);
        let end = self.watch.end(signs, ctx.input(|i| i.time));
        if end.left_field {
            self.field_left(show, patch, monitors);
        } else {
            self.drop_aside();
        }
        if end.look || (signs.typing.is_none() && self.patch_changed(patch)) {
            self.look(show, patch, monitors);
        }
    }
}

impl crate::DesignApp {
    /// The start of a frame, for the history (`History::frame_begins`).
    pub(crate) fn history_before(&mut self, ctx: &egui::Context) {
        self.history.frame_begins(ctx, &mut self.show, &mut self.patch, &self.monitors);
    }

    /// The end of a frame, for the history (`History::frame_ends`).
    pub(crate) fn history_after(&mut self, ctx: &egui::Context) {
        self.history.frame_ends(ctx, &mut self.show, &mut self.patch, &self.monitors);
    }

    /// Ctrl+Z (`Way::Undo`) or Ctrl+Y (`Way::Redo`). While drawing point by
    /// point, Ctrl+Z takes the last point back instead. Nothing while a
    /// gesture is going on (a button or an arrow held). The status bar
    /// says what was done, or why not.
    pub(crate) fn undo_or_redo(&mut self, ctx: &egui::Context, way: Way) {
        if self.show.aids.pen.is_some() {
            if way == Way::Undo {
                self.show.aids.draft.pop();
            }
            return;
        }
        if Watch::busy(signs(ctx)) {
            return;
        }
        self.step_history(way, "");
    }

    /// Undoes or redoes the last step now, with the status bar's line
    /// (after `who`: « IA : » when the AI asked, `ai_bridge`). Returns what
    /// was done.
    pub(crate) fn step_history(&mut self, way: Way, who: &str) -> Answer {
        let revision = self.patch.revision();
        let answer = match way {
            Way::Undo => self.history.undo(&mut self.show, &mut self.patch, &self.monitors),
            Way::Redo => self.history.redo(&mut self.show, &mut self.patch, &self.monitors),
        };
        if self.patch.revision() != revision {
            // The add dialog may name a fixture type that is gone.
            self.patch_view.add = None;
        }
        if matches!(answer, Answer::Done { .. }) {
            self.forget_numbers();
        }
        let (text, error) = said(&answer, way);
        self.files.tell(format!("{who}{text}"), error);
        answer
    }

    /// Fixtures or surfaces may have changed numbers (a deletion, an undo,
    /// a redo): the menus and flashes kept by number forget them.
    pub(crate) fn forget_numbers(&mut self) {
        self.canvas.forget_numbers();
        self.sidebar.forget_numbers();
    }

    /// Another show is in place: a new history, nothing to undo.
    pub(crate) fn new_history(&mut self) {
        self.history = History::new(&mut self.show, &self.patch, &self.monitors);
    }
}

/// The status bar's line for what an undo or a redo did, and whether it
/// is an error.
fn said(answer: &Answer, way: Way) -> (String, bool) {
    match (answer, way) {
        (Answer::Nothing, Way::Undo) => ("Rien à annuler".to_owned(), false),
        (Answer::Nothing, Way::Redo) => ("Rien à refaire".to_owned(), false),
        (Answer::Done { label, notes }, _) => {
            let done = if way == Way::Undo { "Annulé" } else { "Refait" };
            let notes: String = notes.iter().map(|n| format!(" · {n}")).collect();
            (format!("{done} : {label}{notes}"), false)
        }
        (Answer::Refused(why), _) => (why.clone(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_says_what_was_done() {
        let done = Answer::Done { label: "Déplacer la surface".to_owned(), notes: vec!["sortie « VP » : l'écran « EPSON » n'est pas branché".to_owned()] };
        assert_eq!(said(&done, Way::Undo).0, "Annulé : Déplacer la surface · sortie « VP » : l'écran « EPSON » n'est pas branché");
        assert_eq!(said(&Answer::Nothing, Way::Redo), ("Rien à refaire".to_owned(), false));
        assert!(said(&Answer::Refused("non".to_owned()), Way::Undo).1);
    }
}
