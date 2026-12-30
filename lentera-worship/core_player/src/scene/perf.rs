use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::time::{Duration, Instant};

use super::{PULLED, STARVED};

const FRAME_BUDGET_US: u64 = 16_667;
const REPORT_EVERY: Duration = Duration::from_secs(5);

#[derive(Default, Clone, Copy)]
struct Stat {
    n: u64,
    total: u64,
    max: u64,
    over: u64,
}

pub(crate) struct Perf {
    enabled: bool,
    started: Instant,
    last_report: Instant,
    stats: HashMap<&'static str, Stat>,
    counters: HashMap<&'static str, u64>,
    swap_at: Option<Instant>,
    last_pulled: u32,
    last_starved: u32,
    file: Option<File>,
}

impl Perf {
    pub(crate) fn new() -> Self {
        let now = Instant::now();
        let enabled = std::env::var_os("PERF").is_some();
        let file = if enabled {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open("perf.log")
                .ok()
        } else {
            None
        };
        Self {
            enabled,
            started: now,
            last_report: now,
            stats: HashMap::new(),
            counters: HashMap::new(),
            swap_at: None,
            last_pulled: 0,
            last_starved: 0,
            file,
        }
    }

    pub(crate) fn record(&mut self, name: &'static str, d: Duration) {
        if !self.enabled {
            return;
        }
        let us = d.as_micros() as u64;
        let s = self.stats.entry(name).or_default();
        s.n += 1;
        s.total += us;
        if us > s.max {
            s.max = us;
        }
        if name.starts_with("tick") && us > FRAME_BUDGET_US {
            s.over += 1;
        }
    }

    pub(crate) fn count(&mut self, name: &'static str) {
        if !self.enabled {
            return;
        }
        *self.counters.entry(name).or_insert(0) += 1;
    }

    pub(crate) fn begin_swap(&mut self, now: Instant) {
        if self.enabled {
            self.swap_at = Some(now);
        }
    }

    pub(crate) fn swap_pending(&self) -> bool {
        self.swap_at.is_some()
    }

    pub(crate) fn swap_done(&mut self, now: Instant) {
        if let Some(t) = self.swap_at.take() {
            self.record("swap_to_first_frame", now.duration_since(t));
        }
    }

    pub(crate) fn report(&mut self, now: Instant) {
        if !self.enabled || now.duration_since(self.last_report) < REPORT_EVERY {
            return;
        }
        self.last_report = now;

        let pulled = PULLED.load(AtomicOrdering::Relaxed);
        let starved = STARVED.load(AtomicOrdering::Relaxed);
        let d_pulled = pulled.wrapping_sub(self.last_pulled);
        let d_starved = starved.wrapping_sub(self.last_starved);
        self.last_pulled = pulled;
        self.last_starved = starved;

        let mut names: Vec<&'static str> = self.stats.keys().copied().collect();
        names.sort_unstable();

        let t = now.duration_since(self.started).as_secs();
        let mut out = String::new();
        for name in names {
            let s = self.stats[name];
            if s.n == 0 {
                continue;
            }
            let avg = s.total as f64 / s.n as f64 / 1000.0;
            let max = s.max as f64 / 1000.0;
            out.push_str(&format!(
                "t={}s,{},n={},avg_ms={:.2},max_ms={:.2},over_budget={}\n",
                t, name, s.n, avg, max, s.over
            ));
        }

        let mut cnames: Vec<&'static str> = self.counters.keys().copied().collect();
        cnames.sort_unstable();
        for name in cnames {
            out.push_str(&format!("t={}s,{},count={}\n", t, name, self.counters[name]));
        }

        out.push_str(&format!(
            "t={}s,decode,pulled={},starved={}\n",
            t, d_pulled, d_starved
        ));

        print!("{out}");
        if let Some(f) = self.file.as_mut() {
            let _ = f.write_all(out.as_bytes());
        }

        self.stats.clear();
        self.counters.clear();
    }
}