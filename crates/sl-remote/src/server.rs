//! The threads of the remote: one that opens the port and welcomes, one
//! per browser. A phone's thread reads its texts, checks them (`messages`)
//! and queues them; it sends the phone what softlight last published.
//! Nothing here waits for softlight, and softlight never waits for a phone:
//! the queue is bounded, a text that does not leave within `SEND_WITHIN`
//! cuts the phone.
//!
//! A phone that goes (closed, out of reach, locked: it says « still here »
//! every second) is told by `Event::Left`, so that what it held is let go.
//! Dropping the `Server` returns at once; its threads end by themselves
//! within `LOOK_EVERY`.

use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

use crate::announce::Announcement;
use crate::http::{self, Route};
use crate::messages::{self, MAX_TEXT, Order, Said};
use crate::pairing::{Desk, Phone, PhoneId, Refusal};

/// How often a thread looks at what changed besides its socket.
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// A phone that says nothing for this long is gone.
const SILENT_AFTER: Duration = Duration::from_secs(4);
/// A text that takes longer to leave cuts the phone.
const SEND_WITHIN: Duration = Duration::from_secs(1);
/// Browsers answered at once.
const MAX_SOCKETS: usize = 32;
/// Orders waiting for softlight at most: many ticks of many phones.
const QUEUE: usize = 1024;
/// Orders a phone may send each second, and at once.
const PER_SECOND: f64 = 60.0;
const AT_ONCE: f64 = 90.0;
/// How long the port is tried again when it is taken (by the remote just
/// turned off, most often).
const PORT_WITHIN: Duration = Duration::from_secs(1);

/// One line open with a phone, never used twice.
pub type LinkId = u64;

/// What happened on the phones' side.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A paired phone opened its line.
    Arrived { link: LinkId, name: String },
    /// Its line is closed: let go of what it held.
    Left { link: LinkId, name: String },
    /// It asks something. `guest`: it is lent to a guest.
    Asked { link: LinkId, guest: bool, order: Order },
}

/// A paired phone, as softlight lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneRow {
    pub id: PhoneId,
    pub name: String,
    pub guest: bool,
    /// Its page is open.
    pub connected: bool,
}

/// Where the port stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Door {
    #[default]
    Opening,
    Open(u16),
    Failed(String),
}

#[derive(Debug)]
struct Shared {
    desk: Mutex<Desk>,
    /// What phones display, and its number.
    screen: Mutex<(u64, Arc<str>)>,
    door: Mutex<Door>,
    /// The phone of each open line.
    links: Mutex<HashMap<LinkId, PhoneId>>,
    next_link: AtomicU64,
    sockets: AtomicUsize,
    dropped: AtomicU64,
    stop: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The remote, while it is on.
#[derive(Debug)]
pub struct Server {
    shared: Arc<Shared>,
    events: Receiver<Event>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Server {
    /// Starts answering on `port` for the phones paired before, announced
    /// on the local network under `name` if one is given. Returns at once:
    /// `error` says later whether the port could be opened.
    pub fn start(port: u16, phones: Vec<Phone>, name: Option<String>) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            desk: Mutex::new(Desk::new(phones)?),
            screen: Mutex::new((0, Arc::from(""))),
            door: Mutex::default(),
            links: Mutex::default(),
            next_link: AtomicU64::new(1),
            sockets: AtomicUsize::new(0),
            dropped: AtomicU64::new(0),
            stop: AtomicBool::new(false),
        });
        let (sender, events) = sync_channel(QUEUE);
        let welcoming = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("softlight télécommande".to_owned())
            .spawn(move || welcome(port, name.as_deref(), &welcoming, &sender))
            .map_err(|e| format!("télécommande impossible à démarrer ({e})"))?;
        Ok(Self { shared, events })
    }

    /// The port open, once it is.
    #[must_use]
    pub fn port(&self) -> Option<u16> {
        match *lock(&self.shared.door) {
            Door::Open(port) => Some(port),
            Door::Opening | Door::Failed(_) => None,
        }
    }

    /// Why the port could not be opened, in French.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        match &*lock(&self.shared.door) {
            Door::Failed(why) => Some(why.clone()),
            Door::Opening | Door::Open(_) => None,
        }
    }

    /// The code a new phone must type now.
    #[must_use]
    pub fn code(&self) -> String {
        lock(&self.shared.desk).code()
    }

    /// Hands over what happened since the last call, `most` at once.
    pub fn drain(&self, most: usize, each: &mut dyn FnMut(Event)) {
        for event in self.events.try_iter().take(most) {
            each(event);
        }
    }

    /// Orders lost because softlight did not take them in time.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    /// What every phone must display from now on (a JSON text the page
    /// understands).
    pub fn publish(&self, screen: String) {
        let mut shown = lock(&self.shared.screen);
        if *shown.1 != *screen {
            *shown = (shown.0 + 1, Arc::from(screen));
        }
    }

    /// The paired phones.
    #[must_use]
    pub fn phones(&self) -> Vec<PhoneRow> {
        let connected: Vec<PhoneId> = lock(&self.shared.links).values().copied().collect();
        lock(&self.shared.desk).phones().iter().map(|p| PhoneRow { id: p.id, name: p.name.clone(), guest: p.guest, connected: connected.contains(&p.id) }).collect()
    }

    /// Phones whose page is open.
    #[must_use]
    pub fn connected(&self) -> usize {
        lock(&self.shared.links).len()
    }

    /// Takes a phone's right to enter away; its line closes.
    pub fn remove(&self, id: PhoneId) {
        lock(&self.shared.desk).remove(id);
    }

    /// Lends a phone to a guest, or not.
    pub fn set_guest(&self, id: PhoneId, guest: bool) {
        lock(&self.shared.desk).set_guest(id, guest);
    }

    /// The paired phones when they changed since the last call, to save.
    #[must_use]
    pub fn take_changed(&self) -> Option<Vec<Phone>> {
        lock(&self.shared.desk).take_changed()
    }
}

