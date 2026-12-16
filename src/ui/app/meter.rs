//! Throughput of a video batch: how fast source videos are processed, and
//! the time left at that pace.
//!
//! Progress is measured in bytes of source video: encoding time grows with
//! the file's size far more than with its count, so a series of episodes of
//! similar size gives a steady rate within a minute or two.

use crate::i18n::tr;
/// Rate samples kept for the sparkline (one per [`TREND_STEP`] seconds).
const TREND_LEN: usize = 90;
const TREND_STEP: f32 = 10.0;
/// The rate is measured over this sliding window, in seconds.
const WINDOW: f32 = 120.0;
/// Below this much measured time, no estimate is given.
const WARM_UP: f32 = 15.0;

#[derive(Debug, Clone, Default)]
pub struct Meter {
    /// (seconds since the start, bytes processed), oldest first.
    samples: Vec<(f32, u64)>,
    /// Bytes per second, one value per [`TREND_STEP`].
    pub trend: Vec<f32>,
    last_trend: f32,
}

impl Meter {
    /// Records that `bytes` of source video were processed at `t` seconds.
    pub fn record(&mut self, t: f32, bytes: u64) {
        if self.samples.last().is_some_and(|&(lt, _)| t - lt < 0.5) {
            return;
        }
        self.samples.push((t, bytes));
        // Keep one sample older than the window, to measure across it.
        while self.samples.len() > 2 && self.samples[1].0 < t - WINDOW {
            self.samples.remove(0);
        }
        if t - self.last_trend >= TREND_STEP
            && let Some(rate) = self.rate()
        {
            self.trend.push(rate);
            if self.trend.len() > TREND_LEN {
                self.trend.remove(0);
            }
            self.last_trend = t;
        }
    }

    /// Bytes per second over the recent window, once warmed up.
    pub fn rate(&self) -> Option<f32> {
        let (&(t0, b0), &(t1, b1)) = (self.samples.first()?, self.samples.last()?);
        let dt = t1 - t0;
        (dt >= WARM_UP && b1 > b0).then(|| (b1 - b0) as f32 / dt)
    }

    /// Seconds left to process `remaining` bytes at the current rate.
    pub fn eta(&self, remaining: u64) -> Option<f32> {
        self.rate().map(|r| remaining as f32 / r)
    }
}

/// "1 h 05", "12 min", "moins d'une minute".
pub fn duration(secs: f32) -> String {
    let m = (secs / 60.0).round() as u64;
    match m {
        0 => tr("moins d'une minute").to_owned(),
        1..=59 => format!("{m} min"),
        _ => format!("{} h {:02}", m / 60, m % 60),
    }
}

/// Throughput as the user thinks of it: gigabytes of video per hour.
pub fn per_hour(bytes_per_sec: f32) -> String {
    format!("{}/h", crate::format::size((bytes_per_sec * 3600.0) as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_rate_gives_eta_after_warm_up() {
        let mut m = Meter::default();
        m.record(0.0, 0);
        m.record(5.0, 500);
        assert_eq!(m.rate(), None);
        for s in 1..=30 {
            m.record(s as f32 * 2.0, s * 200);
        }
        let r = m.rate().expect("rate");
        assert!((r - 100.0).abs() < 1.0, "{r}");
        assert!((m.eta(6000).expect("eta") - 60.0).abs() < 1.0);
        assert!(!m.trend.is_empty());
    }

    #[test]
    fn window_follows_a_change_of_pace() {
        let mut m = Meter::default();
        for s in 0..=300 {
            // 100 B/s for 5 minutes, then 10 B/s.
            m.record(s as f32, s * 100);
        }
        for s in 1..=300 {
            m.record(300.0 + s as f32, 30_000 + s * 10);
        }
        assert!((m.rate().expect("rate") - 10.0).abs() < 1.0);
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(20.0), "moins d'une minute");
        assert_eq!(duration(12.0 * 60.0), "12 min");
        assert_eq!(duration(3900.0), "1 h 05");
    }
}
