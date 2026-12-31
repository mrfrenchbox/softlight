//! One tick of the show: it is played (`Show::update`), then what it gives
//! every patched fixture is computed as DMX and handed to the output
//! (`send_dmx`). The window ticks in each of its frames (`DesignApp::frame`
//! plays the show before drawing and sends the DMX last); the playback
//! thread (`playback_thread.rs`) does a whole tick here when the window
//! has not for about 20 ms, so fades stay smooth while the window is slow,
//! hidden, held by a file dialog, or waiting for a screen to show an
//! output window (the lock is free during every such wait, `shell.rs`).
//!
//! A tick begins with what the MIDI controllers (`crate::midi`), the
//! gamepads (`crate::pads`), the phones (`crate::remote`) and the
//! listening thread (`crate::listen`:
//! the tempo heard in the sound) sent, and the timecodes
//! (`crate::timecode`) (before the show is played, so it
//! counts at once) and ends with what the MIDI controllers show back: both work
//! with the window hidden too.
//!
//! Methods of `DesignApp`, always under the application's lock, on the
//! window's thread or the playback thread. A tick touches the show, the
//! patch, the MIDI controllers and the DMX output only, and reads the colours pixel mapping last
//! got back from the pictures (`pixel_map`, plain memory): never the
//! window, the graphics card or files. While the window is not drawn, no
//! new picture comes: pixel-mapped fixtures keep the last one's colours.
//! It is short and waits for nothing, with one exception: when the
//! output is on and its network card was changed, the tick that sees it
//! opens the network part again (`DmxOutput::sync` → `open_network`),
//! which gives the old sending thread 120 ms for its dark frames, asks the
//! system for the card's broadcast address and opens a socket, all under
//! the lock. Rare (a change of card in the Interfaces view), and the light
//! of the network part is cut during it anyway; the USB boxes keep the
//! frames they have for that long.
//!
//! Both threads read the show's time from one clock (`clock`), which never
//! goes backwards, and which starts at the window's first frame: before
//! it, a tick does nothing (`playback_thread::continued_clock`). `Ticking`
//! borrows what a tick needs apart from the show.

use std::time::Instant;

use crate::dmx_output::DmxOutput;
use crate::model::Show;
use crate::perf::{TickLog, Ticker};
use crate::pixel_map::Sampled;
use crate::playback_thread::{Played, continued_clock};
use crate::{patch_bridge, real_types};

/// What a tick uses besides the canvas' show, borrowed apart from it, so
/// a tick can change the show while it reads the patch.
pub(crate) struct Ticking<'a> {
    /// The real patch: types, addresses, destinations.
    pub patch: &'a sl_show::Show,
    /// The canvas pictures as last read back, for pixel mapping.
    pub sampled: &'a Sampled,
    /// What making the DMX works out, its memory kept between two ticks.
    pub buffers: &'a mut patch_bridge::Buffers,
    /// The DMX output.
    pub dmx: &'a mut DmxOutput,
    /// The frames last computed, for the DMX monitor.
    pub frames: &'a mut sl_engine::Frames,
    /// Who ticked, and when.
    pub ticks: &'a mut TickLog,
    /// The MIDI controllers.
    pub midi: &'a mut crate::midi::Midi,
    /// The gamepads.
    pub pads: &'a mut crate::pads::Pads,
    /// The phone remote.
    pub remote: &'a mut crate::remote::Remote,
    /// The OSC link.
    pub osc: &'a mut crate::osc::Osc,
    /// The tempo heard in the sound.
    pub listen: &'a mut crate::listen::Listen,
    /// The videos' sound.
    pub sound: &'a mut crate::sound::Sound,
    /// The timecodes received.
    pub timecode: &'a mut crate::timecode::Timecodes,
    /// The laser boxes.
    pub lasers: &'a mut crate::laser_output::LaserLinks,
    /// The outputs sent to other programs.
    pub shared: &'a mut crate::shared_output::SharedOutputs,
    /// The last frame's time on egui's clock, and the real time it was
    /// read at: where the show's clock carries on from. `None` until the
    /// window's first frame.
    pub frame: Option<(f64, Instant)>,
}

/// The show's clock at `at`, in seconds: egui's clock at the last frame
/// (`frame`: its time, and the real time it was read at), carried on by
/// the real time since. Never before `previous`, the show's last tick,
/// whoever did it. `None` before the window's first frame.
fn clock_at(frame: Option<(f64, Instant)>, at: Instant, previous: f64) -> Option<f64> {
    continued_clock(frame.map(|(time, read_at)| (time, at.saturating_duration_since(read_at))), previous)
}

