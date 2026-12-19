//! `sl-mcp`'s line to softlight: opened at the first tool call, not at
//! start (Claude starts its tools before softlight is opened, or while
//! « Autoriser l'IA » is still off), and opened again when softlight was
//! closed and reopened. Each request waits for its own answer: softlight
//! always answers (a refusal when its window is busy, `ai_bridge`), or
//! closes the line.
//!
//! Used by `main.rs`, on `sl-mcp`'s only thread.

use std::io::{self, Read, Write};

use sl_mcp::door::{self, Place, Stream};
use sl_mcp::protocol::{Envelope, Lines, Outcome, Reply, Request, to_line};

/// What the AI is told when softlight cannot be reached.
const UNREACHABLE: &str = "softlight ne répond pas. Vérifie qu'il est ouvert et que « Autoriser l'IA » est coché dans son menu ☰.";

/// The line to softlight, if open.
#[derive(Debug)]
pub struct Link {
    place: Place,
    open: Option<Open>,
    /// The number of the last request.
    last_id: u64,
}

#[derive(Debug)]
struct Open {
    stream: Stream,
    lines: Lines,
}

/// How a request went on the line.
enum Failure {
    /// Nothing reached softlight: the request can be sent again.
    NotSent(io::Error),
    /// Sent, but no answer: whether it was done is unknown.
    Unanswered(io::Error),
}

impl Link {
    #[must_use]
    pub const fn new(place: Place) -> Self {
        Self { place, open: None, last_id: 0 }
    }

    /// Asks softlight; any failure is told as a refusal, in plain words.
    pub fn ask(&mut self, request: &Request) -> Outcome {
        self.last_id += 1;
        let envelope = Envelope { id: self.last_id, request: request.clone() };
        let line = match to_line(&envelope) {
            Ok(line) => line,
            Err(e) => return Outcome::Refused(format!("requête impossible à écrire : {e}")),
        };
        // A line left from a softlight closed since fails at once: it is
        // opened again, once.
        for attempt in 0..2 {
            match self.try_once(envelope.id, &line) {
                Ok(outcome) => return outcome,
                Err(Failure::NotSent(_)) if attempt == 0 => {}
                Err(Failure::NotSent(e)) => return Outcome::Refused(format!("{UNREACHABLE} ({e})")),
                Err(Failure::Unanswered(e)) => return Outcome::Refused(format!("softlight a fermé la connexion sans répondre ({e}) : vérifie dans softlight si la demande a été faite.")),
            }
        }
        Outcome::Refused(UNREACHABLE.to_owned())
    }

    fn try_once(&mut self, id: u64, line: &[u8]) -> Result<Outcome, Failure> {
        if self.open.is_none() {
            let stream = door::connect(&self.place).map_err(Failure::NotSent)?;
            self.open = Some(Open { stream, lines: Lines::default() });
        }
        let Some(open) = self.open.as_mut() else { return Err(Failure::NotSent(io::Error::other("pas de connexion"))) };
        if let Err(e) = open.stream.write_all(line).and_then(|()| open.stream.flush()) {
            self.open = None;
            return Err(Failure::NotSent(e));
        }
        let answer = read_reply(open, id);
        if answer.is_err() {
            self.open = None;
        }
        answer
    }
}

/// Reads until the reply numbered `id` (an older one, left from a request
/// that failed, is skipped).
fn read_reply(open: &mut Open, id: u64) -> Result<Outcome, Failure> {
    let mut buffer = [0_u8; 4096];
    let mut heard_nothing = true;
    loop {
        let count = match open.stream.read(&mut buffer) {
            Ok(0) if heard_nothing => return Err(Failure::NotSent(io::Error::from(io::ErrorKind::UnexpectedEof))),
            Ok(0) => return Err(Failure::Unanswered(io::Error::from(io::ErrorKind::UnexpectedEof))),
            Ok(count) => count,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Failure::Unanswered(e)),
        };
        heard_nothing = false;
        let lines = open.lines.push(&buffer[..count]).map_err(|e| Failure::Unanswered(io::Error::other(e)))?;
        for line in lines {
            match serde_json::from_str::<Reply>(&line) {
                Ok(reply) if reply.id == id => return Ok(reply.outcome),
                Ok(_) => {}
                Err(e) => return Err(Failure::Unanswered(io::Error::other(e))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn place(name: &str) -> Place {
        let base = std::env::temp_dir().join(format!("sl-mcp-link-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        Place::under(&base, &format!("-link-{name}"))
    }

    /// A pretend softlight answering `answers` requests, each with the
    /// request's type, then closing.
    fn softlight(place: &Place, answers: usize) -> std::thread::JoinHandle<()> {
        let listener = door::listen(place).unwrap();
        std::thread::spawn(move || {
            let started = Instant::now();
            let mut stream = loop {
                match door::accept(&listener) {
                    Ok(stream) => break stream,
                    Err(_) if started.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(5)),
                    Err(e) => panic!("{e}"),
                }
            };
            let mut lines = Lines::default();
            let mut buffer = [0_u8; 4096];
            let mut answered = 0;
            while answered < answers {
                let count = stream.read(&mut buffer).unwrap();
                for line in lines.push(&buffer[..count]).unwrap() {
                    let envelope: Envelope = serde_json::from_str(&line).unwrap();
                    let text = serde_json::to_value(&envelope.request).unwrap()["type"].as_str().unwrap().to_owned();
                    stream.write_all(&to_line(&Reply { id: envelope.id, outcome: Outcome::Done(text) }).unwrap()).unwrap();
                    answered += 1;
                }
            }
        })
    }

    #[test]
    fn without_softlight_the_ai_is_told_what_to_check() {
        let mut link = Link::new(place("absent"));
        let Outcome::Refused(why) = link.ask(&Request::Go) else { panic!("refused") };
        assert!(why.contains("Autoriser l'IA"), "{why}");
    }

    #[test]
    fn the_line_opens_at_the_first_request_and_carries_several() {
        let place = place("plusieurs");
        let mut link = Link::new(place.clone());
        let softlight = softlight(&place, 2);
        assert_eq!(link.ask(&Request::Go), Outcome::Done("go".to_owned()));
        assert_eq!(link.ask(&Request::Undo), Outcome::Done("undo".to_owned()));
        softlight.join().unwrap();
    }

    #[test]
    fn a_softlight_opened_again_is_found_again() {
        let place = place("relance");
        let mut link = Link::new(place.clone());
        let first = softlight(&place, 1);
        assert_eq!(link.ask(&Request::Go), Outcome::Done("go".to_owned()));
        first.join().unwrap();
        // That softlight is gone; another one opens the door.
        let second = softlight(&place, 1);
        assert_eq!(link.ask(&Request::Redo), Outcome::Done("redo".to_owned()));
        second.join().unwrap();
    }
}
