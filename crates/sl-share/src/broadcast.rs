//! Pictures of softlight sent as a source other programs see: `Broadcast`. A
//! thread of its own hands each picture to an `Outlet` (NDI, Spout,
//! Syphon); the window's thread only puts the newest one down (`offer`) and
//! never waits. A picture that was
//! not sent yet when the next one comes is dropped: late is worth nothing.
//!
//! `black` is the emergency way: what waits is dropped and black goes out at
//! once, whatever the graphics card is doing. Black is also the last thing
//! sent when a broadcast ends: a receiver would keep the last picture.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::Way;
use crate::ndi::{self, Ndi};
use crate::port::{Order, Outlet, Sent};

/// How often who receives is counted when no picture goes out.
const COUNT: Duration = Duration::from_millis(200);
/// Between two tries when the way is missing or refuses.
const RETRY: Duration = Duration::from_secs(2);
/// How long an outlet may refuse every picture before it is opened again:
/// a graphics driver that starts again takes the shared picture with it.
const REFUSED: Duration = Duration::from_secs(1);
/// The black sent again before a source that is read closes, and the time
/// each has to leave.
const LAST_BLACKS: u8 = 3;
const LAST_STEP: Duration = Duration::from_millis(60);

/// A picture whose bytes are read on the broadcasts' threads: they may still
/// be in the graphics card's memory.
pub trait Shot: Send + Sync {
    fn size(&self) -> (u32, u32);
    /// Bytes from one line to the next.
    fn stride(&self) -> u32;
    fn order(&self) -> Order;
    /// Gives the bytes to `to`; not at all when they cannot be read.
    fn read(&self, to: &mut dyn FnMut(&[u8]));
}

/// How a broadcast is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BroadcastState {
    Starting,
    /// Seen under this name, read by that many programs; `None`: this way
    /// does not tell.
    Ready { name: String, watchers: Option<usize> },
    /// Why not, in French; tried again by itself.
    Failed(String),
}

/// What waits to be sent.
enum Next {
    Shot(Arc<dyn Shot>),
    Black((u32, u32)),
}

struct State {
    next: Option<Next>,
    state: BroadcastState,
    stop: bool,
    /// The thread is over: black went out, the source is gone.
    over: bool,
}

struct Shared {
    state: Mutex<State>,
    /// There is something to send, `stop` was set, or `over`.
    news: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What there is to send, waiting `time` for it at most; whether to end.
    fn take(&self, time: Duration) -> (Option<Next>, bool) {
        let (mut state, _) = self.news.wait_timeout_while(self.lock(), time, |s| !s.stop && s.next.is_none()).unwrap_or_else(PoisonError::into_inner);
        (state.next.take(), state.stop)
    }

    /// Waits, whatever there is to send; whether to end.
    fn rest(&self, time: Duration) -> bool {
        let (state, _) = self.news.wait_timeout_while(self.lock(), time, |s| !s.stop).unwrap_or_else(PoisonError::into_inner);
        state.stop
    }
}

/// A source, until it is dropped.
pub struct Broadcast {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Broadcast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Broadcast").field("state", &self.state()).finish_non_exhaustive()
    }
}

impl Drop for Broadcast {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.news.notify_all();
    }
}

impl Broadcast {
    /// Starts a source named `name` on this computer.
    #[must_use]
    pub fn start(way: Way, name: String) -> Self {
        Self::opened_by(move || way.outlet(&name))
    }

    /// A source of the network, with the NDI runtime `find` gives.
    #[doc(hidden)]
    #[must_use]
    pub fn start_with(name: String, find: impl Fn() -> Result<Ndi, String> + Send + 'static) -> Self {
        Self::opened_by(move || ndi::outlet(&find()?, &name))
    }

