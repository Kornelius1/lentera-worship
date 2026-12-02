use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const DLL: &str = "Processing.NDI.Lib.x64.dll";

const HARD_MAX_FPS: u32 = 60;

static MAX_FPS: AtomicU32 = AtomicU32::new(0);

static STATS_ON: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
pub struct NdiSource {
    name: String,
}

#[derive(Serialize)]
pub struct NdiStatus {
    enabled: bool,   // build ini dikompilasi dengan fitur ndi
    installed: bool, // DLL NDI ditemukan (dibundel atau runtime sistem)
}

#[cfg(windows)]
fn registry_env(name: &str) -> Option<String> {
    use winreg::{enums::*, RegKey};
    let sys = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")
        .ok()
        .and_then(|k| k.get_value::<String, _>(name).ok());
    sys.or_else(|| {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Environment")
            .ok()
            .and_then(|k| k.get_value::<String, _>(name).ok())
    })
}

#[cfg(not(windows))]
fn registry_env(_: &str) -> Option<String> {
    None
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|d| d.to_path_buf())
}

/// DLL yang dibundel: harus berada di folder yang sama dengan .exe.
fn bundled_dir() -> Option<PathBuf> {
    let dir = exe_dir()?;
    dir.join(DLL).is_file().then_some(dir)
}

/// Runtime NDI terpasang di sistem (cadangan, berguna di mesin pengembangan).
fn system_dir() -> Option<PathBuf> {
    let raw = std::env::var("NDI_RUNTIME_DIR_V6")
        .ok()
        .or_else(|| registry_env("NDI_RUNTIME_DIR_V6"))?;
    let dir = PathBuf::from(raw);
    dir.join(DLL).is_file().then_some(dir)
}

pub(crate) fn runtime_dir() -> Option<PathBuf> {
    bundled_dir().or_else(system_dir)
}

/// Hanya untuk runtime sistem: tambahkan foldernya ke PATH satu kali saja.
/// DLL bundel tidak perlu ini karena folder .exe sudah masuk jalur pencarian DLL.
#[cfg(feature = "ndi")]
fn prepare_dll_path(dir: &std::path::Path) {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if exe_dir().as_deref() == Some(dir) {
            return;
        }
        let old = std::env::var("PATH").unwrap_or_default();
        unsafe { std::env::set_var("PATH", format!("{};{old}", dir.display())) };
    });
}

#[tauri::command]
pub fn ndi_status() -> NdiStatus {
    NdiStatus {
        enabled: cfg!(feature = "ndi"),
        installed: runtime_dir().is_some(),
    }
}

#[tauri::command]
pub fn ndi_set_config(max_fps: Option<u32>, stats: Option<bool>) {
    if let Some(f) = max_fps {
        let f = if f == 0 { 0 } else { f.clamp(1, HARD_MAX_FPS) };
        MAX_FPS.store(f, Ordering::Relaxed);
    }
    if let Some(s) = stats {
        STATS_ON.store(s, Ordering::Relaxed);
    }
}

