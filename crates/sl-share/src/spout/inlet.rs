//! Reading a Spout sender: found in the list by its name, its picture
//! copied each time its counter says it is a new one. A sender that goes is
//! looked for again, and one that comes back with another picture (its size
//! changed, its program was started again) is followed.

use std::time::{Duration, Instant};

use super::card::Read;
use super::named::{Counter, Lock, Memory, to_text};
use super::table::{INFO, Info, NAME, NAMES, Name, SENDERS, names};
use crate::port::{Heard, Inlet, Received};

/// Between two looks at a sender's counter: a new picture is seen this late
/// at most.
const LOOK: Duration = Duration::from_millis(2);
/// Between two looks for a sender that is not there, or at whether it still
/// is.
const SEARCH: Duration = Duration::from_millis(100);
/// Between two tries at a picture that could not be opened: each one asks
/// every graphics card.
const AGAIN: Duration = Duration::from_secs(2);
/// A picture that does not change is read again this often: a still image is
/// not a source that went silent.
const STILL: Duration = Duration::from_secs(1);

/// The senders there are now, by name, in order.
pub fn sources() -> Result<Vec<String>, String> {
    // A name whose memory nobody holds belongs to a program that ended.
    Ok(listed().into_iter().filter(|name| Memory::open(name).is_some()).map(|name| to_text(&name)).collect())
}

fn listed() -> Vec<Name> {
    Memory::open(NAMES.as_bytes()).and_then(|list| list.read(SENDERS * NAME)).map(|list| names(&list)).unwrap_or_default()
}

/// What reads the Spout sender of that name.
#[allow(clippy::unnecessary_wraps)] // as the other ways
pub fn inlet(source: &str) -> Result<Box<dyn Inlet>, String> {
    Ok(Box::new(Receiver { wanted: source.to_owned(), sender: None, searched: None }))
}

struct Receiver {
    wanted: String,
    sender: Option<Sender>,
    /// When the list was last looked at.
    searched: Option<Instant>,
}

/// A sender that is there.
struct Sender {
    name: Name,
    about: Memory,
    lock: Lock,
    counter: Counter,
    /// Its picture, and what it was opened from.
    picture: Option<(Info, Read)>,
    /// Its counter when the picture was last read, and when that was.
    read: Option<(Option<i32>, Instant)>,
    /// The picture that could not be opened, why, and when.
    refused: Option<(Info, String, Instant)>,
}

impl Sender {
    fn open(name: Name) -> Option<Self> {
        Some(Self { about: Memory::open(&name)?, lock: Lock::new(&name, "_SpoutAccessMutex")?, counter: Counter::new(&name)?, name, picture: None, read: None, refused: None })
    }

    /// Its picture if it is a new one, given to `take`.
    fn look(&mut self, take: &mut dyn FnMut(&Received<'_>)) -> Heard {
        let Some(info) = self.about.read(INFO).as_deref().and_then(Info::read) else { return Heard::Nothing };
        if self.picture.as_ref().is_none_or(|(of, _)| *of != info) {
            self.picture = None;
            if let Some((_, why, _)) = self.refused.as_ref().filter(|(of, _, when)| *of == info && when.elapsed() < AGAIN) {
                return Heard::Refused(why.clone());
            }
            match Read::open(info) {
                Ok(read) => (self.picture, self.read, self.refused) = (Some((info, read)), None, None),
                Err(why) => {
                    self.refused = Some((info, why.clone(), Instant::now()));
                    return Heard::Refused(why);
                }
            }
        }
        let count = self.counter.add(0);
        let seen = self.read.is_some_and(|(at, when)| count == at && when.elapsed() < STILL);
        let Some((_, picture)) = self.picture.as_ref().filter(|_| !seen) else { return Heard::Nothing };
        {
            let Some(_held) = self.lock.hold() else { return Heard::Nothing };
            if !picture.copy() {
                return Heard::Nothing;
            }
        }
        self.read = Some((count, Instant::now()));
        match picture.give(take) {
            Ok(()) => Heard::Picture,
            Err(why) => {
                // The card may have been changed or started again.
                self.picture = None;
                Heard::Refused(why)
            }
        }
    }
}

impl Receiver {
    /// Looks at the list now and then: finds the sender wanted, and lets go
    /// of one that left. Its last picture is taken first: often a black one,
    /// sent just before it goes.
    fn follow(&mut self, take: &mut dyn FnMut(&Received<'_>)) -> Heard {
        if self.searched.is_some_and(|when| when.elapsed() < SEARCH) {
            return Heard::Nothing;
        }
        self.searched = Some(Instant::now());
        let listed = listed();
        if self.sender.as_ref().is_some_and(|sender| listed.contains(&sender.name)) {
            return Heard::Nothing;
        }
        let last = self.sender.take().map_or(Heard::Nothing, |mut gone| gone.look(take));
        self.sender = listed.into_iter().find(|name| to_text(name) == self.wanted).and_then(Sender::open);
        if last == Heard::Picture { last } else { Heard::Nothing }
    }
}

impl Inlet for Receiver {
    fn connected(&self) -> bool {
        self.sender.is_some()
    }

    fn next(&mut self, time: Duration, take: &mut dyn FnMut(&Received<'_>)) -> Heard {
        let until = Instant::now() + time;
        loop {
            if self.follow(take) == Heard::Picture {
                return Heard::Picture;
            }
            let heard = self.sender.as_mut().map_or(Heard::Nothing, |sender| sender.look(take));
            let left = until.saturating_duration_since(Instant::now());
            match heard {
                Heard::Nothing if left.is_zero() => return heard,
                Heard::Nothing => std::thread::sleep(left.min(if self.sender.is_some() { LOOK } else { SEARCH })),
                // Nothing changes in a hurry: not a try every 2 ms.
                Heard::Refused(_) => {
                    std::thread::sleep(left);
                    return heard;
                }
                _ => return heard,
            }
        }
    }
}