impl Ticking<'_> {
    /// A whole tick at `at`: the patch's mirror, what the MIDI controllers
    /// sent, the show's output, the DMX and what the controllers show.
    /// Nothing, and no tick counted, before the window's first frame:
    /// there is no clock to play the show at yet.
    pub(crate) fn tick(&mut self, show: &mut Show, at: Instant, by: Ticker) {
        let Some(now) = clock_at(self.frame, at, show.now) else { return };
        real_types::sync(show, self.patch);
        self.midi.input(show, now);
        self.pads.input(show, now);
        self.remote.input(show, now);
        self.listen.input(show, now, at);
        self.osc.exchange(show, now);
        self.timecode.input(show, self.midi.take_timecodes(), at);
        show.update(now);
        self.sound.follow(show, at);
        self.send(show);
        self.ticks.note(at, by);
    }

    /// What the canvas gives every patched fixture, as DMX, to the output
    /// (when it is on) and to the monitor.
    pub(crate) fn send(&mut self, show: &mut Show) {
        // The patch may have changed during the frame (the add dialog, the
        // patch view): the mirror the DMX reads follows first (cheap when
        // nothing changed).
        real_types::sync(show, self.patch);
        patch_bridge::sync_addresses(show, self.patch);
        show.follow_lasers();
        // The laser boxes first: a dark beam waits for nothing.
        self.lasers.follow(show);
        // Then the pictures other programs show: black does not wait for a
        // window to be drawn.
        self.shared.darken(show);
        *self.frames = patch_bridge::frames(show, self.patch, self.sampled, self.buffers);
        if show.mode == crate::model::Mode::Live {
            // Over for good: back in Édition, it is asked for again.
            show.channel_test = None;
        }
        crate::channel_test::apply(show, self.patch.patch(), self.frames);
        self.dmx.set_blackout(show.blackout);
        if self.dmx.is_on() {
            self.dmx.sync(self.patch.outputs(), self.frames.clone());
        }
        // The controllers show what goes out (queued, never waited for).
        self.midi.feedback(show);
    }
}

impl crate::DesignApp {
    /// A frame of the window begins, before the cap's wait: egui's clock
    /// is noted with the real time it was read at (the show's clock
    /// carries on from there, `clock`), and the time between two frames is
    /// smoothed for the status bar. Returns the cap on frames per second,
    /// for the wait the shell then takes without the lock.
    pub(crate) fn begin_frame(&mut self, ctx: &egui::Context) -> Option<u32> {
        let (now, in_front) = ctx.input(|i| (i.time, crate::frame_pace::in_front(i.raw.viewports.values().map(|window| window.focused))));
        #[allow(clippy::cast_possible_truncation)] // a frame interval in ms
        let interval = ((now - self.last_frame) * 1000.0) as f32;
        self.last_frame = now;
        self.frame_start = Some(Instant::now());
        self.frame_ms = self.frame_ms * 0.95 + interval.clamp(0.0, 1000.0) * 0.05;
        // Behind another program, a driver may hold softlight's frames
        // back: the status bar and the Performances window say so.
        self.standing.note(in_front, self.fps_limit, now);
        self.fps_limit
    }

    /// Frames per second, smoothed: what the status bar shows.
    pub(crate) fn fps(&self) -> f32 {
        if self.frame_ms > 0.0 { 1000.0 / self.frame_ms } else { 0.0 }
    }

    /// The show, and the other parts a tick uses.
    fn ticking(&mut self) -> (&mut Show, Ticking<'_>) {
        let frame = self.frame_start.map(|read_at| (self.last_frame, read_at));
        let ticking = Ticking { patch: &self.patch, sampled: self.layers.sampled(), buffers: &mut self.buffers, dmx: &mut self.dmx, frames: &mut self.frames, ticks: &mut self.ticks, midi: &mut self.midi, pads: &mut self.pads, remote: &mut self.remote, osc: &mut self.osc, listen: &mut self.listen, sound: &mut self.sound, timecode: &mut self.timecode, lasers: &mut self.lasers, shared: &mut self.shared, frame };
        (&mut self.show, ticking)
    }

    /// The show's clock at `at`, in seconds (`clock_at`), for a frame of
    /// the window: `begin_frame` has set it. (Should it not have, the
    /// show's last time.)
    pub(crate) fn clock(&self, at: Instant) -> f64 {
        let frame = self.frame_start.map(|read_at| (self.last_frame, read_at));
        clock_at(frame, at, self.show.now).unwrap_or(self.show.now)
    }

