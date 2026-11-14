//! Spike 1 — DMX output regularity.
//!
//! Sends full Art-Net frames for N universes at a fixed rate for a while,
//! receives them on loopback, and reports interval statistics.
//!
//! Usage: spike-dmx-timing [universes=64] [seconds=20] [rate=44] [wait=sleep|spin]
//!        [load=0] [target=127.0.0.1]
//! `load` starts that many busy threads to mimic a heavy UI and video load.
//! With a target other than 127.0.0.1, only the sending side is measured.
#![allow(clippy::print_stdout)] // A command-line spike reports on stdout.

mod receiver;
mod sender;
mod stats;

use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sl_dmx::artnet::ARTNET_PORT;

use crate::sender::{SenderConfig, WaitMode};

#[derive(Debug, Clone)]
struct Args {
    universes: u16,
    seconds: u64,
    rate_hz: u32,
    wait: WaitMode,
    load_threads: usize,
    target: IpAddr,
    high_priority: bool,
}

fn parse_args() -> Result<Args, Box<dyn Error>> {
    let mut args = Args {
        universes: 64,
        seconds: 20,
        rate_hz: 44,
        wait: WaitMode::Sleep,
        load_threads: 0,
        target: IpAddr::V4(Ipv4Addr::LOCALHOST),
        high_priority: false,
    };
    for arg in std::env::args().skip(1) {
        let (key, value) = arg
            .split_once('=')
            .ok_or(format!("expected key=value, got {arg}"))?;
        match key {
            "universes" => args.universes = value.parse()?,
            "seconds" => args.seconds = value.parse()?,
            "rate" => args.rate_hz = value.parse()?,
            "load" => args.load_threads = value.parse()?,
            "target" => args.target = value.parse()?,
            "wait" if value == "sleep" => args.wait = WaitMode::Sleep,
            "wait" if value == "spin" => args.wait = WaitMode::SleepThenSpin,
            "priority" if value == "normal" => args.high_priority = false,
            "priority" if value == "high" => args.high_priority = true,
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    Ok(args)
}

fn start_load(threads: usize, stop: &Arc<AtomicBool>) -> Vec<std::thread::JoinHandle<()>> {
    (0..threads)
        .map(|_| {
            let stop = Arc::clone(stop);
            std::thread::spawn(move || {
                let mut x: u64 = 1;
                while !stop.load(Ordering::Relaxed) {
                    x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    std::hint::black_box(x);
                }
            })
        })
        .collect()
}

fn print_summary(label: &str, samples: &[f64]) {
    match stats::summarize(samples) {
        Some(s) => println!(
            "{label:<34} n={:<7} mean={:>8.0} µs  p50={:>8.0}  p99={:>8.0}  max={:>8.0}",
            s.count, s.mean_us, s.p50_us, s.p99_us, s.max_us
        ),
        None => println!("{label:<34} no samples"),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = parse_args()?;
    let loopback = args.target.is_loopback();
    println!("{args:?}");

    let stop = Arc::new(AtomicBool::new(false));
    let receiver = if loopback {
        let socket = receiver::bind()?;
        let stop_rx = Arc::clone(&stop);
        Some(std::thread::spawn(move || receiver::run(&socket, &stop_rx)))
    } else {
        None
    };
    let load = start_load(args.load_threads, &stop);

    let config = SenderConfig {
        target: SocketAddr::new(args.target, ARTNET_PORT),
        universes: args.universes,
        rate_hz: args.rate_hz,
        duration: Duration::from_secs(args.seconds),
        wait: args.wait,
    };
    if args.high_priority {
        // The sender runs on this thread; raise it above the UI and video work.
        match thread_priority::ThreadPriority::Max.set_for_current() {
            Ok(()) => println!("output thread priority: high"),
            Err(e) => println!("could not raise output thread priority: {e:?}"),
        }
    }
    let sent = sender::run(&config)?;
    std::thread::sleep(Duration::from_millis(200));
    stop.store(true, Ordering::Relaxed);
    for handle in load {
        handle.join().map_err(|_| "load thread panicked")?;
    }

    let period_us = 1_000_000.0 / f64::from(args.rate_hz.max(1));
    println!("target period: {period_us:.0} µs");
    print_summary("sender: frame start interval", &sent.frame_intervals_us);
    print_summary("sender: lateness vs deadline", &sent.wake_latencies_us);
    print_summary(
        "sender: time to send all universes",
        &sent.send_durations_us,
    );
    println!(
        "sender: packets={} errors={} late frames={} skipped frames={}",
        sent.packets_sent, sent.send_errors, sent.late_frames, sent.skipped_frames
    );
    if let Some(handle) = receiver {
        let received = handle.join().map_err(|_| "receiver thread panicked")?;
        print_summary(
            "receiver: per-universe interval",
            &received.arrival_intervals_us,
        );
        println!(
            "receiver: packets={} malformed={} sequence gaps={} socket failed={}",
            received.packets_received,
            received.malformed,
            received.sequence_gaps,
            received.receive_failed
        );
        println!("note: receiver intervals include the receiver thread's own scheduling jitter");
    }
    Ok(())
}
