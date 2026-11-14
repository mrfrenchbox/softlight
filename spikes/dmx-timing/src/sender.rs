//! Fixed-rate Art-Net sender, shaped like the future output thread:
//! one pre-allocated buffer, absolute deadlines, no allocation in the loop.
//!
//! After a stall it does not send the missed frames back-to-back: it skips
//! them and re-synchronises, as the real output thread must.

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use sl_dmx::DmxFrame;
use sl_dmx::artnet::{ART_DMX_MAX_LEN, PortAddress, Sequence, write_art_dmx};

/// How the sender waits for the next frame deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitMode {
    /// Plain `thread::sleep` until the deadline.
    Sleep,
    /// Sleep until shortly before the deadline, then spin.
    SleepThenSpin,
}

/// Time left to the deadline below which `SleepThenSpin` stops sleeping.
const SPIN_MARGIN: Duration = Duration::from_millis(2);

#[derive(Debug, Clone)]
pub struct SenderConfig {
    pub target: SocketAddr,
    pub universes: u16,
    pub rate_hz: u32,
    pub duration: Duration,
    pub wait: WaitMode,
}

/// What the sender measured.
#[derive(Debug, Default)]
pub struct SenderReport {
    /// Time between the starts of consecutive frames, in microseconds.
    pub frame_intervals_us: Vec<f64>,
    /// How late each frame started compared with its deadline, in
    /// microseconds: the real jitter figure.
    pub wake_latencies_us: Vec<f64>,
    /// Time spent encoding and sending one frame of all universes, in microseconds.
    pub send_durations_us: Vec<f64>,
    pub packets_sent: u64,
    pub send_errors: u64,
    /// Frames that started more than half a period after their deadline.
    pub late_frames: u64,
    /// Frames skipped to re-synchronise after a stall.
    pub skipped_frames: u64,
}

/// Mutable state of the sending loop.
#[derive(Debug)]
struct Loop {
    deadline: Instant,
    previous_start: Option<Instant>,
    sequence: Sequence,
}

pub fn run(config: &SenderConfig) -> std::io::Result<SenderReport> {
    let socket = UdpSocket::bind(("0.0.0.0", 0))?;
    let ports = port_addresses(config.universes);
    let period = Duration::from_secs(1) / config.rate_hz.max(1);
    let mut report = report_with_capacity(config.duration, period);
    let mut buf = [0u8; ART_DMX_MAX_LEN];
    let mut frame = DmxFrame::blackout();
    let start = Instant::now();
    let mut state = Loop {
        deadline: start,
        previous_start: None,
        sequence: Sequence::FIRST,
    };

    while state.deadline.duration_since(start) < config.duration {
        wait_until(state.deadline, config.wait);
        let frame_start = Instant::now();
        record_start(&mut report, &mut state, frame_start, period);

        animate(&mut frame, state.sequence);
        for port in &ports {
            write_art_dmx(&mut buf, state.sequence, *port, &frame);
            match socket.send_to(&buf, config.target) {
                Ok(_) => report.packets_sent += 1,
                Err(_) => report.send_errors += 1,
            }
        }
        report.send_durations_us.push(micros(frame_start.elapsed()));
        state.sequence = state.sequence.next();
        advance_deadline(&mut report, &mut state, period);
    }
    Ok(report)
}

fn report_with_capacity(duration: Duration, period: Duration) -> SenderReport {
    let frames = duration.as_micros() / period.as_micros().max(1);
    let capacity = usize::try_from(frames).unwrap_or(0) + 1;
    SenderReport {
        frame_intervals_us: Vec::with_capacity(capacity),
        wake_latencies_us: Vec::with_capacity(capacity),
        send_durations_us: Vec::with_capacity(capacity),
        ..SenderReport::default()
    }
}

fn record_start(
    report: &mut SenderReport,
    state: &mut Loop,
    frame_start: Instant,
    period: Duration,
) {
    let lateness = frame_start.saturating_duration_since(state.deadline);
    report.wake_latencies_us.push(micros(lateness));
    if lateness > period / 2 {
        report.late_frames += 1;
    }
    if let Some(prev) = state.previous_start {
        report.frame_intervals_us.push(micros(frame_start - prev));
    }
    state.previous_start = Some(frame_start);
}

/// Moves to the next deadline; if it is already past, skips the missed
/// frames instead of sending them in a burst.
fn advance_deadline(report: &mut SenderReport, state: &mut Loop, period: Duration) {
    state.deadline += period;
    let now = Instant::now();
    while state.deadline + period <= now {
        state.deadline += period;
        report.skipped_frames += 1;
    }
}

fn port_addresses(universes: u16) -> Vec<PortAddress> {
    (0..universes)
        .filter_map(|u| PortAddress::new(u).ok())
        .collect()
}

/// Changes a few channels each frame so receivers see real data, like a running show.
fn animate(frame: &mut DmxFrame, sequence: Sequence) {
    for channel in [1u16, 2, 3, 256, 512] {
        // Channels are constants within 1..=512, so this cannot fail.
        let _ = frame.set(channel, sequence.value());
    }
}

fn wait_until(deadline: Instant, mode: WaitMode) {
    let now = Instant::now();
    if now >= deadline {
        return;
    }
    let remaining = deadline - now;
    match mode {
        WaitMode::Sleep => std::thread::sleep(remaining),
        WaitMode::SleepThenSpin => {
            if remaining > SPIN_MARGIN {
                std::thread::sleep(remaining - SPIN_MARGIN);
            }
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
        }
    }
}

fn micros(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn universes_map_to_consecutive_port_addresses() {
        let ports = port_addresses(3);
        let values: Vec<u16> = ports.iter().map(|p| p.value()).collect();
        assert_eq!(values, vec![0, 1, 2]);
    }

    #[test]
    fn a_stall_skips_missed_frames_instead_of_bursting() {
        let period = Duration::from_millis(20);
        let start = Instant::now() - Duration::from_millis(105);
        let mut report = SenderReport::default();
        let mut state = Loop {
            deadline: start,
            previous_start: None,
            sequence: Sequence::FIRST,
        };

        advance_deadline(&mut report, &mut state, period);

        assert_eq!(report.skipped_frames, 4);
        assert!(state.deadline + period > Instant::now());
    }

    #[test]
    fn on_time_frames_skip_nothing() {
        let period = Duration::from_millis(20);
        let mut report = SenderReport::default();
        let mut state = Loop {
            deadline: Instant::now(),
            previous_start: None,
            sequence: Sequence::FIRST,
        };
        advance_deadline(&mut report, &mut state, period);
        assert_eq!(report.skipped_frames, 0);
    }
}