    /// A whole tick at `at`, outside a frame. Done by the playback thread;
    /// by the window itself while hidden if that thread could not start.
    /// Nothing before the window's first frame (`Ticking::tick`).
    pub(crate) fn tick(&mut self, at: Instant, by: Ticker) {
        let (show, mut ticking) = self.ticking();
        ticking.tick(show, at, by);
    }

    /// The DMX of the show as it is now, to the output and the monitor,
    /// counted as a tick of the window: at the end of every frame (the
    /// show was played at its start).
    pub(crate) fn send_dmx(&mut self) {
        let (show, mut ticking) = self.ticking();
        ticking.send(show);
        ticking.ticks.note(Instant::now(), Ticker::Window);
    }

    /// The DMX switch: on → off (light cut first), off → on. Never decided
    /// by the output's health, so a part that failed never keeps the rest
    /// from being switched off; a failed network part is restarted from
    /// the Interfaces view.
    pub(crate) fn toggle_dmx(&mut self) {
        if self.dmx.is_on() {
            self.dmx.stop();
        } else {
            self.dmx.start(self.patch.outputs(), self.frames.clone());
        }
    }

    /// The playback thread does not run (`why`: it could not start, or
    /// it stopped by itself): the window plays the show alone, and says so
    /// (the light then follows the window's pace).
    pub(crate) fn playback_unavailable(&mut self, why: &str) {
        self.thread_playing = false;
        crate::error_report::note(format!("fil de lecture indisponible : {why}"));
        self.files.tell("Fil de lecture indisponible : la lumière suit le rythme de la fenêtre (relancer softlight)", true);
    }
}

impl Played for crate::DesignApp {
    fn last_tick(&self) -> Option<Instant> {
        self.ticks.last()
    }

    fn tick_from_thread(&mut self, at: Instant) {
        self.tick(at, Ticker::Thread);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_tick_of_the_playback_thread_sends_the_last_colours_read() {
        use crate::model::Kind;
        use crate::patch_bridge::{GroupChoice, add};
        use crate::pixel_map::ReadBack;
        use crate::state::{Setting, Value};
        use crate::surfaces::{Shape, Surface};
        use egui::Pos2;
        use sl_show::{Address, Fixture, FixtureId, Position, builtin};
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.add_surface(Surface::new("Mur", Shape::Quad([Pos2::new(0.0, 0.0), Pos2::new(8.0, 0.0), Pos2::new(8.0, 8.0), Pos2::new(0.0, 8.0)])));
        let mut patch = sl_show::Show::new();
        let address = Some(Address { universe: 1, channel: 1 });
        let led = Fixture { id: FixtureId(1), name: "LED".to_owned(), fixture_type: builtin::RGB, mode: 0, address, position: Position::default() };
        add(&mut show, &mut patch, vec![led], Kind::LedBar, &GroupChoice::Without).unwrap();
        show.elements[0].pos = Pos2::new(4.0, 4.0);
        show.live.set(Setting::FixturePixelMap(0), Value::Flag(true));
        show.live.set(Setting::FixtureIntensity(0), Value::Number(1.0));
        let mut sampled = Sampled::default();
        sampled.publish(std::iter::once(ReadBack::shown(show.surfaces[0].id, 1, (1, 1), &[[0, 200, 100, 255]])));
        let (mut dmx, mut frames, mut ticks) = (DmxOutput::default(), sl_engine::Frames::default(), TickLog::default());
        let mut buffers = patch_bridge::Buffers::default();
        let launched = Instant::now();
        let mut midi = crate::midi::Midi::without_devices();
        let mut pads = crate::pads::Pads::without_devices();
        let mut listen = crate::listen::Listen::without_devices();
        // Two ticks far apart, no picture in between: the window is hidden.
        for seconds in [0, 600] {
            let mut ticking = Ticking { patch: &patch, sampled: &sampled, buffers: &mut buffers, dmx: &mut dmx, frames: &mut frames, ticks: &mut ticks, midi: &mut midi, pads: &mut pads, remote: &mut crate::remote::Remote::default(), osc: &mut crate::osc::Osc::default(), listen: &mut listen, sound: &mut crate::sound::Sound::default(), timecode: &mut crate::timecode::Timecodes::default(), lasers: &mut crate::laser_output::LaserLinks::without_devices(), shared: &mut crate::shared_output::SharedOutputs::default(), frame: Some((1.5, launched)) };
            ticking.tick(&mut show, launched + Duration::from_secs(seconds), Ticker::Thread);
            let universe = frames.universe(1).unwrap();
            assert_eq!([1, 2, 3].map(|c| universe.levels.get(c).unwrap()), [0, 200, 100], "{seconds} s");
        }
    }

    /// The emergency blackout reaches the programs that show an output
    /// with softlight's windows hidden: the playback thread's ticks alone.
    #[test]
    fn a_tick_alone_blacks_out_and_ends_what_other_programs_show() {
        use crate::outputs::{Output, OutputKind};
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut output = Output::new("Face", OutputKind::Projector, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(16.0, 9.0)), (320, 180));
        (output.id, output.ndi) = (7, true);
        show.outputs.push(output);
        show.video_on = true;
        let patch = sl_show::Show::new();
        let mut shared = crate::shared_output::SharedOutputs::sending(7);
        let (mut dmx, mut frames, mut ticks) = (DmxOutput::default(), sl_engine::Frames::default(), TickLog::default());
        let (mut buffers, launched) = (patch_bridge::Buffers::default(), Instant::now());
        let (mut midi, mut pads, mut listen) = (crate::midi::Midi::without_devices(), crate::pads::Pads::without_devices(), crate::listen::Listen::without_devices());
        let mut tick = |show: &mut Show, shared: &mut crate::shared_output::SharedOutputs, ms: u64| {
            let mut ticking = Ticking { patch: &patch, sampled: &Sampled::default(), buffers: &mut buffers, dmx: &mut dmx, frames: &mut frames, ticks: &mut ticks, midi: &mut midi, pads: &mut pads, remote: &mut crate::remote::Remote::default(), osc: &mut crate::osc::Osc::default(), listen: &mut listen, sound: &mut crate::sound::Sound::default(), timecode: &mut crate::timecode::Timecodes::default(), lasers: &mut crate::laser_output::LaserLinks::without_devices(), shared, frame: Some((1.5, launched)) };
            ticking.tick(show, launched + Duration::from_millis(ms), Ticker::Thread);
        };
        tick(&mut show, &mut shared, 0);
        assert_eq!(shared.is_dark(7), Some(false));
        show.blackout = true;
        tick(&mut show, &mut shared, 20);
        assert_eq!(shared.is_dark(7), Some(true));
        show.video_on = false;
        tick(&mut show, &mut shared, 40);
        assert_eq!(shared.is_dark(7), None, "« Vidéo » off: ended");
    }