/// Opens the port and gives each browser a thread, until the `Server` goes.
fn welcome(port: u16, name: Option<&str>, shared: &Arc<Shared>, events: &SyncSender<Event>) {
    let listener = match open(port, shared) {
        Ok(listener) => listener,
        Err(e) => {
            let why = if e.kind() == std::io::ErrorKind::AddrInUse { "un autre programme s'en sert".to_owned() } else { e.to_string() };
            *lock(&shared.door) = Door::Failed(format!("port {port} indisponible : {why}"));
            return;
        }
    };
    // Without it (no network yet, or refused), phones still come by address.
    let _announced = match (name, listener.local_addr()) {
        (Some(name), Ok(at)) => Announcement::new(name, at.port()).ok(),
        _ => None,
    };
    while !shared.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, from)) => {
                let full = shared.sockets.load(Ordering::Relaxed) >= MAX_SOCKETS;
                if full || !http::is_local(from.ip()) || stream.set_nonblocking(false).is_err() {
                    continue;
                }
                let (shared, events) = (Arc::clone(shared), events.clone());
                shared.sockets.fetch_add(1, Ordering::Relaxed);
                let counted = Counted(Arc::clone(&shared));
                // Refused by the system: the browser is dropped, uncounted.
                let _ = std::thread::Builder::new().name("softlight téléphone".to_owned()).spawn(move || {
                    let _counted = counted;
                    serve(stream, &shared, &events);
                });
            }
            // Nobody at the door, or one who already left.
            Err(_) => std::thread::sleep(LOOK_EVERY),
        }
    }
    // The port is free before the goodbye to the network, which may take a
    // moment: a remote turned on again wants it at once.
    drop(listener);
}

/// One socket less when it goes, however its thread ends.
struct Counted(Arc<Shared>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.sockets.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Opens the port, trying again for a moment while it is taken.
fn open(port: u16, shared: &Shared) -> std::io::Result<TcpListener> {
    let give_up = Instant::now() + PORT_WITHIN;
    loop {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(listener) => {
                listener.set_nonblocking(true)?;
                *lock(&shared.door) = Door::Open(listener.local_addr()?.port());
                return Ok(listener);
            }
            Err(e) if e.kind() != std::io::ErrorKind::AddrInUse || Instant::now() >= give_up => return Err(e),
            Err(_) => std::thread::sleep(LOOK_EVERY),
        }
    }
}

/// Answers one browser: the page, or its line to softlight.
fn serve(stream: TcpStream, shared: &Shared, events: &SyncSender<Event>) {
    let Some(head) = http::peek_head(&stream) else { return };
    match http::route(&head) {
        Route::Socket => {
            let ready = stream.set_read_timeout(Some(SILENT_AFTER)).and_then(|()| stream.set_write_timeout(Some(SEND_WITHIN))).and_then(|()| stream.set_nodelay(true));
            let config = WebSocketConfig::default().max_message_size(Some(MAX_TEXT * 2)).max_frame_size(Some(MAX_TEXT * 2));
            let (Ok(()), Ok(line)) = (ready, tungstenite::accept_with_config(stream, Some(config))) else { return };
            if line.get_ref().set_read_timeout(Some(LOOK_EVERY)).is_ok() {
                Talk { line, shared, events, link: shared.next_link.fetch_add(1, Ordering::Relaxed), entered: None, shown: 0, allowance: Allowance::new(Instant::now()) }.run();
            }
        }
        other => http::answer(stream, &head, other),
    }
}

/// Orders a phone may still send: `PER_SECOND`, saved up to `AT_ONCE`.
#[derive(Debug)]
struct Allowance {
    left: f64,
    at: Instant,
}

impl Allowance {
    const fn new(now: Instant) -> Self {
        Self { left: AT_ONCE, at: now }
    }

