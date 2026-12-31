//! The way to a laser box, whatever its make: one thread per laser, which
//! alone talks to the box, so a slow network never holds the show.
//!
//! The show hands over its newest picture at every tick (`Link::send`); the
//! thread passes it on. **The beam is cut** when the show asks (`Order::lit`
//! off), when the show says nothing for `SILENCE` (softlight frozen), at
//! any error of the box, and when the link is dropped. After an error the
//! box is looked for again every `RETRY`, and stays dark until the show
//! asks for light with a new picture; the application, which reads `state`,
//! also turns its own switch off, for a human to turn on again.
//!
//! A box is a `Connection`: `boxes.rs` has the open ones. ShowNET will be
//! another, in a part of its own.

use std::fmt;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::guard::Zone;
use crate::trace::Point;

/// Longest silence of the show before the beam is cut.
pub const SILENCE: Duration = Duration::from_millis(300);
/// Between two tries to open a box.
const RETRY: Duration = Duration::from_secs(3);
/// Between two looks at the box while no picture comes.
const LOOK: Duration = Duration::from_millis(50);

/// What a laser is asked to draw.
#[derive(Debug, Clone, Default)]
pub struct Order {
    /// The picture, already safe (`guard`).
    pub points: Arc<Vec<Point>>,
    /// Where the beam must never be lit: checked once more at the box.
    pub zones: Arc<Vec<Zone>>,
    /// Points per second.
    pub speed: u32,
    /// Off: the beam is cut.
    pub lit: bool,
}

/// An open box. Used by its link's thread alone.
pub trait Connection {
    /// Draws this picture, again and again until the next one.
    fn show(&mut self, order: &Order) -> Result<(), String>;
    /// Beam off, now.
    fn cut(&mut self) -> Result<(), String>;
    /// Whether the box still answers.
    fn check(&mut self) -> Result<(), String>;
}

/// Opens a box at so many points per second. May take a few seconds.
pub type Open = Box<dyn FnMut(u32) -> Result<Box<dyn Connection>, String> + Send>;

/// How a box is doing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LinkState {
    /// Being looked for.
    #[default]
    Opening,
    Ready,
    /// It does not answer, and why. It is looked for again.
    Lost(String),
}

#[derive(Default)]
struct Desk {
    order: Option<Order>,
    /// When the show last sent an order.
    sent: Option<Instant>,
    /// The order was not passed on yet.
    new: bool,
    closing: bool,
    closed: bool,
    state: LinkState,
}

#[derive(Default)]
struct Shared {
    desk: Mutex<Desk>,
    rung: Condvar,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A laser box being driven. Dropping it cuts the beam and lets the box go,
/// without waiting; `close` waits for the beam to be cut.
pub struct Link(Arc<Shared>);

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Link").field(&self.state()).finish()
    }
}

impl Link {
    /// Starts looking for a box, on a thread of its own.
    pub fn start(open: Open) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let desk = Arc::clone(&shared);
        std::thread::Builder::new().name("laser".to_owned()).spawn(move || {
            /// Told whatever ends the thread, a panic of the box's library too.
            struct Closed(Arc<Shared>);
            impl Drop for Closed {
                fn drop(&mut self) {
                    let mut desk = self.0.desk();
                    if !desk.closing {
                        desk.state = LinkState::Lost("le branchement du laser s'est arrêté : relance softlight".to_owned());
                    }
                    desk.closed = true;
                    drop(desk);
                    self.0.rung.notify_all();
                }
            }
            let closed = Closed(desk);
            drive(&closed.0, open);
        })?;
        Ok(Self(shared))
    }

    /// The newest picture, or the beam off. Never waits.
    pub fn send(&self, order: Order) {
        let mut desk = self.0.desk();
        (desk.order, desk.sent, desk.new) = (Some(order), Some(Instant::now()), true);
        drop(desk);
        self.0.rung.notify_all();
    }

    #[must_use]
    pub fn state(&self) -> LinkState {
        self.0.desk().state.clone()
    }

    /// Cuts the beam and lets the box go; `false` when that was not done
    /// within `patience`.
    #[must_use]
    pub fn close(self, patience: Duration) -> bool {
        self.ask_closing();
        let desk = self.0.desk();
        self.0.rung.wait_timeout_while(desk, patience, |desk| !desk.closed).unwrap_or_else(PoisonError::into_inner).0.closed
    }

    /// Asks for the beam to be cut and the box let go, without waiting:
    /// with several boxes, all are asked before the first is waited for.
    pub fn ask_closing(&self) {
        self.0.desk().closing = true;
        self.0.rung.notify_all();
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.ask_closing();
    }
}

/// The thread: opens the box, serves it, and begins again when it is lost.
fn drive(shared: &Shared, mut open: Open) {
    loop {
        // The speed is known with the first order.
        let Some(speed) = first_speed(shared) else { return };
        let lost = match open(speed) {
            Ok(mut connection) => {
                shared.desk().state = LinkState::Ready;
                let end = serve(shared, connection.as_mut(), speed);
                // Whatever ended it; a box already gone cannot be cut.
                let _ = connection.cut();
                match end {
                    End::Closing => return,
                    End::Speed => continue,
                    End::Lost(why) => why,
                }
            }
            Err(why) => why,
        };
        let mut desk = shared.desk();
        desk.state = LinkState::Lost(lost);
        // The picture of before must not light the box when it is back.
        desk.order = desk.order.take().map(|order| Order { lit: false, ..order });
        if shared.rung.wait_timeout_while(desk, RETRY, |desk| !desk.closing).unwrap_or_else(PoisonError::into_inner).0.closing {
            return;
        }
    }
}

