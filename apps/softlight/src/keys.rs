//! The keys that work whatever has the keyboard: the emergency blackout
//! (Ctrl+B, ⌘B on a Mac), and the scene keys, found by their place on the
//! keyboard. Read every frame by the window (`DesignApp::frame`) before any
//! field or question can take the keys; output windows answer the blackout
//! key too (`output_window.rs`). Then the ordinary shortcuts of the main
//! window (`DesignApp::shortcuts`: with Ctrl or Shift, single keys, scenes
//! 1 to 9), read by `DesignApp::frame` once the pictures are computed and
//! not while a field has the keyboard or a question is on screen; while
//! drawing point by point only one of them is left (`while_drawing`). All
//! on the window's thread, under the application's lock.

use std::ops::ControlFlow;

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::model::{Focus, Mode, Show};
use crate::palette::Action;

/// The emergency blackout's key, answered in every window and every state.
pub const BLACKOUT_KEY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);

/// The safety controls, read first every frame: the blackout answers even
/// while a field is being typed in or a question is open, unlike the other
/// shortcuts. The key is consumed, so a field never also receives it.
pub fn safety_shortcuts(ctx: &egui::Context, show: &mut Show) {
    if ctx.input_mut(|i| i.consume_shortcut(&BLACKOUT_KEY)) {
        show.blackout = !show.blackout;
    }
}

/// The one shortcut read while the drawing tool (stylo, point par point) is
/// on: Origine alone, « Tout voir », which only moves the view. Enter,
/// Backspace and Escape belong to the tool (`pen.rs`); the other single
/// keys wait until it is done. Nothing while a field has the keyboard.
pub fn while_drawing(ctx: &egui::Context) -> Option<Action> {
    let home = ctx.input(|i| i.key_pressed(Key::Home) && i.modifiers.is_none());
    (home && !ctx.egui_wants_keyboard_input()).then_some(Action::ShowAll)
}

/// Whether the key at the place of `key` on a US keyboard was pressed
/// alone. Scene numbers follow the keys' places: on an AZERTY keyboard the
/// top row types & é " ' ( … without Shift, and egui reads some of them as
/// other keys (' is `Quote`), so scenes 4 and 8 could not be launched.
pub fn pressed_in_place(ctx: &egui::Context, key: Key) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| matches!(e, egui::Event::Key { physical_key: Some(place), pressed: true, repeat: false, modifiers, .. } if *place == key && modifiers.is_none()))
    })
}

/// Whether `key` was just pressed alone: a key held down repeats, and the
/// tempo would follow the keyboard's repeat rate.
fn pressed_once(ctx: &egui::Context, key: Key) -> bool {
    ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: pressed, pressed: true, repeat: false, modifiers, .. } if *pressed == key && modifiers.is_none())))
}

/// Ctrl+Z undoes, Ctrl+Y or Ctrl+Maj+Z redoes (⌘ on a Mac), the keys
/// consumed. Read with the other shortcuts, so never while a field has
/// the keyboard: there Ctrl+Z stays the field's own undo.
pub fn undo_shortcut(ctx: &egui::Context) -> Option<Action> {
    let take = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| pressed_first(i, modifiers, key));
    // Ctrl+Maj+Z first: Ctrl+Z would also take it.
    if take(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || take(Modifiers::COMMAND, Key::Y) {
        return Some(Action::Redo);
    }
    take(Modifiers::COMMAND, Key::Z).then_some(Action::Undo)
}

/// Takes every press of `key` with `modifiers` (as `consume_shortcut`
/// matches them: extra Shift or Alt allowed), and says whether one was a
/// first press: a key held down repeats, and one Ctrl+Z held must not
/// undo step after step.
fn pressed_first(input: &mut egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    let mut first = false;
    input.events.retain(|event| match event {
        egui::Event::Key { key: pressed, pressed: true, repeat, modifiers: held, .. } if *pressed == key && held.matches_logically(modifiers) => {
            first |= !*repeat;
            false
        }
        _ => true,
    });
    first
}

