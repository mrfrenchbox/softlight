//! Rolling frame-time statistics shown in the "Mesures" panel.

use std::collections::VecDeque;
use std::time::Instant;

/// Number of recent frames kept for the averages.
const WINDOW: usize = 240;

#[derive(Debug)]
pub struct FrameStats {
    frame_ms: VecDeque<f32>,
    last_frame: Instant,
    pub frame: u64,
    pub gpu_record_ms: f32,
    pub video_decoded: u64,
    pub video_uploaded: u64,
    pub artnet_packets: u64,
}

impl FrameStats {
    #[must_use]
    pub fn new() -> Self {
        Self {
            frame_ms: VecDeque::with_capacity(WINDOW),
            last_frame: Instant::now(),
            frame: 0,
            gpu_record_ms: 0.0,
            video_decoded: 0,
            video_uploaded: 0,
            artnet_packets: 0,
        }
    }

    /// Marks the start of a new UI frame.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let ms = (now - self.last_frame).as_secs_f32() * 1000.0;
        self.last_frame = now;
        self.frame += 1;
        if self.frame_ms.len() == WINDOW {
            self.frame_ms.pop_front();
        }
        self.frame_ms.push_back(ms);
    }

    #[must_use]
    pub fn mean_ms(&self) -> f32 {
        if self.frame_ms.is_empty() {
            return 0.0;
        }
        #[allow(clippy::cast_precision_loss)] // at most WINDOW samples
        let count = self.frame_ms.len() as f32;
        self.frame_ms.iter().sum::<f32>() / count
    }

    #[must_use]
    pub fn max_ms(&self) -> f32 {
        self.frame_ms.iter().copied().fold(0.0, f32::max)
    }

    #[must_use]
    pub fn fps(&self) -> f32 {
        let mean = self.mean_ms();
        if mean > 0.0 { 1000.0 / mean } else { 0.0 }
    }
}
