//! Spike 5 — MIDI input with feedback to the controller.
//!
//! Usage: spike-midi                      lists MIDI inputs and outputs
//!        spike-midi in=<name> [out=<name>] [seconds=30]
//! `name` is any part of a port name, case-insensitive. Every message
//! received is printed; with `out`, pads light up while pressed and
//! fader/knob values are sent back (motor faders, LED rings).
#![allow(clippy::print_stdout)] // A command-line spike reports on stdout.

mod message;

use std::error::Error;
use std::time::Duration;

use midir::{MidiInput, MidiOutput, MidiOutputConnection};

const CLIENT_NAME: &str = "softlight spike";

#[derive(Debug, Default)]
struct Args {
    input: Option<String>,
    output: Option<String>,
    seconds: u64,
}

fn parse_args() -> Result<Args, Box<dyn Error>> {
    let mut args = Args {
        seconds: 30,
        ..Args::default()
    };
    for arg in std::env::args().skip(1) {
        let (key, value) = arg
            .split_once('=')
            .ok_or(format!("expected key=value, got {arg}"))?;
        match key {
            "in" => args.input = Some(value.to_lowercase()),
            "out" => args.output = Some(value.to_lowercase()),
            "seconds" => args.seconds = value.parse()?,
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    Ok(args)
}

fn list_ports() -> Result<(), Box<dyn Error>> {
    let input = MidiInput::new(CLIENT_NAME)?;
    let output = MidiOutput::new(CLIENT_NAME)?;
    println!("MIDI inputs:");
    for port in input.ports() {
        println!("  {}", input.port_name(&port)?);
    }
    println!("MIDI outputs:");
    for port in output.ports() {
        println!("  {}", output.port_name(&port)?);
    }
    Ok(())
}

fn open_output(filter: &str) -> Result<MidiOutputConnection, Box<dyn Error>> {
    let output = MidiOutput::new(CLIENT_NAME)?;
    let port = output
        .ports()
        .into_iter()
        .find(|p| {
            output
                .port_name(p)
                .is_ok_and(|n| n.to_lowercase().contains(filter))
        })
        .ok_or(format!("no MIDI output matches '{filter}'"))?;
    let name = output.port_name(&port)?;
    let connection = output
        .connect(&port, "softlight-out")
        .map_err(|e| e.to_string())?;
    println!("feedback to: {name}");
    Ok(connection)
}

fn listen(args: &Args, filter: &str) -> Result<(), Box<dyn Error>> {
    let mut input = MidiInput::new(CLIENT_NAME)?;
    input.ignore(midir::Ignore::TimeAndActiveSense);
    let port = input
        .ports()
        .into_iter()
        .find(|p| {
            input
                .port_name(p)
                .is_ok_and(|n| n.to_lowercase().contains(filter))
        })
        .ok_or(format!("no MIDI input matches '{filter}'"))?;
    println!("listening on: {}", input.port_name(&port)?);
    let feedback_out = args.output.as_deref().map(open_output).transpose()?;

    let _connection = input
        .connect(&port, "softlight-in", on_message, feedback_out)
        .map_err(|e| e.to_string())?;
    println!("move faders and hit pads for {} s...", args.seconds);
    std::thread::sleep(Duration::from_secs(args.seconds));
    Ok(())
}

fn on_message(timestamp_us: u64, bytes: &[u8], out: &mut Option<MidiOutputConnection>) {
    let decoded = message::decode(bytes);
    println!("{:>12} µs  {bytes:02X?}  {decoded:?}", timestamp_us);
    let reply = message::feedback(decoded);
    if let (Some(out), Some(reply)) = (out.as_mut(), reply)
        && let Err(e) = out.send(&reply)
    {
        println!("feedback failed: {e}");
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = parse_args()?;
    match args.input.clone() {
        None => list_ports(),
        Some(filter) => listen(&args, &filter),
    }
}
