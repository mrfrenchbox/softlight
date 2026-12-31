//! Syphon: pictures shared between programs of the same Mac. It is a free
//! framework (`THIRD_PARTY.md`), built with softlight's application and put
//! inside it (`packaging/macos/fabriquer-app.sh`), loaded while softlight
//! runs (`raw`); without it, softlight says so and nothing else changes.
//!
//! A picture is a piece of memory both programs and the graphics card see
//! (an `IOSurface`), its first line the lowest one, as Syphon has it since
//! OpenGL. Who shares what is announced through the system to the main
//! thread's loop, which softlight's window runs.
//
// shortcut: as with Spout, softlight's pictures go through the processor.

mod raw;

use std::time::{Duration, Instant};

use crate::port::{Heard, Inlet, Order, Outlet, Received, Sent};
use raw::{Client, Described, Server, Syphon};

/// Between two looks at a source: a new picture is seen this late at most.
const LOOK: Duration = Duration::from_millis(2);
/// Between two looks for a source that is not there.
const SEARCH: Duration = Duration::from_millis(100);
/// A picture that does not change is read again this often: a still image is
/// not a source that went silent.
const STILL: Duration = Duration::from_secs(1);
/// How long programs have to answer the first time they are asked.
const ANSWERS: Duration = Duration::from_millis(500);

/// The sources of this Mac, by name, in order.
pub fn sources() -> Result<Vec<String>, String> {
    let syphon = Syphon::here()?;
    std::thread::sleep(ANSWERS);
    let mut names: Vec<String> = syphon.servers().iter().map(Described::name).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// A new Syphon source named `name`.
pub fn outlet(name: &str) -> Result<Box<dyn Outlet>, String> {
    let server = Server::new(&Syphon::here()?, name).ok_or("macOS refuse de partager l'image")?;
    Ok(Box::new(server))
}

impl Outlet for Server {
    fn full_name(&self) -> String {
        self.described().name()
    }

    /// Whether some program reads it: Syphon does not say how many.
    fn watchers(&self) -> Option<usize> {
        Some(usize::from(self.has_clients()))
    }

    fn send(&mut self, picture: &Sent<'_>) -> bool {
        picture.is_whole() && self.publish(picture)
    }
}

/// What reads the Syphon source of that name.
pub fn inlet(source: &str) -> Result<Box<dyn Inlet>, String> {
    Ok(Box::new(Receiver { syphon: Syphon::here()?, wanted: source.to_owned(), client: None, read: None }))
}

/// How many pictures `stages` sends.
const TIMED: u32 = 120;

/// How long each step takes for Full HD pictures, one after the other on one
/// thread, without a single pause: what Syphon and this Mac can do, whatever
/// the threads' waits add. For the trial (`share_trial`).
///
/// # Errors
/// Syphon is missing, or no picture comes through.
pub fn stages() -> Result<[Duration; 3], String> {
    let syphon = Syphon::here()?;
    let server = Server::new(&syphon, "softlight - mesure").ok_or("macOS refuse de partager l'image")?;
    let client = Client::new(&syphon, &server.described()).ok_or("la source ne se lit pas")?;
    let size = (1920, 1080);
    let data = vec![100; size.0 as usize * size.1 as usize * 4];
    let picture = Sent { size, stride: size.0 * 4, order: Order::Bgrx, data: &data };
    let mut copied = Vec::new();
    let mut steps = [Duration::ZERO; 3];
    let until = Instant::now() + Duration::from_secs(20);
    let mut done = 0;
    while done < TIMED {
        if Instant::now() > until {
            return Err(format!("{done} images seulement sont passées en 20 s"));
        }
        let start = Instant::now();
        if !server.publish(&picture) {
            return Err("une image n'est pas partie".to_owned());
        }
        let published = Instant::now();
        while !client.has_new_frame() && published.elapsed() < STILL {
            std::thread::yield_now();
        }
        let seen = Instant::now();
        let read = client.give(&mut |picture| {
            picture.copy(&mut copied);
        });
        // `None`: the source has not told the client where its picture is
        // yet.
        if let Some(read) = read {
            read?;
            let times = [published - start, seen - published, seen.elapsed()];
            for (step, time) in steps.iter_mut().zip(times) {
                *step += time / TIMED;
            }
            done += 1;
        }
    }
    Ok(steps)
}

struct Receiver {
    syphon: Syphon,
    wanted: String,
    client: Option<Client>,
    /// When the picture was last read.
    read: Option<Instant>,
}

impl Receiver {
    /// The source wanted, found again when it was lost.
    fn follow(&mut self) {
        if self.client.as_ref().is_some_and(Client::is_valid) {
            return;
        }
        self.read = None;
        self.client = self.syphon.servers().iter().find(|server| server.name() == self.wanted).and_then(|server| Client::new(&self.syphon, server));
    }

    fn look(&mut self, take: &mut dyn FnMut(&Received<'_>)) -> Heard {
        let Some(client) = &self.client else { return Heard::Nothing };
        if !client.has_new_frame() && self.read.is_some_and(|when| when.elapsed() < STILL) {
            return Heard::Nothing;
        }
        match client.give(take) {
            Some(Ok(())) => {
                self.read = Some(Instant::now());
                Heard::Picture
            }
            Some(Err(why)) => Heard::Refused(why),
            // It has not made a picture yet.
            None => Heard::Nothing,
        }
    }
}

impl Inlet for Receiver {
    fn connected(&self) -> bool {
        self.client.as_ref().is_some_and(Client::is_valid)
    }

    fn next(&mut self, time: Duration, take: &mut dyn FnMut(&Received<'_>)) -> Heard {
        let until = Instant::now() + time;
        loop {
            self.follow();
            let heard = self.look(take);
            let left = until.saturating_duration_since(Instant::now());
            match heard {
                Heard::Nothing if left.is_zero() => return heard,
                Heard::Nothing => std::thread::sleep(left.min(if self.client.is_some() { LOOK } else { SEARCH })),
                Heard::Refused(_) => {
                    std::thread::sleep(left);
                    return heard;
                }
                _ => return heard,
            }
        }
    }
}
