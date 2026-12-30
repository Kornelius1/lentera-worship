mod encode;
mod frames;
mod hub;
mod publish;
mod stats;

pub(crate) use hub::{start, stop};

use grafton_ndi::{
    Finder, FinderOptions, FrameSync, LineStrideOrSize, Receiver, ReceiverBandwidth,
    ReceiverColorFormat, ReceiverOptions, ScanType, NDI,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;

use super::runtime::prepare_dll_path;
use frames::Frames;
use hub::{try_close, want_state, Hub};
use publish::encode_loop;

fn run(
    app: AppHandle,
    hkey: String,
    name: String,
    hub: Arc<Hub>,
    dir: PathBuf,
    tx: Sender<Result<(), String>>,
) {
    let fail = |e: String| {
        hub.closed.store(true, Ordering::Release);
        let mut hubs = hub::HUBS.lock().unwrap();
        if hubs.get(&hkey).is_some_and(|h| Arc::ptr_eq(h, &hub)) {
            hubs.remove(&hkey);
        }
        let _ = tx.send(Err(e));
    };
    prepare_dll_path(&dir);

    let ndi = match NDI::new() {
        Ok(n) => n,
        Err(e) => return fail(e.to_string()),
    };
    let opts = FinderOptions::builder().show_local_sources(true).build();
    let finder = match Finder::new(&ndi, &opts) {
        Ok(f) => f,
        Err(e) => return fail(e.to_string()),
    };

    let lookup = || {
        finder
            .sources(Duration::from_millis(0))
            .ok()
            .and_then(|list| list.into_iter().find(|s| s.name == name))
    };

    let mut source = None;
    for _ in 0..4 {
        if hub.subs.lock().unwrap().is_empty() {
            return fail("PREVIEW_CANCELLED".into());
        }
        let _ = finder.wait_for_sources(Duration::from_millis(1000));
        source = lookup();
        if source.is_some() {
            break;
        }
    }
    let Some(source) = source else {
        return fail("SOURCE_NOT_FOUND".into());
    };

    let build = |src, high: bool| -> Result<FrameSync, String> {
        let recv_opts = ReceiverOptions::builder(src)
            .color(ReceiverColorFormat::BGRX_BGRA)
            .bandwidth(if high {
                ReceiverBandwidth::Highest
            } else {
                ReceiverBandwidth::Lowest
            })
            .build();
        let receiver = Receiver::new(&ndi, &recv_opts).map_err(|e| e.to_string())?;
        FrameSync::new(receiver).map_err(|_| "FRAMESYNC_FAILED".to_string())
    };

    let (mut high, _) = want_state(&hub);
    let mut sync = match build(source, high) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    hub.high.store(high, Ordering::Relaxed);
    let _ = tx.send(Ok(()));

    let frames = Frames::default();

    std::thread::scope(|scope| {
        scope.spawn(|| encode_loop(&app, &hub, &frames, &hkey));

        let mut next = Instant::now();
        let mut last_try = Instant::now();

        while !try_close(&hkey, &hub) {
            let (want_high, fps) = want_state(&hub);

            if want_high != high && last_try.elapsed() >= Duration::from_secs(2) {
                last_try = Instant::now();
                if let Some(src) = lookup() {
                    if let Ok(s) = build(src, want_high) {
                        sync = s;
                        high = want_high;
                        hub.high.store(high, Ordering::Relaxed);
                    }
                }
            }

            grab(&sync, |w, h, stride, src_fps, data| {
                if src_fps > 0.0 {
                    hub.src_milli
                        .store((src_fps * 1000.0) as u32, Ordering::Relaxed);
                }
                frames.push(w, h, stride, data);
            });

            let tick = Duration::from_secs_f64(1.0 / fps.max(1.0));
            next += tick;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
        frames.finish();
    });
}

fn grab(sync: &FrameSync, f: impl FnOnce(usize, usize, usize, f64, &[u8])) {
    let Some(v) = sync.capture_video(ScanType::Progressive) else {
        return;
    };
    let w = v.width() as usize;
    let h = v.height() as usize;
    let stride = match v.line_stride_or_size() {
        LineStrideOrSize::LineStrideBytes(s) if s > 0 => s as usize,
        _ => w * 4,
    };
    let (n, d) = (v.frame_rate_n() as f64, v.frame_rate_d() as f64);
    let fps = if n > 0.0 && d > 0.0 { n / d } else { 0.0 };
    f(w, h, stride, fps, v.data());
}