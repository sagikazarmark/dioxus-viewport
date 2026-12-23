//! One stream of monotonic CPU submission timestamps per surface.
#[derive(Default)]
pub struct Pacing {
    times: std::collections::VecDeque<f64>,
    last_report: Option<f64>,
    last_gesture: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sample {
    pub frames: usize,
    pub window_ms: f64,
    pub fps: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
}

impl Pacing {
    pub fn reset(&mut self) {
        self.times.clear();
        self.last_report = None;
        self.last_gesture = false;
    }

    /// False when the display should keep its previous reading.
    pub fn submit(&mut self, now: f64, gesture: bool) -> bool {
        if !now.is_finite() {
            self.reset();
            return false;
        }
        if self.times.back().is_some_and(|&prev| {
            now <= prev || (!(gesture && self.last_gesture) && now - prev > 1000.)
        }) {
            self.reset();
        }
        if self.times.len() == 121 {
            self.times.pop_front();
        }
        self.times.push_back(now);
        self.last_gesture = gesture;
        if self.last_report.is_some_and(|t| now - t < 300.) {
            return false;
        }
        self.last_report = Some(now);
        true
    }

    pub fn sample(&self) -> Option<Sample> {
        let frames = self.times.len();
        if frames < 3 {
            return None;
        }
        let window_ms = self.times.back()? - self.times.front()?;
        let mut delta = [0.; 120];
        let n = frames - 1;
        for (i, d) in delta[..n].iter_mut().enumerate() {
            *d = self.times[i + 1] - self.times[i];
        }
        delta[..n].sort_unstable_by(f64::total_cmp);
        Some(Sample {
            frames,
            window_ms,
            fps: n as f64 * 1000. / window_ms,
            median_ms: (delta[(n - 1) / 2] + delta[n / 2]) * 0.5,
            p95_ms: delta[(95 * n).div_ceil(100) - 1],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_and_boundaries() {
        for hz in [30., 60., 120.] {
            let mut view = Pacing::default();
            for i in 0..300 {
                view.submit(i as f64 * 1000. / hz, false);
            }
            let s = view.sample().unwrap();
            assert_eq!(s.frames, 121);
            assert!((s.fps - hz).abs() < 1e-8 && (s.p95_ms - 1000. / hz).abs() < 1e-8);
            view.submit(20000., true);
            assert_eq!(view.sample(), None);
            view.submit(20010., true);
            view.submit(21500., true);
            assert!(view.sample().unwrap().fps < hz);
            view.submit(23000., false);
            assert_eq!(view.sample(), None);
            view.submit(22010., false);
            view.submit(0., false);
            assert_eq!(view.sample(), None);
        }
    }
}