/// Waits for an order, for its speed; `None` when closing.
fn first_speed(shared: &Shared) -> Option<u32> {
    let desk = shared.rung.wait_while(shared.desk(), |desk| !desk.closing && desk.order.is_none()).unwrap_or_else(PoisonError::into_inner);
    if desk.closing { None } else { desk.order.as_ref().map(|o| o.speed) }
}

/// Why a box is no longer served.
enum End {
    Closing,
    /// Another speed was chosen: it is opened again.
    Speed,
    Lost(String),
}

/// Passes the orders on to an open box.
fn serve(shared: &Shared, connection: &mut dyn Connection, speed: u32) -> End {
    let mut lit = false;
    loop {
        let order = {
            let mut desk = shared.rung.wait_timeout_while(shared.desk(), LOOK, |desk| !desk.closing && !desk.new).unwrap_or_else(PoisonError::into_inner).0;
            if desk.closing {
                return End::Closing;
            }
            let silent = desk.sent.is_none_or(|sent| sent.elapsed() > SILENCE);
            let new = std::mem::take(&mut desk.new);
            desk.order.clone().filter(|o| o.lit && !silent && !o.points.is_empty()).map(|o| (o, new))
        };
        let done = match order {
            Some((order, _)) if order.speed != speed => return End::Speed,
            Some((order, new)) if new || !lit => connection.show(&order).map(|()| lit = true),
            Some(_) => connection.check(),
            None if lit => connection.cut().map(|()| lit = false),
            None => connection.check(),
        };
        if let Err(why) = done {
            return End::Lost(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a made-up box was told, and whether it still answers.
    #[derive(Default)]
    struct Told {
        calls: Vec<&'static str>,
        broken: bool,
        opened: Vec<u32>,
    }

    struct Fake(Arc<Mutex<Told>>);

    impl Fake {
        fn told(&self, what: &'static str) -> Result<(), String> {
            let mut told = self.0.lock().unwrap();
            if told.broken {
                return Err("débranché".to_owned());
            }
            if told.calls.last() != Some(&what) {
                told.calls.push(what);
            }
            Ok(())
        }
    }

    impl Connection for Fake {
        fn show(&mut self, _: &Order) -> Result<(), String> {
            self.told("allumé")
        }
        fn cut(&mut self) -> Result<(), String> {
            self.told("coupé")
        }
        fn check(&mut self) -> Result<(), String> {
            if self.0.lock().unwrap().broken { Err("débranché".to_owned()) } else { Ok(()) }
        }
    }

    fn link() -> (Link, Arc<Mutex<Told>>) {
        let told: Arc<Mutex<Told>> = Arc::default();
        let seen = Arc::clone(&told);
        let open: Open = Box::new(move |speed| {
            seen.lock().unwrap().opened.push(speed);
            if seen.lock().unwrap().broken { Err("absent".to_owned()) } else { Ok(Box::new(Fake(Arc::clone(&seen)))) }
        });
        (Link::start(open).unwrap(), told)
    }

    fn picture(lit: bool) -> Order {
        Order { points: Arc::new(vec![Point { at: [0.0, 0.0], color: [1.0; 3] }]), speed: 30_000, lit, ..Order::default() }
    }

    /// Waits for `done`, two seconds at most.
    fn wait(done: impl Fn() -> bool) -> bool {
        (0..400).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            done()
        })
    }

    #[test]
    fn the_beam_follows_the_show_and_goes_off_when_the_show_goes_silent() {
        let (link, told) = link();
        link.send(picture(true));
        assert!(wait(|| told.lock().unwrap().calls == ["allumé"]));
        assert_eq!(link.state(), LinkState::Ready);
        // Nothing more is sent, as if softlight had frozen.
        assert!(wait(|| told.lock().unwrap().calls == ["allumé", "coupé"]));
        link.send(picture(true));
        assert!(wait(|| told.lock().unwrap().calls.len() == 3));
        link.send(picture(false));
        assert!(wait(|| told.lock().unwrap().calls.last() == Some(&"coupé")));
    }

    #[test]
    fn closing_cuts_the_beam_first() {
        let (link, told) = link();
        link.send(picture(true));
        assert!(wait(|| told.lock().unwrap().calls == ["allumé"]));
        assert!(link.close(Duration::from_secs(2)));
        assert_eq!(told.lock().unwrap().calls, ["allumé", "coupé"]);
    }

    #[test]
    fn a_lost_box_is_said_and_an_empty_picture_never_lights() {
        let (link, told) = link();
        link.send(Order { points: Arc::default(), ..picture(true) });
        assert!(wait(|| link.state() == LinkState::Ready));
        assert_eq!(told.lock().unwrap().calls, [""; 0]);
        told.lock().unwrap().broken = true;
        assert!(wait(|| link.state() == LinkState::Lost("débranché".to_owned())));
    }

    #[test]
    fn another_speed_opens_the_box_again() {
        let (link, told) = link();
        link.send(picture(true));
        assert!(wait(|| told.lock().unwrap().calls == ["allumé"]));
        link.send(Order { speed: 20_000, ..picture(true) });
        assert!(wait(|| told.lock().unwrap().opened == [30_000, 20_000]));
        assert!(wait(|| told.lock().unwrap().calls == ["allumé", "coupé", "allumé"]));
    }
}
