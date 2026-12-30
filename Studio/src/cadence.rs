//! Video timing independent of the UI and of encoder completion times.
use std::time::{Duration, Instant};

/// Most recent due output slot. A late encoder must not generate a burst
/// of copies to make up for missed deadlines.
pub fn deadline(due: Instant, now: Instant, step: Duration) -> Instant {
    let late = now.saturating_duration_since(due);
    if late < step {
        return due;
    }
    now - Duration::from_nanos((late.as_nanos() % step.as_nanos()) as u64)
}

/// Estimate the input period instead of assuming 30 Hz (PAL, NTSC and
/// high-rate cameras). Only correct sub-frame delivery jitter. Neither
/// missing pictures nor a real stall may be hidden by restamping the stream.
#[derive(Default)]
pub struct Clock {
    number: u64,
    raw: u64,
    output: u64,
    intervals: [u64; 9],
    count: usize,
}
impl Clock {
    pub fn pts(&mut self, number: u64, elapsed: Duration) -> u64 {
        let us = elapsed.as_micros() as u64;
        let delta = us.saturating_sub(self.raw);
        let mut next = us;
        if self.number == 0 || number != self.number + 1 || delta >= 100_000 {
            self.count = 0;
        } else {
            self.intervals[self.count % 9] = delta;
            self.count += 1;
            if self.count >= 5 {
                let mut sample = self.intervals;
                let n = self.count.min(sample.len());
                sample[..n].sort_unstable();
                let period = sample[n / 2];
                // Slow phase correction bounds long-term drift. Never move a
                // picture by more than half a period or 18 ms, whichever is less.
                if (7_000..=50_000).contains(&period) && delta < period * 2 {
                    let predicted = self.output + period;
                    let limit = (period / 2).min(18_000);
                    next = ((predicted * 7 + us) / 8).clamp(us.saturating_sub(limit), us + limit);
                }
            }
        }
        self.output = if self.number == 0 {
            next
        } else {
            next.max(self.output + 1_000)
        };
        self.raw = us;
        self.number = number;
        self.output / 1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stall_and_missing_frames_remain_visible() {
        let mut c = Clock::default();
        for n in 0..15 {
            c.pts(n + 1, Duration::from_millis(n * 33));
        }
        assert_eq!(c.pts(16, Duration::from_millis(900)), 900);
        assert_eq!(c.pts(19, Duration::from_millis(990)), 990);
    }
    #[test]
    fn jitter_is_bounded_across_input_rates() {
        for rate in [24, 25, 30, 50, 60, 90, 120] {
            let mut c = Clock::default();
            let mut last = 0;
            let mut worst = 0;
            for n in 0..600 {
                let raw = n * 1_000_000 / rate + if n % 9 == 8 { 350_000 / rate } else { 0 };
                let pts = c.pts(n + 1, Duration::from_micros(raw));
                if n > 0 {
                    assert!(pts > last);
                }
                assert!((pts * 1000).abs_diff(raw) <= 19_000);
                if n > 9 {
                    worst = worst.max((pts - last) * 1000);
                }
                last = pts;
            }
            assert!(worst < 1_000_000 / rate + 3_000, "{rate} Hz, {worst}");
        }
    }
    #[test]
    fn mosaic_does_not_accumulate_sleep_drift() {
        let origin = Instant::now();
        let step = Duration::from_nanos(33_333_333);
        let mut due = origin;
        for i in [0, 1, 2, 6, 7, 8, 9] {
            let sample = deadline(due, origin + step * i + Duration::from_millis(6), step);
            assert_eq!(sample, origin + step * i);
            due = sample + step;
        }
    }
}
