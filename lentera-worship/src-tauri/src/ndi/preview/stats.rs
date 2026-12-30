use serde::Serialize;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use super::hub::{want_state, Hub};

const STATS_EVENT: &str = "ndi-stats";

pub(super) struct Stats {
    pub(super) since: Instant,
    pub(super) frames: u32,
    pub(super) dropped: u32,
    pub(super) bytes: usize,
    pub(super) enc: Duration,
    pub(super) dims: (usize, usize),
}

impl Stats {
    pub(super) fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            dropped: 0,
            bytes: 0,
            enc: Duration::ZERO,
            dims: (0, 0),
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct StatsEvent {
    source: String,
    src_w: usize,
    src_h: usize,
    src_fps: f64,
    target_fps: f64,
    out_fps: f64,
    encode_ms: f64,
    budget_ms: f64,
    dropped: u32,
    mbit: f64,
    subs: usize,
    full_bandwidth: bool,
    level: &'static str,
    hint: &'static str,
}

fn verdict(load: f64, drop_ratio: f64) -> (&'static str, &'static str) {
    if load > 0.8 {
        ("bad", "encode_over")
    } else if drop_ratio > 0.1 {
        ("bad", "dropping")
    } else if load > 0.5 {
        ("warn", "encode_high")
    } else if drop_ratio > 0.0 {
        ("warn", "dropping")
    } else {
        ("ok", "ok")
    }
}

pub(super) fn emit_stats(app: &AppHandle, hub: &Hub, label: &str, st: &Stats) {
    if st.frames == 0 {
        return;
    }
    let secs = st.since.elapsed().as_secs_f64().max(0.001);
    let (_, target) = want_state(hub);
    let encode_ms = st.enc.as_secs_f64() * 1000.0 / st.frames as f64;
    let budget_ms = 1000.0 / target;
    let total = (st.frames + st.dropped).max(1) as f64;
    let (level, hint) = verdict(encode_ms / budget_ms, st.dropped as f64 / total);
    let subs = hub.subs.lock().unwrap().len();

    let _ = app.emit(
        STATS_EVENT,
        StatsEvent {
            source: label.to_string(),
            src_w: st.dims.0,
            src_h: st.dims.1,
            src_fps: hub.src_fps(),
            target_fps: target,
            out_fps: st.frames as f64 / secs,
            encode_ms,
            budget_ms,
            dropped: st.dropped,
            mbit: st.bytes as f64 * 8.0 / 1_000_000.0 / secs,
            subs,
            full_bandwidth: hub.high.load(Ordering::Relaxed),
            level,
            hint,
        },
    );
}