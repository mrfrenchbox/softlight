//! What the window's thread looks up around the computer between two
//! frames, with the application's lock free: the screens plugged in (every
//! 3 s, and at once when the output inspector asks) and the user's
//! materials folder (every second). Both ask the system or the disk, which
//! can take long (a projector being plugged in, a folder on a slow drive):
//! under the lock they would hold the playback thread, and the light with
//! it.
//!
//! Each follows the pattern of `deferred.rs` (`without_lock`): under the
//! lock, only whether it is due and what must be known for it; then the
//! system call or the disk, the lock free; then the result is put in place
//! under the lock again. The window's shell (`shell.rs`) calls `look_up`
//! at the start of every frame, before the cap's wait; nothing here runs
//! while the window is hidden.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::media;
use crate::output_window::{self, Monitor};
use crate::threads::lock;

/// Time between two listings of the screens.
const SCREENS_EVERY: Duration = Duration::from_secs(3);
/// Seconds between two checks of the user's materials folder.
const RELOAD_EVERY: f64 = 1.0;

/// One look-up done with the lock of `state` free: `ask` says under the
/// lock whether it is due, and gives what must be known for it (`None`:
/// nothing to do now); `work` does the part that can wait, without the
/// lock; `apply` puts what it found in place, under the lock again. Never
/// call it with the lock held.
pub fn without_lock<T, Asked, Found>(state: &Mutex<T>, ask: impl FnOnce(&mut T) -> Option<Asked>, work: impl FnOnce(Asked) -> Found, apply: impl FnOnce(&mut T, Found)) {
    let Some(asked) = ask(&mut lock(state)) else { return };
    // No lock here: the system or the disk may take its time.
    let found = work(asked);
    apply(&mut lock(state), found);
}

/// The frame's look-ups, each with the lock free while it waits. Called by
/// the window's shell at the start of every frame, without the lock.
pub fn look_up(app: &Mutex<crate::DesignApp>, ctx: &egui::Context) {
    without_lock(app, |app| app.screens_due(ctx), |()| output_window::monitors(), crate::DesignApp::screens_listed);
    without_lock(app, crate::DesignApp::materials_due, |loaded| media::scan_user_shaders(&loaded), crate::DesignApp::materials_read);
}

/// Whether the screens are to be listed again: the inspector asked
/// (`asked`), or the last listing is `SCREENS_EVERY` old.
fn listing_due(asked: bool, since_last: Duration) -> bool {
    asked || since_last >= SCREENS_EVERY
}

/// Whether the list just read (`now`) tells of other screens than the one
/// in use (`before`): another name or size at some place. An empty list
/// means the system could not answer: the last one is kept.
fn screens_changed(before: &[Monitor], now: &[Monitor]) -> bool {
    !now.is_empty() && now.iter().map(|m| (&m.name, m.width, m.height)).ne(before.iter().map(|m| (&m.name, m.width, m.height)))
}

/// Whether the user's materials folder is to be read again at `now`,
/// last read at `last` (both in seconds of egui's clock).
fn reload_due(last: f64, now: f64) -> bool {
    now - last > RELOAD_EVERY
}

impl crate::DesignApp {
    /// Under the lock: whether the screens are to be listed now, every few
    /// seconds, or at once when the output inspector asks
    /// (`output_window::relist_now`). The listing itself
    /// (`output_window::monitors`) is done by `look_up` without the lock.
    fn screens_due(&mut self, ctx: &egui::Context) -> Option<()> {
        let asked = ctx.data_mut(|d| d.remove_temp::<bool>(output_window::relist_now())).unwrap_or(false);
        if !listing_due(asked, self.monitors_checked.elapsed()) {
            return None;
        }
        self.monitors_checked = Instant::now();
        Some(())
    }

    /// Under the lock: the screens as just listed. A projector plugged in
    /// or out keeps each output on its own screen, found by name
    /// (`output_window::follow_screens`).
    fn screens_listed(&mut self, now: Vec<Monitor>) {
        if screens_changed(&self.monitors, &now) {
            output_window::follow_screens(&self.monitors, &now, &mut self.show.outputs);
            self.monitors = now;
            // Outputs following their screens: not a step to undo.
            self.history.screens_listed(&self.show, &self.monitors);
        }
    }

    /// Under the lock: what reading the materials folder found, put in the
    /// library (`Show::apply_user_materials`). Files from the disk are not
    /// a step to undo.
    fn materials_read(&mut self, scan: media::ShaderScan) {
        self.show.apply_user_materials(scan);
        self.history.library_read(&self.show);
    }

    /// Under the lock: every second, what the library holds of the user's
    /// materials, so `look_up` can read the folder without the lock
    /// (`media::scan_user_shaders`) and hand back what changed
    /// (`Show::apply_user_materials`).
    fn materials_due(&mut self) -> Option<media::LoadedShaders> {
        if !reload_due(self.last_reload, self.last_frame) {
            return None;
        }
        self.last_reload = self.last_frame;
        Some(self.show.user_materials_loaded())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_runs_with_the_lock_free_and_its_result_is_applied_under_it() {
        let state = Mutex::new(Vec::<String>::new());
        let mut lock_was_free = None;
        without_lock(
            &state,
            |log| {
                log.push("asked".to_owned());
                Some(7)
            },
            |asked| {
                // The playback thread could take the lock now.
                lock_was_free = Some(state.try_lock().is_ok());
                asked * 6
            },
            |log, found| log.push(format!("found {found}")),
        );
        assert_eq!(lock_was_free, Some(true));
        assert_eq!(*lock(&state), ["asked", "found 42"]);
    }

    #[test]
    fn nothing_runs_when_nothing_is_due() {
        let state = Mutex::new(0_u32);
        let mut worked = false;
        without_lock(&state, |_| None::<()>, |()| worked = true, |count, ()| *count += 1);
        assert!(!worked);
        assert_eq!(*lock(&state), 0, "nothing applied either");
    }

    #[test]
    fn the_screens_are_listed_every_three_seconds_or_at_once_when_asked() {
        assert!(!listing_due(false, Duration::from_millis(2900)));
        assert!(listing_due(false, SCREENS_EVERY));
        assert!(listing_due(true, Duration::ZERO), "the inspector's button");
    }

    fn screen(name: &str, width: u32) -> Monitor {
        Monitor { name: name.to_owned(), width, height: 1080, primary: false, refresh_hz: 60.0 }
    }

    #[test]
    fn only_another_list_of_screens_moves_the_outputs() {
        let before = [screen("Portable", 1920), screen("VP jardin", 1920)];
        assert!(!screens_changed(&before, &before.clone()));
        assert!(screens_changed(&before, &[screen("Portable", 1920)]), "one unplugged");
        assert!(screens_changed(&before, &[screen("Portable", 1920), screen("VP jardin", 1280)]), "another size");
        assert!(!screens_changed(&before, &[]), "the system could not answer: the last list is kept");
        // The rate or the main screen alone changes nothing, as before.
        let faster = [Monitor { refresh_hz: 120.0, ..screen("Portable", 1920) }, screen("VP jardin", 1920)];
        assert!(!screens_changed(&before, &faster));
    }

    #[test]
    fn the_materials_folder_is_read_once_a_second() {
        assert!(!reload_due(10.0, 10.5));
        assert!(!reload_due(10.0, 11.0));
        assert!(reload_due(10.0, 11.01));
        assert!(reload_due(0.0, 1.5), "at the first frame");
    }
}