/// Whether Delete or Backspace deletes the selected fixtures: some are,
/// and the view shows fixtures, the plan or the patch (one selection for
/// both). Also what the palette and the Patch view's « Supprimer » offer.
/// Live and padlocks are refused later, with a line in the status bar
/// (`fixture_delete`). Never while typing: `shortcuts` reads no key then.
#[must_use]
pub fn deletes_fixtures(show: &Show) -> bool {
    show.view != crate::model::View::Outputs && show.focus == Focus::Fixtures && !show.selection.is_empty()
}

/// Whether Delete or Backspace went down alone this frame (a Mac's ⌫ key
/// is Backspace; Delete needs fn there): one deletion asked per press, a
/// held key's repeats left out.
fn delete_key_pressed(ctx: &egui::Context) -> bool {
    pressed_once(ctx, Key::Delete) || pressed_once(ctx, Key::Backspace)
}

/// Keys 1 to 9 launch the scenes in that place.
const SCENE_KEYS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

impl crate::DesignApp {
    /// Keyboard shortcuts; single keys are ignored while typing in a field.
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        if ctx.egui_wants_keyboard_input() {
            // Typing in a field: no shortcut, not even with Ctrl.
            return None;
        }
        if let ControlFlow::Break(answer) = self.modifier_shortcuts(ctx) {
            return answer;
        }
        if self.show.aids.pen.is_some() {
            // Enter, Backspace and Escape belong to the drawing tool; only
            // Origine (« Tout voir ») still answers.
            return while_drawing(ctx);
        }
        self.single_key_shortcuts(ctx)
    }

    /// Shortcuts with Ctrl (⌘) or Shift. `Break` ends the search with its
    /// answer (also when the palette, the help sheet or the media grid is
    /// open).
    fn modifier_shortcuts(&mut self, ctx: &egui::Context) -> ControlFlow<Option<Action>> {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let take = |shortcut: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&shortcut));
        if take(ctrl(Key::K)) {
            self.palette.open = true;
            return ControlFlow::Break(None);
        }
        // Ctrl+S saves the show (see `files.rs`); a scene is Ctrl+Alt+S.
        if take(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::S)) {
            return ControlFlow::Break(Some(Action::StoreScene));
        }
        // Ctrl+B is not here: `safety_shortcuts` answers it before anything.
        if take(ctrl(Key::U)) {
            return ControlFlow::Break(Some(Action::UpdateScene));
        }
        if self.palette.open || self.palette.help_open || self.show.media_grid.is_some() {
            return ControlFlow::Break(None);
        }
        if let Some(action) = undo_shortcut(ctx) {
            return ControlFlow::Break(Some(action));
        }
        if take(ctrl(Key::A)) {
            return ControlFlow::Break(Some(Action::SelectAll));
        }
        if take(KeyboardShortcut::new(Modifiers::SHIFT, Key::Q)) {
            return ControlFlow::Break(Some(Action::DrawQuad));
        }
        ControlFlow::Continue(())
    }

    /// Single keys, without a modifier: scenes 1 to 9 of the bank looked at, the lettered
    /// actions (T taps the tempo), deleting the selected surface, Escape
    /// (first out of a MIDI learn).
    fn single_key_shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        let pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        if let Some(scene) = SCENE_KEYS.iter().position(|k| pressed_in_place(ctx, *k)) {
            // As the banks show them: line by line.
            return self.show.bank_scenes(self.show.viewed_bank()).get(scene).copied().map(Action::LaunchScene);
        }
        if pressed_once(ctx, Key::T) {
            return Some(Action::Tap);
        }
        let single = [
            (Key::F1, Action::Help),
            (Key::G, Action::NextScene),
            (Key::L, Action::SetMode(Mode::Live)),
            (Key::E, Action::SetMode(Mode::Edit)),
            (Key::Home, Action::ShowAll),
            (Key::Q, Action::AddQuad),
            (Key::P, Action::DrawShape),
            (Key::C, Action::ToggleOutputCursor),
        ];
        if let Some((_, action)) = single.iter().find(|(k, _)| pressed(*k)) {
            return Some(*action);
        }
        if delete_key_pressed(ctx) {
            if deletes_fixtures(&self.show) {
                return Some(Action::DeleteFixtures);
            }
            // The Patch view shows no surface: nothing unseen is deleted.
            if let Focus::Surface(index) = self.show.focus
                && self.show.view != crate::model::View::Patch
                && self.show.layout_editable()
                && self.show.surfaces.get(index).is_some_and(|s| !s.locked)
            {
                self.show.delete_surface(index);
            }
        }
        if pressed(Key::Escape) && self.show.midi_learn.take().is_none() {
            return Some(Action::Deselect);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// One frame with a name field holding the keyboard; the safety key is
    /// read first, as in `DesignApp::frame`.
    fn frame(ctx: &egui::Context, show: &mut Show, text: &mut String, events: Vec<egui::Event>) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
        let input = egui::RawInput { events, screen_rect: Some(screen), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            safety_shortcuts(ui.ctx(), show);
            ui.text_edit_singleline(text).request_focus();
        });
        // No graphics card here: the font atlas is never uploaded.
        output.textures_delta.clear();
    }

    #[test]
    fn the_blackout_key_works_while_a_name_is_typed() {
        let ctx = egui::Context::default();
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut text = "Lyre".to_owned();
        frame(&ctx, &mut show, &mut text, Vec::new());
        frame(&ctx, &mut show, &mut text, Vec::new());
        assert!(ctx.egui_wants_keyboard_input(), "the field has the keyboard: other shortcuts are off");
        let modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::default() };
        let ctrl_b = egui::Event::Key { key: Key::B, physical_key: None, pressed: true, repeat: false, modifiers };
        frame(&ctx, &mut show, &mut text, vec![ctrl_b]);
        assert!(show.blackout);
        assert_eq!(text, "Lyre", "the field did not receive the key");
    }

    #[test]
    fn scene_keys_follow_the_keys_places_on_an_azerty_keyboard() {
        let ctx = egui::Context::default();
        // The key at the place of 4: on AZERTY it types ', read as `Quote`.
        let azerty_four = egui::Event::Key { key: Key::Quote, physical_key: Some(Key::Num4), pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let input = egui::RawInput { events: vec![azerty_four], ..Default::default() };
        let mut found = (false, false);
        let mut output = ctx.run_ui(input, |ui| found = (pressed_in_place(ui.ctx(), Key::Num4), pressed_in_place(ui.ctx(), Key::Num5)));
        output.textures_delta.clear();
        assert_eq!(found, (true, false));
    }

    #[test]
    fn the_tap_key_held_down_taps_once() {
        let ctx = egui::Context::default();
        let t = |repeat| egui::Event::Key { key: Key::T, physical_key: Some(Key::T), pressed: true, repeat, modifiers: Modifiers::NONE };
        let tapped = |event| {
            let mut found = false;
            let mut output = ctx.run_ui(egui::RawInput { events: vec![event], ..Default::default() }, |ui| found = pressed_once(ui.ctx(), Key::T));
            output.textures_delta.clear();
            found
        };
        assert!(tapped(t(false)));
        assert!(!tapped(t(true)), "the keyboard's repeats are not taps");
    }

    #[test]
    fn ctrl_z_undoes_ctrl_y_and_ctrl_shift_z_redo() {
        let ctx = egui::Context::default();
        let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::default() };
        // A press, let go in the same frame unless `held`.
        let frame = |key: Key, modifiers: Modifiers, held: bool| {
            let press = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            let release = egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers };
            let events = if held { vec![press] } else { vec![press, release] };
            let mut found = None;
            let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| found = undo_shortcut(ui.ctx()));
            output.textures_delta.clear();
            found
        };
        let read = |key, modifiers| frame(key, modifiers, false);
        assert_eq!(read(Key::Z, ctrl), Some(Action::Undo));
        assert_eq!(read(Key::Y, ctrl), Some(Action::Redo));
        assert_eq!(read(Key::Z, Modifiers { shift: true, ..ctrl }), Some(Action::Redo));
        assert_eq!(read(Key::Z, Modifiers::NONE), None, "Z alone is not undo");
        // Held down: the keyboard repeats the press, which egui marks as a
        // repeat since Z is still down. One step only.
        assert_eq!(frame(Key::Z, ctrl, true), Some(Action::Undo));
        assert_eq!(frame(Key::Z, ctrl, true), None, "a repeat does not undo again");
    }

    #[test]
    fn the_delete_key_held_down_asks_once() {
        let ctx = egui::Context::default();
        let frame = |key: Key, modifiers: Modifiers| {
            let press = egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers };
            let mut found = false;
            let mut output = ctx.run_ui(egui::RawInput { events: vec![press], ..Default::default() }, |ui| found = delete_key_pressed(ui.ctx()));
            output.textures_delta.clear();
            found
        };
        assert!(frame(Key::Delete, Modifiers::NONE));
        assert!(!frame(Key::Delete, Modifiers::NONE), "still down: the keyboard's repeat");
        assert!(frame(Key::Backspace, Modifiers::NONE), "a Mac's ⌫");
        assert!(!frame(Key::Escape, Modifiers::NONE));
        let release = |key| egui::Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers: Modifiers::NONE };
        let mut output = ctx.run_ui(egui::RawInput { events: vec![release(Key::Delete), release(Key::Backspace)], ..Default::default() }, |_| {});
        output.textures_delta.clear();
        assert!(!frame(Key::Delete, Modifiers { ctrl: true, command: true, ..Modifiers::default() }), "not with Ctrl");
    }

    #[test]
    fn the_delete_key_deletes_fixtures_only_when_some_are_selected_and_on_screen() {
        let mut show = Show::demo(Path::new("pas-de-medias"), Path::new("pas-de-materiaux"));
        assert!(!deletes_fixtures(&show), "nothing selected");
        show.selection = [2, 5].into_iter().collect();
        assert!(deletes_fixtures(&show));
        show.view = crate::model::View::Patch;
        assert!(deletes_fixtures(&show), "one selection for the plan and the patch");
        show.view = crate::model::View::Outputs;
        assert!(!deletes_fixtures(&show), "no fixture is shown there");
        show.view = crate::model::View::Canvas;
        show.focus = Focus::Surface(0);
        assert!(!deletes_fixtures(&show), "a surface is shown: it is the surface's key");
    }

    fn key(key: Key) -> egui::Event {
        egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    /// One frame read as `DesignApp::shortcuts` does while drawing, with a
    /// focused name field on screen when `field` is given.
    fn drawing_frame(ctx: &egui::Context, events: Vec<egui::Event>, mut field: Option<&mut String>) -> Option<Action> {
        let input = egui::RawInput { events, ..Default::default() };
        let mut found = None;
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(text) = field.as_deref_mut() {
                ui.text_edit_singleline(text).request_focus();
            }
            found = while_drawing(ui.ctx());
        });
        output.textures_delta.clear();
        found
    }

    #[test]
    fn origine_shows_everything_even_while_drawing_point_by_point() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.aids.start_pen(crate::model::PenTarget::Quad);
        assert!(show.aids.pen.is_some(), "the drawing tool is on: `shortcuts` asks `while_drawing` only");
        let ctx = egui::Context::default();
        assert_eq!(drawing_frame(&ctx, vec![key(Key::Home)], None), Some(Action::ShowAll));
        for other in [Key::Enter, Key::Backspace, Key::Escape, Key::Q, Key::G] {
            assert_eq!(drawing_frame(&ctx, vec![key(other)], None), None, "{other:?} stays the tool's or waits");
        }
    }

    #[test]
    fn origine_typed_in_a_field_does_not_move_the_view() {
        let ctx = egui::Context::default();
        let mut text = "Lyre".to_owned();
        drawing_frame(&ctx, Vec::new(), Some(&mut text));
        drawing_frame(&ctx, Vec::new(), Some(&mut text));
        assert!(ctx.egui_wants_keyboard_input());
        assert_eq!(drawing_frame(&ctx, vec![key(Key::Home)], Some(&mut text)), None);
    }
}
