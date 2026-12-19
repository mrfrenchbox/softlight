//! `sl-mcp`: the program Claude Code or Claude Desktop starts to drive
//! softlight. It reads the AI's messages on its standard input, one JSON
//! line each (`mcp.rs`), passes each tool call to softlight through the
//! local door (`link.rs`), and writes the answers on its standard output.
//! It starts and waits even while softlight is closed: the line to
//! softlight opens at the first tool call, and again after softlight was
//! reopened. Messages for a person go to the standard error.
//!
//! One thread; it ends when the AI closes its input.

mod link;
mod mcp;
mod tools;

use std::io::{BufRead, Write};

use sl_mcp::door::Place;

fn main() {
    let place = Place::of_user();
    eprintln!("sl-mcp : porte de softlight attendue à {}", place.describe());
    let mut softlight = link::Link::new(place);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(e) => {
                eprintln!("sl-mcp : entrée illisible ({e}), arrêt");
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let Some(answer) = mcp::answer(&line, &mut softlight) else { continue };
        if writeln!(stdout, "{answer}").and_then(|()| stdout.flush()).is_err() {
            break;
        }
    }
}
