use std::time::Instant;

pub(crate) struct Clock {
    pub(crate) fps: f64,
    pub(crate) duration: f64,
    pub(crate) origin: f64,
    pub(crate) elapsed: f64,
    pub(crate) last: Instant,
    pub(crate) started: bool,
    pub(crate) pulled: u64,
    pub(crate) playing: bool,
    pub(crate) rate: f64,
    pub(crate) looping: bool,
}

impl Clock {
    pub(crate) fn new(fps: f64, duration: f64) -> Self {
        Self {
            fps: if fps > 0.0 { fps } else { 25.0 },
            duration,
            origin: 0.0,
            elapsed: 0.0,
            last: Instant::now(),
            started: false,
            pulled: 0,
            playing: true,
            rate: 1.0,
            looping: true,
        }
    }

    fn end_gap(&self) -> f64 {
        (self.duration - self.origin).max(0.0)
    }

    pub(crate) fn mark_started(&mut self, now: Instant) {
        if !self.started {
            self.started = true;
            self.last = now;
            self.elapsed = 0.0;
        }
    }

    pub(crate) fn due(&mut self, now: Instant, max_catchup: u64) -> u64 {
        let dt = now.duration_since(self.last).as_secs_f64().min(0.25);
        self.last = now;
        if self.started && self.playing {
            self.elapsed += dt * self.rate;
        }
        let raw_due = if !self.looping && self.duration > 0.0 {
            let end = self.end_gap();
            if self.elapsed >= end {
                self.elapsed = end;
            }
            let last = ((end * self.fps).round() as u64).saturating_sub(1);
            ((self.elapsed * self.fps) as u64).min(last)
        } else {
            (self.elapsed * self.fps) as u64
        };

        let cap = self.pulled.saturating_add(max_catchup);
        let clamped = raw_due.min(cap);
        if raw_due > clamped && self.fps > 0.0 {
            let max_elapsed = clamped as f64 / self.fps;
            if self.elapsed > max_elapsed {
                self.elapsed = max_elapsed;
            }
        }
        clamped
    }
}