    /// Takes one, if there is one.
    fn take(&mut self, now: Instant) -> bool {
        let since = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = since.mul_add(PER_SECOND, self.left).min(AT_ONCE);
        self.at = now;
        if self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }
}

/// A phone that entered, as it was last told.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entered {
    id: PhoneId,
    name: String,
    guest: bool,
}

/// A line with a phone.
struct Talk<'a> {
    line: WebSocket<TcpStream>,
    shared: &'a Shared,
    events: &'a SyncSender<Event>,
    link: LinkId,
    /// Who it is, once known.
    entered: Option<Entered>,
    /// The number of the screen it was sent last.
    shown: u64,
    allowance: Allowance,
}

impl Talk<'_> {
    /// Talks until either side ends, then says the phone left.
    fn run(mut self) {
        let mut heard = Instant::now();
        while !self.shared.stop.load(Ordering::Relaxed) && heard.elapsed() < SILENT_AFTER {
            match self.line.read() {
                Ok(Message::Text(text)) => {
                    heard = Instant::now();
                    if self.hear(text.as_str()).is_err() {
                        break;
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => {}
                Err(_) => break,
            }
            if !self.still_welcome() || self.show().is_err() {
                break;
            }
        }
        lock(&self.shared.links).remove(&self.link);
        if let Some(phone) = self.entered.take() {
            // Waited for: what the phone held must be let go. (Err: softlight
            // turned the remote off, and lets go of everything itself.)
            let _ = self.events.send(Event::Left { link: self.link, name: phone.name });
        }
        let _ = self.line.close(None).and_then(|()| self.line.flush());
    }

    /// One text from the phone.
    fn hear(&mut self, text: &str) -> Result<(), tungstenite::Error> {
        let Some(said) = messages::read(text) else { return Ok(()) };
        match said {
            Said::Alive => Ok(()),
            Said::Hello(token) => {
                let known = lock(&self.shared.desk).known(&token).cloned();
                match known {
                    Some(phone) => self.enter(&phone),
                    None => self.tell(&json!({ "t": "no", "why": "unknown" })),
                }
            }
            Said::Pair { code, name } => {
                let paired = lock(&self.shared.desk).pair(&code, &name, Instant::now());
                match paired {
                    Ok(phone) => {
                        self.tell(&json!({ "t": "paired", "token": phone.token }))?;
                        self.enter(&phone)
                    }
                    Err(why) => self.tell(&json!({ "t": "no", "why": match why { Refusal::WrongCode => "code", Refusal::Locked => "later", Refusal::NoRandom => "error" } })),
                }
            }
            Said::Order(order) => {
                self.pass_on(order);
                Ok(())
            }
        }
    }

    /// Queues an order for softlight; not from a phone that is not paired,
    /// nor beyond what one may send.
    fn pass_on(&mut self, order: Order) {
        let Some(phone) = &self.entered else { return };
        let event = Event::Asked { link: self.link, guest: phone.guest, order };
        if order.lets_go() {
            let _ = self.events.send(event);
            return;
        }
        if !self.allowance.take(Instant::now()) || matches!(self.events.try_send(event), Err(TrySendError::Full(_))) {
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The phone is known: it is told so, and softlight too.
    fn enter(&mut self, phone: &Phone) -> Result<(), tungstenite::Error> {
        if self.entered.is_some() {
            return Ok(());
        }
        self.entered = Some(Entered { id: phone.id, name: phone.name.clone(), guest: phone.guest });
        lock(&self.shared.links).insert(self.link, phone.id);
        let _ = self.events.send(Event::Arrived { link: self.link, name: phone.name.clone() });
        self.tell(&json!({ "t": "welcome", "name": phone.name, "guest": phone.guest }))
    }

    /// Whether the phone may stay: not once it was removed. Lent to a
    /// guest or taken back meanwhile, it is told.
    fn still_welcome(&mut self) -> bool {
        let Some(entered) = self.entered.clone() else { return true };
        let guest = lock(&self.shared.desk).phone(entered.id).map(|p| p.guest);
        match guest {
            None => {
                let _ = self.tell(&json!({ "t": "no", "why": "unknown" }));
                false
            }
            Some(guest) if guest != entered.guest => {
                let told = self.tell(&json!({ "t": "welcome", "name": entered.name, "guest": guest }));
                self.entered = Some(Entered { guest, ..entered });
                told.is_ok()
            }
            Some(_) => true,
        }
    }

    /// Sends what softlight published since, to a phone that entered.
    fn show(&mut self) -> Result<(), tungstenite::Error> {
        if self.entered.is_none() {
            return Ok(());
        }
        let (number, screen) = lock(&self.shared.screen).clone();
        if number == self.shown {
            return Ok(());
        }
        self.shown = number;
        self.line.send(Message::text(&*screen))
    }

    fn tell(&mut self, text: &serde_json::Value) -> Result<(), tungstenite::Error> {
        self.line.send(Message::text(text.to_string()))
    }
}

#[cfg(test)]
mod tests;
