use std::time::{Duration, Instant};

pub struct Stats {
    last_report: Instant,
    last_present: Option<Instant>,
    presents: u32,
    video_frames: u32,
    drops: u32,
    starved: u32,
    intervals: u32,
    sum_ms: f64,
    worst_ms: f64,
}

impl Stats {
    pub fn new() -> Self {
        Self {
            last_report: Instant::now(),
            last_present: None,
            presents: 0,
            video_frames: 0,
            drops: 0,
            starved: 0,
            intervals: 0,
            sum_ms: 0.0,
            worst_ms: 0.0,
        }
    }

    pub fn present(&mut self) {
        let now = Instant::now();
        if let Some(prev) = self.last_present {
            let ms = now.duration_since(prev).as_secs_f64() * 1000.0;
            self.sum_ms += ms;
            self.intervals += 1;
            if ms > self.worst_ms {
                self.worst_ms = ms;
            }
        }
        self.last_present = Some(now);
        self.presents += 1;
    }

    pub fn video(&mut self) {
        self.video_frames += 1;
    }

    pub fn dropped(&mut self) {
        self.drops += 1;
    }

    pub fn starved(&mut self) {
        self.starved += 1;
    }

    pub fn report(&mut self) -> Option<(String, u32)> {
        let elapsed = self.last_report.elapsed();
        if elapsed < Duration::from_secs(1) {
            return None;
        }
        let secs = elapsed.as_secs_f64();
        let avg = if self.intervals > 0 {
            self.sum_ms / self.intervals as f64
        } else {
            0.0
        };
        let starved = self.starved;
        let line = format!(
            "tampil {:.1}/dtk | video {:.1}/dtk | rata-rata {:.2} ms | terburuk {:.2} ms | drop {} | kosong {}",
            self.presents as f64 / secs,
            self.video_frames as f64 / secs,
            avg,
            self.worst_ms,
            self.drops,
            starved
        );
        *self = Self {
            last_report: Instant::now(),
            last_present: self.last_present,
            ..Self::new()
        };
        Some((line, starved))
    }
}