    fn opened_by(open: impl Fn() -> Result<Box<dyn Outlet>, String> + Send + 'static) -> Self {
        let state = State { next: None, state: BroadcastState::Starting, stop: false, over: false };
        let shared = Arc::new(Shared { state: Mutex::new(state), news: Condvar::new() });
        let sending = Arc::clone(&shared);
        let started = std::thread::Builder::new().name("softlight image envoyée".to_owned()).spawn(move || {
            run(&sending, open);
            sending.lock().over = true;
            sending.news.notify_all();
        });
        if let Err(e) = started {
            let mut state = shared.lock();
            (state.state, state.over) = (BroadcastState::Failed(format!("l'envoi n'a pas démarré ({e})")), true);
        }
        Self { shared }
    }

    /// Ends it, and gives what tells when it is over.
    #[must_use]
    pub fn end(self) -> Ending {
        Ending(Arc::clone(&self.shared))
    }

    #[must_use]
    pub fn state(&self) -> BroadcastState {
        self.shared.lock().state.clone()
    }

    /// Whether some program reads it, or may: no need to make pictures
    /// otherwise.
    #[must_use]
    pub fn watched(&self) -> bool {
        matches!(self.shared.lock().state, BroadcastState::Ready { watchers: None | Some(1..), .. })
    }

    /// The newest picture, sent as soon as the one before is.
    pub fn offer(&self, shot: Arc<dyn Shot>) {
        self.put(Next::Shot(shot));
    }

    /// Black, at once, instead of whatever waited.
    pub fn black(&self, size: (u32, u32)) {
        self.put(Next::Black(size));
    }

    fn put(&self, next: Next) {
        // Dropped once the lock is let go: it may give memory back to the
        // graphics card.
        let before = self.shared.lock().next.replace(next);
        self.shared.news.notify_all();
        drop(before);
    }
}

/// A broadcast that ends, black last.
pub struct Ending(Arc<Shared>);

impl std::fmt::Debug for Ending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ending")
    }
}

impl Ending {
    /// Waits for it to be over, `time` at most; whether it is.
    #[allow(clippy::must_use_candidate)] // softlight ends either way
    pub fn wait(self, time: Duration) -> bool {
        let (state, _) = self.0.news.wait_timeout_while(self.0.lock(), time, |s| !s.over).unwrap_or_else(PoisonError::into_inner);
        state.over
    }
}

/// The broadcast's thread.
fn run(shared: &Shared, open: impl Fn() -> Result<Box<dyn Outlet>, String>) {
    loop {
        match open() {
            Ok(mut outlet) => {
                if send(shared, outlet.as_mut()) {
                    return;
                }
                shared.lock().state = BroadcastState::Failed("l'envoi s'est arrêté, softlight réessaie".to_owned());
            }
            Err(why) => shared.lock().state = BroadcastState::Failed(why),
        }
        if shared.rest(RETRY) {
            return;
        }
    }
}

/// The last picture sent: the size and the order black takes after it.
type Last = ((u32, u32), Order);

/// Sends what comes, until the broadcast is dropped; `false`: the outlet
/// refuses everything, another one is needed.
fn send(shared: &Shared, sender: &mut dyn Outlet) -> bool {
    let name = sender.full_name();
    let mut last: Option<Last> = None;
    let mut black = Vec::new();
    let mut refused: Option<Instant> = None;
    loop {
        shared.lock().state = BroadcastState::Ready { name: name.clone(), watchers: sender.watchers() };
        let (next, stop) = shared.take(COUNT);
        if stop {
            break;
        }
        // `None`: nothing was given to the outlet.
        let mut taken = None;
        match next {
            Some(Next::Shot(shot)) => {
                last = Some((shot.size(), shot.order()));
                shot.read(&mut |data| {
                    taken = Some(sender.send(&Sent { size: shot.size(), stride: shot.stride(), order: shot.order(), data }));
                });
            }
            Some(Next::Black(size)) => {
                let as_before = (size, last.map_or(Order::Bgrx, |(_, order)| order));
                last = Some(as_before);
                taken = Some(send_black(sender, as_before, &mut black));
            }
            None => {}
        }
        match taken {
            Some(true) => refused = None,
            Some(false) if refused.get_or_insert_with(Instant::now).elapsed() >= REFUSED => return false,
            _ => {}
        }
    }
    if let Some(last) = last {
        send_black(sender, last, &mut black);
        // NDI hands a picture to the network after the call: closed at once,
        // the source would sometimes take its last black with it, and the
        // other program would keep the picture before.
        // Spout does not tell who reads: the same, to be sure.
        for _ in 0..LAST_BLACKS {
            if sender.watchers() == Some(0) {
                break;
            }
            std::thread::sleep(LAST_STEP);
            send_black(sender, last, &mut black);
        }
    }
    true
}