    #[test]
    fn the_show_is_not_played_before_the_window_s_first_frame() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        show.bpm = 120.0;
        let patch = sl_show::Show::new();
        let (mut dmx, mut frames, mut ticks) = (DmxOutput::default(), sl_engine::Frames::default(), TickLog::default());
        let (sampled, mut buffers) = (Sampled::default(), patch_bridge::Buffers::default());
        let mut midi = crate::midi::Midi::without_devices();
        let mut pads = crate::pads::Pads::without_devices();
        let mut listen = crate::listen::Listen::without_devices();
        let mut ticking = Ticking { patch: &patch, sampled: &sampled, buffers: &mut buffers, dmx: &mut dmx, frames: &mut frames, ticks: &mut ticks, midi: &mut midi, pads: &mut pads, remote: &mut crate::remote::Remote::default(), osc: &mut crate::osc::Osc::default(), listen: &mut listen, sound: &mut crate::sound::Sound::default(), timecode: &mut crate::timecode::Timecodes::default(), lasers: &mut crate::laser_output::LaserLinks::without_devices(), shared: &mut crate::shared_output::SharedOutputs::default(), frame: None };
        let launched = Instant::now();
        let after = |ms: u64| launched + Duration::from_millis(ms);
        // The playback thread wakes while the window is still being made:
        // no clock yet, so nothing is played and no tick is counted.
        ticking.tick(&mut show, after(20), Ticker::Thread);
        ticking.tick(&mut show, after(40), Ticker::Thread);
        assert_eq!(ticking.ticks.last(), None);
        assert!(show.now.abs() < f64::EPSILON);
        // The first frame: egui's clock, started with the program, already
        // says 1.5 s. The show's clock starts there, without a jump: half a
        // second later, at 120 BPM, one beat has gone by, not four.
        ticking.frame = Some((1.5, after(60)));
        ticking.tick(&mut show, after(60), Ticker::Window);
        ticking.tick(&mut show, after(560), Ticker::Thread);
        assert_eq!(ticking.ticks.last(), Some(after(560)));
        assert!((show.now - 2.0).abs() < 1e-9, "{}", show.now);
        assert!((show.beat_clock - 1.0).abs() < 1e-9, "{} beats", show.beat_clock);
    }
}
