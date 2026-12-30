use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::ipc::InvokeResponseBody;
use tauri::AppHandle;

use crate::ndi::config::{MAX_FPS, STATS_ON};

use super::encode::encode;
use super::frames::Frames;
use super::hub::{eff_fps, Hub};
use super::stats::{emit_stats, Stats};

pub(super) fn encode_loop(app: &AppHandle, hub: &Hub, frames: &Frames, label: &str) {
    let mut local: Vec<u8> = Vec::new();
    let mut stats = Stats::new();

    while let Some((w, h, dropped)) = frames.take(&mut local) {
        stats.dropped += dropped;
        if let Some((bytes, enc)) = publish(hub, w, h, &local) {
            stats.frames += 1;
            stats.bytes += bytes;
            stats.enc += enc;
            stats.dims = (w, h);
        }
        if stats.since.elapsed() >= Duration::from_secs(1) {
            if STATS_ON.load(Ordering::Relaxed) {
                emit_stats(app, hub, label, &stats);
            }
            stats = Stats::new();
        }
    }
}

fn publish(hub: &Hub, w: usize, h: usize, data: &[u8]) -> Option<(usize, Duration)> {
    let now = Instant::now();
    let src = hub.src_fps();
    let cap = MAX_FPS.load(Ordering::Relaxed);

    let mut widths: Vec<usize> = Vec::new();
    {
        let mut subs = hub.subs.lock().unwrap();
        for s in subs.values_mut() {
            let interval = Duration::from_secs_f64(1.0 / eff_fps(s.fps_req, s.max_w, src, cap));
            if now + interval / 4 >= s.next_due {
                s.pending = true;
                s.next_due = (s.next_due + interval).max(now);
                widths.push(s.max_w);
            }
        }
    }
    if widths.is_empty() {
        return None;
    }
    widths.sort_unstable();
    widths.dedup();

    let t = Instant::now();
    let mut jpgs: HashMap<usize, Vec<u8>> = HashMap::new();
    std::thread::scope(|scope| {
        let (largest, rest) = widths.split_last().expect("widths tidak kosong");
        let handles: Vec<_> = rest
            .iter()
            .map(|&mw| (mw, scope.spawn(move || encode(w, h, data, mw))))
            .collect();
        if let Some(j) = encode(w, h, data, *largest) {
            jpgs.insert(*largest, j);
        }
        for (mw, handle) in handles {
            if let Ok(Some(j)) = handle.join() {
                jpgs.insert(mw, j);
            }
        }
    });
    let enc_time = t.elapsed();

    let mut sent = 0usize;
    let mut subs = hub.subs.lock().unwrap();
    subs.retain(|_, s| {
        if !s.pending {
            return true;
        }
        s.pending = false;
        let Some(j) = jpgs.get(&s.max_w) else {
            return true;
        };
        let len = j.len();
        let ok = s.chan.send(InvokeResponseBody::Raw(j.clone())).is_ok();
        if ok {
            sent += len;
        }
        ok
    });
    Some((sent, enc_time))
}