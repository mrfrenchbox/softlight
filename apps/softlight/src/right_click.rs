//! A right-click that always opens its menu. egui opens a context menu
//! only on a secondary *click*: the button released less than 6 points
//! from where it went down and within 0.8 s. A right-click with a small
//! slip of the mouse, or held a little, opened nothing (« je n'arrive pas
//! à faire clic droit sur la light »). Here what the menu is about is
//! chosen when the button goes down (`RightPress::follow`), and the menu
//! opens when it is let go, whatever the pointer did meanwhile. The middle
//! button and Space + drag keep panning the plan: only the secondary
//! button is read.
//!
//! Used by the plan (`canvas/menus.rs`) and the Lyres and Fixes lists
//! (`sidebar/fixture_list.rs`), and through `widget_menu` by the rows and
//! section titles of the inspector (`row_menu.rs`) and the « Assigner au
//! MIDI » of the top bar and the bottom panel (`midi_list::assign_menu`):
//! since 25 December 2026, the right-click is the only way to a row's MIDI
//! and tempo, so it must open every time. Every frame, on the window's
//! thread.

use egui::containers::SetOpenCommand;
use egui::{PointerButton, Response, Ui};

/// The secondary button this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Button {
    /// It went down this frame.
    pub pressed: bool,
    /// It is down.
    pub down: bool,
    /// It was let go this frame.
    pub released: bool,
}

impl Button {
    /// The secondary button as egui saw it this frame.
    #[must_use]
    pub fn read(ctx: &egui::Context) -> Self {
        ctx.input(|i| Self {
            pressed: i.pointer.button_pressed(PointerButton::Secondary),
            down: i.pointer.button_down(PointerButton::Secondary),
            released: i.pointer.button_released(PointerButton::Secondary),
        })
    }
}

/// What a right press chose, until the button is let go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RightPress<T> {
    /// What was under the pointer when the button went down here.
    target: Option<T>,
}

impl<T> Default for RightPress<T> {
    fn default() -> Self {
        Self { target: None }
    }
}

impl<T: Copy> RightPress<T> {
    /// Follows the secondary button this frame. `under`: what is under
    /// the pointer, over this widget, when the button goes down (`None`:
    /// not over it), asked only then. Returns the target whose menu opens
    /// now: on the release, wherever the pointer went meanwhile and
    /// however long the button was held. A press and its release in one
    /// frame open at once.
    pub fn follow(&mut self, button: Button, under: impl FnOnce() -> Option<T>) -> Option<T> {
        if button.pressed {
            self.target = under();
        }
        if button.released {
            return self.target.take();
        }
        if !button.down {
            // A press this widget never saw the end of (another view).
            self.target = None;
        }
        None
    }
}

/// What the menu does this frame: open (`Some(true)`) when a release
/// chose it; close (`Some(false)`) on a new right press here, so the next
/// release opens a fresh one where it is, or on a primary click on the
/// widget; otherwise stay as it is.
#[must_use]
pub const fn menu_command(opened: bool, pressed_here: bool, clicked: bool) -> Option<bool> {
    if opened {
        Some(true)
    } else if pressed_here || clicked {
        Some(false)
    } else {
        None
    }
}

/// A context menu on `response`, at the pointer, opened or closed by
/// `command` (`menu_command`). Like `Response::context_menu`, but under
/// this module's rule instead of egui's secondary click.
pub fn menu(response: &Response, command: Option<bool>, add_contents: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(response).open_memory(command.map(SetOpenCommand::Bool)).at_pointer_fixed().show(add_contents);
}

/// `menu` for a widget that keeps no state of its own: what a right press
/// on it chose waits in egui's memory, under its id, until the release.
pub fn widget_menu(response: &Response, add_contents: impl FnOnce(&mut Ui)) {
    let button = Button::read(&response.ctx);
    let over = response.contains_pointer();
    let id = response.id.with("right-press");
    let opened = response.ctx.data_mut(|d| d.get_temp_mut_or_default::<RightPress<()>>(id).follow(button, || over.then_some(()))).is_some();
    menu(response, menu_command(opened, button.pressed && over, response.clicked()), add_contents);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Button = Button { pressed: true, down: true, released: false };
    const HELD: Button = Button { pressed: false, down: true, released: false };
    const RELEASE: Button = Button { pressed: false, down: false, released: true };
    const NOTHING: Button = Button { pressed: false, down: false, released: false };

    #[test]
    fn the_target_is_chosen_when_the_button_goes_down() {
        let mut press = RightPress::default();
        assert_eq!(press.follow(PRESS, || Some("Spot 1")), None);
        // The pointer slipped onto something else while held: the menu is
        // still about what was pressed.
        assert_eq!(press.follow(HELD, || Some("Spot 2")), None);
        assert_eq!(press.follow(RELEASE, || Some("Spot 2")), Some("Spot 1"), "a release after a small move opens");
        assert_eq!(press.follow(NOTHING, || None), None, "once");
    }

    #[test]
    fn held_long_it_still_opens_and_a_quick_click_opens_at_once() {
        let mut press = RightPress::default();
        press.follow(PRESS, || Some(3));
        for _ in 0..100 {
            assert_eq!(press.follow(HELD, || None), None);
        }
        assert_eq!(press.follow(RELEASE, || None), Some(3));
        let click = Button { pressed: true, down: false, released: true };
        assert_eq!(press.follow(click, || Some(4)), Some(4));
    }

    #[test]
    fn a_press_elsewhere_opens_nothing_here() {
        let mut press: RightPress<u8> = RightPress::default();
        press.follow(PRESS, || None);
        assert_eq!(press.follow(RELEASE, || Some(1)), None);
        // A press whose release this widget did not see is forgotten.
        press.follow(PRESS, || Some(2));
        press.follow(NOTHING, || None);
        assert_eq!(press.follow(RELEASE, || None), None);
    }

    #[test]
    fn the_menu_opens_on_release_and_closes_on_a_new_press_or_a_click() {
        assert_eq!(menu_command(true, false, false), Some(true));
        assert_eq!(menu_command(false, true, false), Some(false));
        assert_eq!(menu_command(false, false, true), Some(false));
        assert_eq!(menu_command(false, false, false), None, "stays as it is");
    }
}
