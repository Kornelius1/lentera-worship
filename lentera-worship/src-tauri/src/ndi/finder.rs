use grafton_ndi::{Finder, FinderOptions, NDI};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use tauri::Emitter;

use super::commands::NdiSource;
use super::runtime::prepare_dll_path;

const EVENT: &str = "ndi-sources-changed";

struct Shared {
    sources: Mutex<Vec<String>>,
    error: Mutex<Option<String>>,
    ready: AtomicBool,
}

static SHARED: Shared = Shared {
    sources: Mutex::new(Vec::new()),
    error: Mutex::new(None),
    ready: AtomicBool::new(false),
};
static START: Once = Once::new();

pub(super) fn start(app: tauri::AppHandle, dir: PathBuf) {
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

pub(super) fn snapshot(timeout: Duration) -> Result<Vec<NdiSource>, String> {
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