/// Membuka halaman resmi NDI. URL dikunci di sini: frontend tidak bisa
/// menyuruh Rust membuka alamat sembarang. Tautan ini juga memenuhi
/// kewajiban menampilkan link ndi.video di dekat pengaturan NDI.
#[tauri::command]
pub fn ndi_open_download() -> Result<(), String> {
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "https://ndi.video/"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(feature = "ndi")]
mod worker {
    use super::{prepare_dll_path, NdiSource};
    use grafton_ndi::{Finder, FinderOptions, NDI};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, Once};
    use std::time::{Duration, Instant};
    use tauri::Emitter;

    /// Nama event yang dikirim ke frontend saat daftar sumber berubah.
    pub const EVENT: &str = "ndi-sources-changed";

    struct Shared {
        sources: Mutex<Vec<String>>,
        error: Mutex<Option<String>>,
        /// true setelah siklus discovery pertama selesai (berhasil atau gagal).
        ready: AtomicBool,
    }

    static SHARED: Shared = Shared {
        sources: Mutex::new(Vec::new()),
        error: Mutex::new(None),
        ready: AtomicBool::new(false),
    };
    static START: Once = Once::new();

    /// Jalankan thread latar satu kali saja; panggilan berikutnya tidak melakukan apa-apa.
    pub fn start(app: tauri::AppHandle, dir: PathBuf) {
        START.call_once(|| {
            std::thread::Builder::new()
                .name("ndi-finder".into())
                .spawn(move || run(app, dir))
                .expect("gagal membuat thread NDI");
        });
    }

    fn run(app: tauri::AppHandle, dir: PathBuf) {
        prepare_dll_path(&dir);

        let fail = |e: String| {
            *SHARED.error.lock().unwrap() = Some(e);
            SHARED.ready.store(true, Ordering::Release);
        };

        // `ndi` harus hidup lebih lama dari `finder` (finder meminjamnya).
        let ndi = match NDI::new() {
            Ok(n) => n,
            Err(e) => return fail(e.to_string()),
        };
        let opts = FinderOptions::builder().show_local_sources(true).build();
        let finder = match Finder::new(&ndi, &opts) {
            Ok(f) => f,
            Err(e) => return fail(e.to_string()),
        };

        let mut last: Vec<String> = Vec::new();
        loop {
            let _ = finder.wait_for_sources(Duration::from_millis(1000));

            let list = match finder.sources(Duration::from_millis(0)) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("ndi finder error: {e}");
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            };

            let mut names: Vec<String> = list.into_iter().map(|s| s.name).collect();
            names.sort();

            if names != last {
                *SHARED.sources.lock().unwrap() = names.clone();
                let _ = app.emit(EVENT, names.clone());
                last = names;
            }
            SHARED.ready.store(true, Ordering::Release);
        }
    }

    /// Tunggu siklus pertama selesai (maks. `timeout`), lalu kembalikan daftar saat ini.
    pub fn snapshot(timeout: Duration) -> Result<Vec<NdiSource>, String> {
        let start = Instant::now();
        while !SHARED.ready.load(Ordering::Acquire) && start.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(e) = SHARED.error.lock().unwrap().clone() {
            return Err(e);
        }
        let names = SHARED.sources.lock().unwrap().clone();
        Ok(names.into_iter().map(|name| NdiSource { name }).collect())
    }
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub async fn ndi_discover(app: tauri::AppHandle) -> Result<Vec<NdiSource>, String> {
    use std::time::Duration;

    let dir = runtime_dir().ok_or("NDI_RUNTIME_MISSING")?;
    worker::start(app, dir);
    tauri::async_runtime::spawn_blocking(|| worker::snapshot(Duration::from_secs(5)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub async fn ndi_discover() -> Result<Vec<NdiSource>, String> {
    Err("NDI_DISABLED".into())
}

#[cfg(feature = "ndi")]
mod preview {
    use super::{prepare_dll_path, runtime_dir, HARD_MAX_FPS, MAX_FPS, STATS_ON};
    use fast_image_resize::images::{Image, ImageRef};
    use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
    use grafton_ndi::{
        Finder, FinderOptions, FrameSync, LineStrideOrSize, Receiver, ReceiverBandwidth,
        ReceiverColorFormat, ReceiverOptions, ScanType, NDI,
    };
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
    use serde::Serialize;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Condvar, LazyLock, Mutex};
    use std::time::{Duration, Instant};
    use tauri::ipc::{Channel, InvokeResponseBody};
    use tauri::{AppHandle, Emitter};

    const LOW_BW_MAX_W: usize = 640;
    const THUMB_AUTO_FPS: f64 = 15.0;
    pub const STATS_EVENT: &str = "ndi-stats";

    thread_local! {
        static RESIZER: RefCell<Resizer> = RefCell::new(Resizer::new());
    }

    fn eff_fps(req: u32, max_w: usize, src: f64, cap: u32) -> f64 {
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

    struct Stats {
        since: Instant,
        frames: u32,
        dropped: u32,
        bytes: usize,
        enc: Duration,
        dims: (usize, usize),
    }

    impl Stats {
        fn new() -> Self {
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

    fn emit_stats(app: &AppHandle, hub: &Hub, label: &str, st: &Stats) {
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

    struct Sub {
        max_w: usize,
        fps_req: u32,
        next_due: Instant,
        pending: bool,
        chan: Channel<InvokeResponseBody>,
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

    struct Hub {
        subs: Mutex<HashMap<String, Sub>>,
        closed: AtomicBool,
        high: AtomicBool,
        src_milli: AtomicU32,
    }

    impl Hub {
        fn src_fps(&self) -> f64 {
            self.src_milli.load(Ordering::Relaxed) as f64 / 1000.0
        }
    }

    static HUBS: LazyLock<Mutex<HashMap<String, Arc<Hub>>>> = LazyLock::new(Default::default);

    pub fn stop(key: &str) {
        let hubs: Vec<Arc<Hub>> = HUBS.lock().unwrap().values().cloned().collect();
        for h in hubs {
            h.subs.lock().unwrap().remove(key);
        }
    }

    fn try_close(hkey: &str, hub: &Arc<Hub>) -> bool {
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

    fn want_state(hub: &Hub) -> (bool, f64) {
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

    pub fn start(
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
            let hub = Arc::new(Hub {
                subs: Mutex::new(HashMap::from([(key, sub)])),
                closed: AtomicBool::new(false),
                high: AtomicBool::new(false),
                src_milli: AtomicU32::new(0),
            });
            hubs.insert(hkey.clone(), hub.clone());
            hub
        };

        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (hk2, n2, h2) = (hkey.clone(), name.clone(), hub.clone());
        std::thread::Builder::new()
            .name("ndi-preview".into())
            .spawn(move || run(app, hk2, n2, h2, dir, tx))
            .map_err(|e| {
                hub.closed.store(true, Ordering::Release);
                HUBS.lock().unwrap().remove(&hkey);
                e.to_string()
            })?;

        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| "PREVIEW_TIMEOUT".to_string())?
    }

    #[derive(Default)]
    struct Slot {
        buf: Vec<u8>,
        w: usize,
        h: usize,
        fresh: bool,
        done: bool,
        dropped: u32,
    }

    #[derive(Default)]
    struct Frames {
        slot: Mutex<Slot>,
        cv: Condvar,
    }

    impl Frames {
        fn push(&self, w: usize, h: usize, stride: usize, data: &[u8]) {
            let row = w * 4;
            if w == 0 || h == 0 || stride < row || data.len() < stride * (h - 1) + row {
                return;
            }
            let mut s = self.slot.lock().unwrap();
            if s.fresh {
                s.dropped += 1;
            }
            s.buf.clear();
            if stride == row {
                s.buf.extend_from_slice(&data[..row * h]);
            } else {
                for y in 0..h {
                    s.buf.extend_from_slice(&data[y * stride..y * stride + row]);
                }
            }
            s.w = w;
            s.h = h;
            s.fresh = true;
            drop(s);
            self.cv.notify_one();
        }

        fn finish(&self) {
            self.slot.lock().unwrap().done = true;
            self.cv.notify_all();
        }

        fn take(&self, out: &mut Vec<u8>) -> Option<(usize, usize, u32)> {
            let mut s = self.slot.lock().unwrap();
            while !s.fresh && !s.done {
                s = self.cv.wait(s).unwrap();
            }
            if !s.fresh {
                return None;
            }
            std::mem::swap(out, &mut s.buf);
            s.fresh = false;
            let dropped = s.dropped;
            s.dropped = 0;
            Some((s.w, s.h, dropped))
        }
    }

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
            let mut hubs = HUBS.lock().unwrap();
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

    fn encode_loop(app: &AppHandle, hub: &Hub, frames: &Frames, label: &str) {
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

    fn encode(w: usize, h: usize, data: &[u8], max_w: usize) -> Option<Vec<u8>> {
        let stride = w * 4;
        if w == 0 || h == 0 || data.len() < stride * h {
            return None;
        }
        let ow = w.min(max_w.max(16));
        let oh = (h * ow / w).max(1);
        let quality = if ow > 1280 {
            80
        } else if ow > 640 {
            75
        } else {
            70
        };

        let mut out = Vec::with_capacity(ow * oh / 6);
        let mut enc = Encoder::new(&mut out, quality);
        enc.set_sampling_factor(SamplingFactor::F_2_2);

        if ow == w {
            enc.encode(&data[..stride * h], w as u16, h as u16, ColorType::Bgra)
                .ok()?;
            return Some(out);
        }

        let src = ImageRef::new(w as u32, h as u32, &data[..stride * h], PixelType::U8x4).ok()?;
        let mut dst = Image::new(ow as u32, oh as u32, PixelType::U8x4);
        let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
        RESIZER
            .with(|r| r.borrow_mut().resize(&src, &mut dst, &opts))
            .ok()?;

        enc.encode(dst.buffer(), ow as u16, oh as u16, ColorType::Bgra)
            .ok()?;
        Some(out)
    }
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub async fn ndi_preview_start(
    window: tauri::WebviewWindow,
    name: String,
    width: Option<u32>,
    fps: Option<u32>,
    slot: Option<String>,
    on_frame: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), String> {
    use tauri::Manager;

    let app = window.app_handle().clone();
    let tag = slot.unwrap_or_else(|| "default".into());
    let key = format!("{}:{tag}", window.label());
    let w = width.unwrap_or(480) as usize;
    let fps = fps.unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || preview::start(app, key, name, w, fps, on_frame))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub fn ndi_preview_stop(window: tauri::WebviewWindow, slot: Option<String>) {
    let tag = slot.unwrap_or_else(|| "default".into());
    let key = format!("{}:{tag}", window.label());
    preview::stop(&key);
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub async fn ndi_preview_start(
    _window: tauri::WebviewWindow,
    _name: String,
    _width: Option<u32>,
    _fps: Option<u32>,
    _slot: Option<String>,
    _on_frame: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), String> {
    Err("NDI_DISABLED".into())
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub fn ndi_preview_stop(_window: tauri::WebviewWindow, _slot: Option<String>) {}
