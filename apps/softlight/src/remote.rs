//! The phone remote in the application: `Remote`, owned by `DesignApp`,
//! between the web server (`sl_remote::Server`, threads of its own) and
//! the show. Off unless this computer's preferences say otherwise.
//!
//! `input` runs at the start of every tick, after the gamepads and before
//! the show is played (`tick.rs`, and `DesignApp::prepare_frame`), so
//! phones work with the window hidden. It takes what the phones asked
//! (bounded, never waits), does it as a controller would
//! (`remote/orders.rs`: held by hand over the cues, never a step of the
//! undo history), and tells the phones what plays (`remote/screen.rs`), a
//! few times a second and only while one is there.
//!
//! A phone that leaves lets go of the cues it held. A phone lent to a
//! guest has the limits of a gamepad in guest mode.
//!
//! The « Télécommande » window (`remote_window.rs`) switches it and shows
//! the address, the code and the phones; `DesignApp` keeps the switch, the
//! port (`preferences.rs`) and the paired phones (`remote/phones.rs`).

mod orders;
pub mod phones;
mod screen;
#[cfg(test)]
mod tests;

use sl_remote::{Event, LinkId, Phone, PhoneId, PhoneRow, Server};

use crate::model::Show;
use screen::Lists;

/// Orders taken in one tick at most; the rest waits for the next one.
const PER_TICK: usize = 512;
/// Time between two texts sent to the phones, in seconds.
const TELL_EVERY: f64 = 0.1;
/// Status bar lines kept while nobody reads them (window hidden).
const MAX_MESSAGES: usize = 32;

/// What the user chose for this computer (`preferences.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub on: bool,
    pub port: u16,
}

impl Default for Choice {
    fn default() -> Self {
        Self { on: false, port: sl_remote::DEFAULT_PORT }
    }
}

/// The remote's state (see the module's header).
#[derive(Debug, Default)]
pub struct Remote {
    /// The web server, while the remote is on.
    server: Option<Server>,
    /// Why it could not start, in French.
    failed: Option<String>,
    /// The lists last sent, which places in orders refer to.
    lists: Lists,
    /// The show's clock at the last text sent.
    told: Option<f64>,
    /// Cues held under a finger: whose, and which.
    held: Vec<(LinkId, usize)>,
    /// Lines for the status bar (text, whether it is an error).
    messages: Vec<(String, bool)>,
}

impl Remote {
    /// The remote as this computer's preferences want it.
    #[must_use]
    pub fn start(choice: Choice, phones: Vec<Phone>) -> Self {
        let mut remote = Self::default();
        if choice.on {
            remote.open(choice.port, phones);
        }
        remote
    }

    /// Opens the server on `port`; one already open is closed first.
    pub fn open(&mut self, port: u16, phones: Vec<Phone>) {
        self.server = None;
        match Server::start(port, phones, Some(gethostname::gethostname().to_string_lossy().into_owned())) {
            Ok(server) => (self.server, self.failed) = (Some(server), None),
            Err(why) => self.failed = Some(why),
        }
        self.told = None;
    }

    /// Closes the server; what phones held is let go.
    pub fn close(&mut self, show: &mut Show) {
        self.server = None;
        self.failed = None;
        self.let_go(show, |_| true);
    }

    /// Whether the remote is on (its port may still be opening, or taken).
    #[must_use]
    pub const fn is_on(&self) -> bool {
        self.server.is_some()
    }

    /// The port phones come to, once it is open.
    #[must_use]
    pub fn port(&self) -> Option<u16> {
        self.server.as_ref()?.port()
    }

    /// Why phones cannot come, in French.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        self.failed.clone().or_else(|| self.server.as_ref()?.error())
    }

    /// The code a new phone must type.
    #[must_use]
    pub fn code(&self) -> Option<String> {
        self.server.as_ref().map(Server::code)
    }

    /// The paired phones, while the remote is on.
    #[must_use]
    pub fn phones(&self) -> Vec<PhoneRow> {
        self.server.as_ref().map(Server::phones).unwrap_or_default()
    }

    /// Forgets a phone: its page closes, it needs the code again.
    pub fn remove(&self, id: PhoneId) {
        if let Some(server) = &self.server {
            server.remove(id);
        }
    }

    /// Lends a phone to a guest, or not.
    pub fn set_guest(&self, id: PhoneId, guest: bool) {
        if let Some(server) = &self.server {
            server.set_guest(id, guest);
        }
    }

    /// The paired phones when they changed since the last call, to save.
    #[must_use]
    pub fn take_changed(&self) -> Option<Vec<Phone>> {
        self.server.as_ref()?.take_changed()
    }

    /// Lines for the status bar since the last call.
    #[must_use]
    pub fn take_messages(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.messages)
    }

    /// Applies what the phones asked since the last tick, then tells them
    /// what plays. `now` is the show's clock at this tick, in seconds.
    pub fn input(&mut self, show: &mut Show, now: f64) {
        let mut events = Vec::new();
        if let Some(server) = &self.server {
            server.drain(PER_TICK, &mut |event| events.push(event));
        }
        self.apply(show, now, events);
        self.tell(show, now);
    }

    /// Applies `events` (what `input` drained; tests give them directly).
    fn apply(&mut self, show: &mut Show, now: f64, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        // The show may have changed since the lists were sent: an order
        // about another list than the one the finger saw is left out.
        self.lists.follow(show);
        for event in events {
            match event {
                Event::Arrived { name, .. } => self.say(format!("Téléphone connecté : {name}")),
                Event::Left { link, name } => {
                    self.let_go(show, |l| l == link);
                    self.say(format!("Téléphone parti : {name}"));
                }
                Event::Asked { link, guest, order } => {
                    let line = orders::carry_out(show, &self.lists, &mut self.held, orders::Asked { link, guest, order }, now);
                    if let Some(line) = line {
                        self.say(line.to_owned());
                    }
                }
            }
        }
    }

    /// Tells the phones what plays, when one is there and it is time.
    fn tell(&mut self, show: &Show, now: f64) {
        let Some(server) = &self.server else { return };
        let soon = self.told.is_some_and(|told| (0.0..TELL_EVERY).contains(&(now - told)));
        if soon || server.connected() == 0 {
            return;
        }
        self.told = Some(now);
        self.lists.follow(show);
        server.publish(screen::text(show, &self.lists));
    }

    /// Another show is in place: the cues held belonged to the old one.
    pub fn show_replaced(&mut self) {
        self.held.clear();
        self.told = None;
    }

    /// Stops the cues held by the lines `which` picks, unless another
    /// phone still holds them.
    fn let_go(&mut self, show: &mut Show, which: impl Fn(LinkId) -> bool) {
        let (going, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held).into_iter().partition(|(link, _)| which(*link));
        self.held = staying;
        for (_, index) in going {
            if !self.held.iter().any(|(_, other)| *other == index) {
                show.stop_cue(index);
            }
        }
    }

    fn say(&mut self, text: String) {
        if self.messages.len() >= MAX_MESSAGES {
            self.messages.remove(0);
        }
        self.messages.push((text, false));
    }
}
