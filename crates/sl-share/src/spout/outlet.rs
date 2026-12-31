//! Softlight as a Spout sender: its name in the list, its picture on the
//! graphics card. Everything is taken back when it is dropped; a sender
//! that ended badly leaves its name, which the next one of that name takes.

use super::card::Written;
use super::named::{Counter, Lock, Memory, to_bytes, to_text};
use super::table::{ACTIVE, INFO, Info, NAME, NAMES, Name, SENDERS, list_of, names, text};
use crate::port::{Order, Outlet, Sent};

/// The picture before the first one sent.
const FIRST: (u32, u32) = (640, 360);
/// Bytes of a name: room for the endings Spout's programs add to it.
const LONGEST: usize = 230;

/// A new Spout sender named `name`.
pub fn outlet(name: &str) -> Result<Box<dyn Outlet>, String> {
    let name = to_bytes(name, LONGEST);
    if name.is_empty() {
        return Err("il faut un nom à cette sortie".to_owned());
    }
    let trouble = || "Windows refuse de partager l'image".to_owned();
    let list = Memory::new(NAMES.as_bytes(), SENDERS * NAME).ok_or_else(trouble)?;
    let listed = names(&list.read(SENDERS * NAME).ok_or_else(trouble)?);
    // A name whose memory nobody holds is what a program that ended badly
    // left.
    if listed.contains(&name) && Memory::open(&name).is_some() {
        return Err("une autre source Spout a déjà ce nom".to_owned());
    }
    let picture = Written::new(FIRST, Order::Bgrx)?;
    let sender = Sender {
        about: Memory::new(&name, INFO).ok_or_else(trouble)?,
        lock: Lock::new(&name, "_SpoutAccessMutex").ok_or_else(trouble)?,
        counter: Counter::new(&name).ok_or_else(trouble)?,
        active: Memory::new(ACTIVE.as_bytes(), NAME).ok_or_else(trouble)?,
        list,
        program: std::env::current_exe().map(|path| path.display().to_string()).unwrap_or_default(),
        picture,
        described: true,
        name,
    };
    // Its picture is described before its name is in the list: a program
    // that sees the name finds the rest.
    if !sender.describe() || !sender.join() {
        return Err(trouble());
    }
    Ok(Box::new(sender))
}

struct Sender {
    name: Name,
    /// The names of all the senders.
    list: Memory,
    /// The name receivers take when none is chosen.
    active: Memory,
    /// What this one says of its picture.
    about: Memory,
    /// Held while the picture is written.
    lock: Lock,
    counter: Counter,
    picture: Written,
    /// The others were told of the picture as it is.
    described: bool,
    /// This program's path, for those that show it.
    program: String,
}

impl Sender {
    fn describe(&self) -> bool {
        let info: Info = self.picture.info();
        self.about.change(INFO, |_| Some(info.written(&self.program).to_vec()))
    }

    /// Puts its name in the list, and makes it the active one, as every
    /// Spout sender does.
    fn join(&self) -> bool {
        let mut joined = false;
        self.list.change(SENDERS * NAME, |list| {
            let mut all = names(list);
            all.push(self.name.clone());
            let new = list_of(all, list.len());
            joined = names(&new).contains(&self.name);
            joined.then_some(new)
        });
        joined && self.active.change(NAME, |_| Some(slot(&self.name)))
    }

    fn leave(&self) {
        let mut next = None;
        self.list.change(SENDERS * NAME, |list| {
            let mut all = names(list);
            all.retain(|name| *name != self.name);
            next = all.first().cloned();
            Some(list_of(all, list.len()))
        });
        self.active.change(NAME, |active| (text(active) == self.name).then(|| slot(&next.unwrap_or_default())));
    }
}

/// A name in the room it has.
fn slot(name: &[u8]) -> Vec<u8> {
    list_of(vec![name.to_vec()], NAME)
}

impl Outlet for Sender {
    fn full_name(&self) -> String {
        to_text(&self.name)
    }

    fn watchers(&self) -> Option<usize> {
        // Spout does not tell who reads.
        None
    }

    fn send(&mut self, picture: &Sent<'_>) -> bool {
        if !picture.is_whole() {
            return false;
        }
        if !self.picture.fits(picture.size, picture.order) {
            if self.picture.resize(picture.size, picture.order).is_err() {
                return false;
            }
            self.described = false;
        }
        // Tried again with the next picture when it could not be told.
        self.described = self.described || self.describe();
        if !self.described {
            return false;
        }
        {
            let Some(_held) = self.lock.hold() else { return false };
            if !self.picture.write(picture.lines()) {
                return false;
            }
        }
        self.counter.add(1);
        true
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.leave();
    }
}
