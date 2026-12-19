//! What eframe calls: a thin shell around the application's state
//! (`DesignApp`), which it shares with the playback thread behind one
//! lock. The shell takes the lock to work out a frame and releases it for
//! everything that waits: before the frame, the list of the screens asked
//! of the system and the user's materials folder read from the disk, when
//! they are due (`between_frames.rs`), and the cap's sleep; each output
//! window being shown (`output_window::show_windows` takes the lock only
//! to draw one; showing it can wait for its screen), the screen's refresh
//! after the frame (eframe draws the main window once `ui` has returned),
//! and the file dialogs and disk writes the frame asked for
//! (`deferred.rs`). Meanwhile the playback thread (`playback_thread.rs`)
//! keeps the show playing and its DMX computed. How long a frame held the
//! lock is measured here, for the Performances window (`perf::Part::Locked`).
//!
//! All on the window's thread. One lock only, never taken twice at once on
//! this thread (each use below ends before the next), and never by the
//! other threads (network and USB watchers, DMX sending, video readers,
//! the AI's door: its orders are carried out here, in `logic`,
//! `ai_bridge.rs`): nothing can wait for itself. A lock left by a thread that panicked is
//! used all the same (`threads::lock`).
//!
//! When softlight closes: the playback thread is stopped and waited for
//! first, so no tick follows; then the AI's door is shut (its threads
//! waited for without the lock); then the light is cut
//! (`DmxOutput::stop`); then the changes no file holds go to the recovery
//! copy.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::DesignApp;
use crate::frame_pace::Pacer;
use crate::playback_thread::{self, PlaybackThread};
use crate::threads::lock;
use crate::{between_frames, deferred, gpu_choice, main_window, output_window, theme};

/// The window as eframe sees it.
struct Shell {
    /// The playback thread; `None` if the system refused one (the window
    /// then plays the show alone), and once softlight is closing. Declared
    /// first, so dropped first: the thread has stopped and let go of the
    /// state before the shell lets go of it, and the state (graphics card
    /// resources, the DMX output) always ends on the window's thread.
    playback: Option<PlaybackThread>,
    /// The whole program's state, shared with the playback thread.
    app: Arc<Mutex<DesignApp>>,
    /// The frame cap's timetable (`frame_pace`): its sleep is taken here,
    /// without the lock.
    pacer: Pacer,
}

impl Shell {
    /// Builds the application, then starts the playback thread on it.
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let app = Arc::new(Mutex::new(DesignApp::new(cc)));
        let playback = match playback_thread::start(Arc::clone(&app)) {
            Ok(thread) => {
                lock(&app).thread_playing = true;
                Some(thread)
            }
            Err(e) => {
                lock(&app).playback_unavailable(&format!("impossible à démarrer ({e})"));
                None
            }
        };
        Self { playback, app, pacer: Pacer::default() }
    }

    /// Should the playback thread have ended by itself (a tick panicked):
    /// the window plays the show alone from now on, hidden or not. Only
    /// that one panic is survived: if the same state makes the window's
    /// own tick panic, softlight ends (nothing catches it there).
    fn check_playback(&mut self) {
        if self.playback.as_ref().is_some_and(PlaybackThread::has_ended) {
            self.playback = None;
            lock(&self.app).playback_unavailable("arrêté de lui-même");
        }
    }

    /// The file dialogs and disk writes the application recorded, done
    /// with the lock free; each answer is applied under it again. A dialog
    /// belongs to the main window (`frame`).
    fn serve_deferred(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        deferred::serve(&self.app, &mut deferred::Native { parent: frame }, DesignApp::take_deferred, |app, outcome| app.apply_outcome(ctx, outcome));
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let limit = lock(&self.app).begin_frame(&ctx);
        // The screens and the user's materials folder, when they are due:
        // asked of the system and read from the disk without the lock.
        between_frames::look_up(&self.app, &ctx);
        // The cap's sleep, without the lock.
        let waited = self.pacer.wait(limit);
        let in_frame = {
            let mut app = lock(&self.app);
            let since = Instant::now();
            app.frame(ui, frame, waited);
            since.elapsed()
        };
        // Each output window is shown with the lock free.
        let in_outputs = output_window::show_windows(&ctx, &self.app);
        let limit = {
            let mut app = lock(&self.app);
            app.end_frame(&ctx, frame, in_frame + in_outputs);
            app.fps_limit
        };
        self.serve_deferred(&ctx, frame);
        match limit {
            Some(_) => ctx.request_repaint_after(self.pacer.until_next()),
            None => ctx.request_repaint(),
        }
    }

    /// Called before every `ui`, and alone while nothing is drawn
    /// (`DesignApp::hidden_work`).
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.check_playback();
        lock(&self.app).hidden_work(ctx);
        // The AI's orders (« Autoriser l'IA »), carried out here, inside the
        // window's own turn: the playback thread never waits for the AI.
        lock(&self.app).serve_ai();
        // The recovery copy of a show playing minimized is written here.
        self.serve_deferred(ctx, frame);
    }

    /// The main window starts each frame in the panels' colour: the panels
    /// need no fill of their own (`panel_frame`). eframe does not ask for
    /// the colour of an output window, which it clears to black
    /// (`output_window::cleared_black`).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG_PANEL.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        // The thread first, without the lock (it may be waiting for it):
        // no tick may follow the light cut.
        if let Some(thread) = self.playback.take() {
            thread.stop();
        }
        // The AI's door shut under the lock, its threads waited for after
        // it (they hold no part of the state).
        let ai = lock(&self.app).ai.close();
        drop(ai);
        lock(&self.app).exit();
    }
}

/// Opens the main window and runs softlight until it is closed. An error
/// is a start that failed: no graphics card found (`gpu_choice`), or the
/// system refused the window; `main` reports it.
pub fn run() -> eframe::Result {
    #[cfg(target_os = "macos")]
    main_window::stay_awake();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("softlight")
            // Shrunk to the screen in the first frames if it is smaller.
            .with_inner_size(main_window::WINDOW_SIZE)
            .with_min_inner_size(main_window::MIN_SIZE),
        renderer: eframe::Renderer::Wgpu,
        // The best real graphics card, vertical sync (`gpu_choice`).
        wgpu_options: gpu_choice::wgpu_options(),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native("softlight", options, Box::new(|cc| Ok(Box::new(Shell::new(cc)))))
}
