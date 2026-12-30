use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::AppHandle;

use crate::ndi::config::{HARD_MAX_FPS, MAX_FPS};
use crate::ndi::runtime_dir;

pub(super) const LOW_BW_MAX_W: usize = 640;
const THUMB_AUTO_FPS: f64 = 24.0;

pub(super) struct Sub {
    pub(super) max_w: usize,
    pub(super) fps_req: u32,
    pub(super) next_due: Instant,
    pub(super) pending: bool,
    pub(super) chan: Channel<InvokeResponseBody>,
}

impl Sub {
    fn new(max_w: usize, fps_req: u32, chan: Channel<InvokeResponseBody>) -> Self {
        Self {
            max_w,
            fps_req: fps_req.min(HARD_MAX_FPS),
            next_due: Instant::now(),
            pending: false,
            chan,
        }
    }
}

pub(super) struct Hub {
    pub(super) subs: Mutex<HashMap<String, Sub>>,
    pub(super) closed: AtomicBool,
    pub(super) high: AtomicBool,
    pub(super) src_milli: AtomicU32,
}

impl Hub {
    pub(super) fn new(key: String, sub: Sub) -> Self {
        Self {
            subs: Mutex::new(HashMap::from([(key, sub)])),
            closed: AtomicBool::new(false),
            high: AtomicBool::new(false),
            src_milli: AtomicU32::new(0),
        }
    }

    pub(super) fn src_fps(&self) -> f64 {
        self.src_milli.load(Ordering::Relaxed) as f64 / 1000.0
    }
}

pub(super) static HUBS: LazyLock<Mutex<HashMap<String, Arc<Hub>>>> =
    LazyLock::new(Default::default);

pub(super) fn eff_fps(req: u32, max_w: usize, src: f64, cap: u32) -> f64 {
    let cap = (if cap == 0 {
        HARD_MAX_FPS
    } else {
        cap.min(HARD_MAX_FPS)
    }) as f64;
    let src = if src > 0.0 { src } else { 30.0 };
    let want = if req > 0 {
        req as f64
    } else if max_w <= LOW_BW_MAX_W {
        THUMB_AUTO_FPS
    } else {
        src
    };
    want.min(src).min(cap).max(1.0)
}

pub(crate) fn stop(key: &str) {
    let hubs: Vec<Arc<Hub>> = HUBS.lock().unwrap().values().cloned().collect();
    for h in hubs {
        h.subs.lock().unwrap().remove(key);
    }
}

pub(super) fn try_close(hkey: &str, hub: &Arc<Hub>) -> bool {
    let mut hubs = HUBS.lock().unwrap();
    let subs = hub.subs.lock().unwrap();
    if subs.is_empty() {
        hub.closed.store(true, Ordering::Release);
        if hubs.get(hkey).is_some_and(|h| Arc::ptr_eq(h, hub)) {
            hubs.remove(hkey);
        }
        true
    } else {
        false
    }
}

pub(super) fn want_state(hub: &Hub) -> (bool, f64) {
    let cap = MAX_FPS.load(Ordering::Relaxed);
    let src = hub.src_fps();
    let subs = hub.subs.lock().unwrap();
    let high = subs.values().any(|s| s.max_w > LOW_BW_MAX_W);
    let fps = subs
        .values()
        .map(|s| eff_fps(s.fps_req, s.max_w, src, cap))
        .reduce(f64::max)
        .unwrap_or(30.0);
    (high, fps)
}

pub(crate) fn start(
    app: AppHandle,
    key: String,
    name: String,
    max_w: usize,
    fps_req: u32,
    on_frame: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let dir = runtime_dir().ok_or("NDI_RUNTIME_MISSING")?;
    let hkey = name.clone();
    let sub = Sub::new(max_w, fps_req, on_frame);

    let hub = {
        let mut hubs = HUBS.lock().unwrap();
        if let Some(h) = hubs.get(&hkey) {
            if !h.closed.load(Ordering::Acquire) {
                h.subs.lock().unwrap().insert(key, sub);
                return Ok(());
            }
        }
        let hub = Arc::new(Hub::new(key, sub));
        hubs.insert(hkey.clone(), hub.clone());
        hub
    };

    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let (hk2, n2, h2) = (hkey.clone(), name.clone(), hub.clone());
    std::thread::Builder::new()
        .name("ndi-preview".into())
        .spawn(move || super::run(app, hk2, n2, h2, dir, tx))
        .map_err(|e| {
            hub.closed.store(true, Ordering::Release);
            HUBS.lock().unwrap().remove(&hkey);
            e.to_string()
        })?;

    rx.recv_timeout(Duration::from_secs(10))
        .map_err(|_| "PREVIEW_TIMEOUT".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eff_fps_uses_thumb_auto_fps_for_low_bw_when_req_zero() {
        let fps = eff_fps(0, LOW_BW_MAX_W, 60.0, 0);
        assert!((fps - THUMB_AUTO_FPS).abs() < f64::EPSILON);
    }

    #[test]
    fn eff_fps_clamps_to_source_and_cap() {
        let fps = eff_fps(60, 1280, 24.0, 30);
        assert!((fps - 24.0).abs() < f64::EPSILON);

        let capped = eff_fps(50, 1280, 60.0, 20);
        assert!((capped - 20.0).abs() < f64::EPSILON);
    }

    #[test]
    fn eff_fps_enforces_minimum_one_fps() {
        let fps = eff_fps(1, 480, 30.0, 0);
        assert!((fps - 1.0).abs() < f64::EPSILON);
    }
}
