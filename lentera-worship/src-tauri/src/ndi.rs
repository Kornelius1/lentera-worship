use serde::Serialize;
use std::path::PathBuf;

const DLL: &str = "Processing.NDI.Lib.x64.dll";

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
    std::env::current_exe().ok()?.parent().map(|d| d.to_path_buf())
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

/// Prioritas: DLL bundel dulu, lalu runtime sistem.
fn runtime_dir() -> Option<PathBuf> {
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
                Err(_) => {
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
    use super::{prepare_dll_path, runtime_dir};
    use grafton_ndi::{
        Finder, FinderOptions, FrameSync, Receiver, ReceiverBandwidth, ReceiverColorFormat,
        ReceiverOptions, ScanType, NDI,
    };
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, LazyLock, Mutex};
    use std::time::{Duration, Instant};
    use tauri::ipc::{Channel, InvokeResponseBody};

    const PREVIEW_FPS: u64 = 30;
    const LOW_BW_MAX_W: usize = 640;

    struct Sub {
        max_w: usize,
        chan: Channel<InvokeResponseBody>,
    }

    struct Hub {
        subs: Mutex<HashMap<String, Sub>>,
        closed: AtomicBool,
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

    pub fn start(
        key: String,
        name: String,
        max_w: usize,
        on_frame: Channel<InvokeResponseBody>,
    ) -> Result<(), String> {
        let dir = runtime_dir().ok_or("NDI_RUNTIME_MISSING")?;

        let low = max_w <= LOW_BW_MAX_W;
        let hkey = format!("{name}#{}", low as u8);

        let sub = Sub { max_w, chan: on_frame };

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
            });
            hubs.insert(hkey.clone(), hub.clone());
            hub
        };

        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (hk2, n2, h2) = (hkey.clone(), name.clone(), hub.clone());
        std::thread::Builder::new()
            .name("ndi-preview".into())
            .spawn(move || run(hk2, n2, low, h2, dir, tx))
            .map_err(|e| {
                hub.closed.store(true, Ordering::Release);
                HUBS.lock().unwrap().remove(&hkey);
                e.to_string()
            })?;

        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| "PREVIEW_TIMEOUT".to_string())?
    }

    fn run(
        hkey: String,
        name: String,
        low: bool,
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

        let mut found = None;
        for _ in 0..4 {
            if hub.subs.lock().unwrap().is_empty() {
                return fail("PREVIEW_CANCELLED".into());
            }
            let _ = finder.wait_for_sources(Duration::from_millis(1000));
            if let Ok(list) = finder.sources(Duration::from_millis(0)) {
                found = list.into_iter().find(|s| s.name == name);
                if found.is_some() {
                    break;
                }
            }
        }
        let Some(source) = found else {
            return fail("SOURCE_NOT_FOUND".into());
        };

        let recv_opts = ReceiverOptions::builder(source)
            .color(ReceiverColorFormat::BGRX_BGRA)
            .bandwidth(if low {
                ReceiverBandwidth::Lowest
            } else {
                ReceiverBandwidth::Highest
            })
            .build();
        let receiver = match Receiver::new(&ndi, &recv_opts) {
            Ok(r) => r,
            Err(e) => return fail(e.to_string()),
        };
        let sync = match FrameSync::new(receiver) {
            Ok(s) => s,
            Err(_) => return fail("FRAMESYNC_FAILED".into()),
        };
        let _ = tx.send(Ok(()));

        let tick = Duration::from_micros(1_000_000 / PREVIEW_FPS);
        let mut next = Instant::now();
        while !try_close(&hkey, &hub) {
            grab(&sync, |w, h, data| publish(&hub, w, h, data));

            next += tick;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
    }

    fn grab(sync: &FrameSync, f: impl FnOnce(usize, usize, &[u8])) {
        let Some(v) = sync.capture_video(ScanType::Progressive) else {
            return;
        };
        f(v.width() as usize, v.height() as usize, v.data());
    }

    fn publish(hub: &Hub, w: usize, h: usize, data: &[u8]) {
        let mut widths: Vec<usize> = {
            let subs = hub.subs.lock().unwrap();
            subs.values().map(|s| s.max_w).collect()
        };
        if widths.is_empty() {
            return;
        }
        widths.sort_unstable();
        widths.dedup();

        let mut jpgs: HashMap<usize, Vec<u8>> = HashMap::new();
        for mw in widths {
            if let Some(j) = encode(w, h, data, mw) {
                jpgs.insert(mw, j);
            }
        }

        let mut subs = hub.subs.lock().unwrap();
        subs.retain(|_, s| {
            let Some(j) = jpgs.get(&s.max_w) else { return true };
            s.chan.send(InvokeResponseBody::Raw(j.clone())).is_ok()
        });
    }

    fn encode(w: usize, h: usize, data: &[u8], max_w: usize) -> Option<Vec<u8>> {
        let stride = w * 4;
        if w == 0 || h == 0 || data.len() < stride * h {
            return None;
        }
        let ow = w.min(max_w.max(16));
        let oh = (h * ow / w).max(1);
        let quality = if ow > 1280 { 85 } else if ow > 640 { 78 } else { 70 };

        let mut out = Vec::with_capacity(ow * oh / 6);
        let mut enc = Encoder::new(&mut out, quality);
        enc.set_sampling_factor(SamplingFactor::F_2_2);

        if ow == w {
            enc.encode(&data[..stride * h], w as u16, h as u16, ColorType::Bgra)
                .ok()?;
            return Some(out);
        }

        let xr: Vec<(usize, usize)> = (0..ow)
            .map(|x| {
                let x0 = x * w / ow;
                (x0, (((x + 1) * w / ow).max(x0 + 1)).min(w))
            })
            .collect();
        let mut rgb = Vec::with_capacity(ow * oh * 3);
        for y in 0..oh {
            let y0 = y * h / oh;
            let y1 = (((y + 1) * h / oh).max(y0 + 1)).min(h);
            for &(x0, x1) in &xr {
                let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                for sy in y0..y1 {
                    let row = sy * stride;
                    for px in data[row + x0 * 4..row + x1 * 4].chunks_exact(4) {
                        b += px[0] as u32;
                        g += px[1] as u32;
                        r += px[2] as u32;
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                rgb.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
            }
        }
        enc.encode(&rgb, ow as u16, oh as u16, ColorType::Rgb).ok()?;
        Some(out)
    }
}

#[cfg(feature = "ndi")]
#[tauri::command]
pub async fn ndi_preview_start(
    window: tauri::WebviewWindow,
    name: String,
    width: Option<u32>,
    slot: Option<String>,
    on_frame: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), String> {
    let tag = slot.unwrap_or_else(|| "default".into());
    let key = format!("{}:{tag}", window.label());
    let w = width.unwrap_or(480) as usize;
    tauri::async_runtime::spawn_blocking(move || preview::start(key, name, w, on_frame))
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
    _slot: Option<String>,
    _on_frame: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> Result<(), String> {
    Err("NDI_DISABLED".into())
}

#[cfg(not(feature = "ndi"))]
#[tauri::command]
pub fn ndi_preview_stop(_window: tauri::WebviewWindow, _slot: Option<String>) {}