/// Black in the order of the pictures before: another one would make Spout
/// share another picture, and a program that has not opened it yet would
/// keep the last one of the first.
fn send_black(sender: &mut dyn Outlet, (size, order): Last, black: &mut Vec<u8>) -> bool {
    let Some(stride) = size.0.checked_mul(4) else { return false };
    black.resize(stride as usize * size.1 as usize, 0);
    sender.send(&Sent { size, stride, order, data: black })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a made-up outlet was given, and whether it takes it.
    #[derive(Default)]
    struct Seen {
        opened: usize,
        orders: Vec<Order>,
        broken: bool,
    }

    struct Made(Arc<Mutex<Seen>>);

    impl Outlet for Made {
        fn full_name(&self) -> String {
            "essai".to_owned()
        }
        fn watchers(&self) -> Option<usize> {
            None
        }
        fn send(&mut self, picture: &Sent<'_>) -> bool {
            let mut seen = self.0.lock().unwrap();
            seen.orders.push(picture.order);
            !seen.broken
        }
    }

    struct Blue;

    impl Shot for Blue {
        fn size(&self) -> (u32, u32) {
            (2, 1)
        }
        fn stride(&self) -> u32 {
            8
        }
        fn order(&self) -> Order {
            Order::Bgrx
        }
        fn read(&self, to: &mut dyn FnMut(&[u8])) {
            to(&[255, 0, 0, 0, 255, 0, 0, 0]);
        }
    }

    fn made() -> (Broadcast, Arc<Mutex<Seen>>) {
        let seen: Arc<Mutex<Seen>> = Arc::default();
        let inside = Arc::clone(&seen);
        let broadcast = Broadcast::opened_by(move || {
            let mut seen = inside.lock().unwrap();
            seen.opened += 1;
            seen.broken = false;
            Ok(Box::new(Made(Arc::clone(&inside))))
        });
        (broadcast, seen)
    }

    /// Waits for `done`, six seconds at most.
    fn wait(mut done: impl FnMut() -> bool) -> bool {
        (0..600).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            done()
        })
    }

    #[test]
    fn black_comes_in_the_order_of_the_pictures() {
        let (broadcast, seen) = made();
        broadcast.offer(Arc::new(Blue));
        assert!(wait(|| seen.lock().unwrap().orders.len() == 1));
        broadcast.black((2, 1));
        assert!(wait(|| seen.lock().unwrap().orders.len() == 2));
        assert!(broadcast.end().wait(Duration::from_secs(2)));
        assert_eq!(seen.lock().unwrap().orders, [Order::Bgrx; 3 + LAST_BLACKS as usize], "picture, black, last blacks");
    }

    #[test]
    fn an_outlet_that_refuses_everything_is_said_and_opened_again() {
        let (broadcast, seen) = made();
        assert!(wait(|| broadcast.watched()));
        seen.lock().unwrap().broken = true;
        assert!(wait(|| {
            broadcast.offer(Arc::new(Blue));
            matches!(broadcast.state(), BroadcastState::Failed(_))
        }));
        assert!(wait(|| broadcast.watched()));
        assert_eq!(seen.lock().unwrap().opened, 2);
    }
}
