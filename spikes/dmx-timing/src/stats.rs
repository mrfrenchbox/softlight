//! Interval statistics, in microseconds.

/// Summary of a series of measured durations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub count: usize,
    pub mean_us: f64,
    pub p50_us: f64,
    pub p99_us: f64,
    pub max_us: f64,
}

/// Summarises samples (in microseconds). Returns `None` for an empty series.
#[must_use]
pub fn summarize(samples: &[f64]) -> Option<Summary> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    #[allow(clippy::cast_precision_loss)] // sample counts stay far below 2^52
    let mean_us = sorted.iter().sum::<f64>() / count as f64;
    Some(Summary {
        count,
        mean_us,
        p50_us: percentile(&sorted, 50),
        p99_us: percentile(&sorted, 99),
        max_us: sorted[count - 1],
    })
}

/// Nearest-rank percentile of an already sorted, non-empty slice.
fn percentile(sorted: &[f64], pct: usize) -> f64 {
    let rank = (pct * sorted.len()).div_ceil(100).max(1);
    sorted[rank - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_series_has_no_summary() {
        assert_eq!(summarize(&[]), None);
    }

    #[test]
    fn summary_of_one_to_hundred() {
        let samples: Vec<f64> = (1..=100).map(f64::from).collect();
        let s = summarize(&samples).unwrap();
        assert_eq!(s.count, 100);
        assert!((s.mean_us - 50.5).abs() < 1e-9);
        assert!((s.p50_us - 50.0).abs() < 1e-9);
        assert!((s.p99_us - 99.0).abs() < 1e-9);
        assert!((s.max_us - 100.0).abs() < 1e-9);
    }
}
