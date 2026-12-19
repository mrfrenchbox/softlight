//! softlight's side of the AI's door, on background threads that never
//! touch the show: one thread accepts the knocks (`sl_mcp::door`), one per
//! connection reads its requests and posts each as an `Order` to the
//! window's thread, which carries it out under the application's lock at
//! its next pass (`ai_bridge.rs`) and answers. So the playback thread
//! never waits for the AI: the AI's work is a few microseconds inside the
//! window's own turn, and these threads hold no lock and no part of the
//! state (which always ends on the window's thread).
//!
//! An order the window does not take in time (a file dialog holds it, a
//! drag is going on) is answered « occupé » here and dropped there,
//! never done late: the window leaves orders whose time is over
//! (`Order::expired`), and this side waits a little longer than that
//! (`GRACE`) before answering for it.
//!
//! Everything polls every `POLL`, so closing the door (« Autoriser l'IA »
//! unticked, softlight closing) ends every thread within a moment; the
//! accept thread is a `threads::Worker`, which waits for its connections.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use sl_mcp::door::{Listener, Place, Stream};
use sl_mcp::protocol::{Envelope, Lines, Outcome, Reply, Request, to_line};

use crate::threads::Worker;

/// How often the threads look whether to stop, and whether a knock or a
/// line came.
const POLL: Duration = Duration::from_millis(20);
/// How long the window has to take an order, as softlight runs.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// How much longer a connection waits than the window takes orders: the
/// window carries an order out in well under this, so an order it took
/// is always answered.
const GRACE: Duration = Duration::from_secs(1);
/// How long writing an answer may wait for the AI to read.
const WRITE_WITHIN: Duration = Duration::from_secs(2);

/// What the AI is told when the window did not take its order in time.
const BUSY: &str = "softlight est occupé (une boîte de dialogue est ouverte, ou un geste est en cours à l'écran) : réessaie dans un instant. Rien n'a été fait.";
/// What it is told when the door closes while it waits.
const CLOSED: &str = "« Autoriser l'IA » vient d'être décoché, ou softlight se ferme. Rien n'a été fait.";

/// A request posted to the window's thread, with its time limit and where
/// to answer.
#[derive(Debug)]
pub struct Order {
    pub request: Request,
    deadline: Instant,
    answer: mpsc::SyncSender<Outcome>,
}

impl Order {
    /// Whether its time is over: the window leaves it (dropping it), the
    /// connection has answered « occupé ».
    #[must_use]
    pub fn expired(&self) -> bool {
        Instant::now() > self.deadline
    }

    /// Answers the AI.
    pub fn answer(self, outcome: Outcome) {
        let _ = self.answer.try_send(outcome);
    }
}

/// The door open: its accept thread, the orders it posts, and how many
/// connections are open.
#[derive(Debug)]
pub struct Open {
    pub worker: Worker,
    pub orders: mpsc::Receiver<Order>,
    pub connected: Arc<AtomicUsize>,
}

/// Opens the door at `place`; orders must be taken within `answer_within`.
pub fn open(place: &Place, answer_within: Duration) -> io::Result<Open> {
    let listener = sl_mcp::door::listen(place)?;
    let (sender, orders) = mpsc::channel();
    let connected = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&connected);
    let worker = Worker::spawn("porte IA", move |stop| accept_all(&listener, stop, &sender, &count, answer_within))?;
    Ok(Open { worker, orders, connected })
}

/// Counts an open connection while it lives.
struct Counted(Arc<AtomicUsize>);

impl Counted {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(count))
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The accept thread: a thread per connection, until asked to stop; then
/// the connections are closed and waited for.
fn accept_all(listener: &Listener, stop: &AtomicBool, sender: &mpsc::Sender<Order>, count: &Arc<AtomicUsize>, answer_within: Duration) {
    let closing = Arc::new(AtomicBool::new(false));
    let mut connections: Vec<std::thread::JoinHandle<()>> = Vec::new();
    while !stop.load(Ordering::Acquire) {
        match sl_mcp::door::accept(listener) {
            Ok(stream) => {
                let (closing, sender, counted) = (Arc::clone(&closing), sender.clone(), Counted::new(count));
                let spawned = std::thread::Builder::new().name("connexion IA".to_owned()).spawn(move || {
                    let _counted = counted;
                    serve(stream, &closing, &sender, answer_within);
                });
                // A thread refused by the system: that connection closes,
                // the AI is told softlight does not answer.
                if let Ok(handle) = spawned {
                    connections.push(handle);
                }
            }
            // Nobody knocking, or a knock that failed (the AI left at
            // once): the next look is in a moment.
            Err(_) => std::thread::sleep(POLL),
        }
        connections.retain(|c| !c.is_finished());
    }
    closing.store(true, Ordering::Release);
    for connection in connections {
        let _ = connection.join();
    }
}

/// One connection: reads its lines, answers each, until the AI leaves or
/// the door closes.
fn serve(mut stream: Stream, closing: &AtomicBool, sender: &mpsc::Sender<Order>, answer_within: Duration) {
    if sl_mcp::door::set_nonblocking(&stream, true).is_err() {
        return;
    }
    let mut lines = Lines::default();
    let mut buffer = [0_u8; 4096];
    while !closing.load(Ordering::Acquire) {
        let count = match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => count,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(POLL);
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        let replies = match lines.push(&buffer[..count]) {
            Ok(new) => new.iter().map(|line| reply_to(line, closing, sender, answer_within)).collect(),
            Err(why) => vec![Reply { id: 0, outcome: Outcome::Refused(why) }],
        };
        for reply in replies {
            let Ok(line) = to_line(&reply) else { return };
            if write_patiently(&mut stream, &line).is_err() {
                return;
            }
        }
    }
}

/// The answer to one line: its order posted to the window and waited for.
fn reply_to(line: &str, closing: &AtomicBool, sender: &mpsc::Sender<Order>, answer_within: Duration) -> Reply {
    let envelope: Envelope = match serde_json::from_str(line) {
        Ok(envelope) => envelope,
        Err(e) => return Reply { id: 0, outcome: Outcome::Refused(format!("message illisible : {e}")) },
    };
    let (answer, answered) = mpsc::sync_channel(1);
    let deadline = Instant::now() + answer_within;
    if sender.send(Order { request: envelope.request, deadline, answer }).is_err() {
        return Reply { id: envelope.id, outcome: Outcome::Refused(CLOSED.to_owned()) };
    }
    let outcome = loop {
        match answered.recv_timeout(POLL) {
            Ok(outcome) => break outcome,
            Err(mpsc::RecvTimeoutError::Timeout) if closing.load(Ordering::Acquire) => break Outcome::Refused(CLOSED.to_owned()),
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline + GRACE => {}
            // Left by the window (too late), or its time is over.
            Err(_) => break Outcome::Refused(BUSY.to_owned()),
        }
    };
    Reply { id: envelope.id, outcome }
}

/// Writes all of `line` on a stream that does not wait, waiting a little
/// when the AI has not read yet.
fn write_patiently(stream: &mut Stream, mut line: &[u8]) -> io::Result<()> {
    let started = Instant::now();
    while !line.is_empty() {
        match stream.write(line) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(written) => line = &line[written..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && started.elapsed() < WRITE_WITHIN => std::thread::sleep(Duration::from_millis(2)),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    stream.flush()
}
