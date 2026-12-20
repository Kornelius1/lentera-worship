use std::path::PathBuf;
use std::sync::atomic::AtomicU32;

pub static FPS: AtomicU32 = AtomicU32::new(30);

const DLL: &str = "Processing.NDI.Lib.x64.dll";

pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

pub fn runtime_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LENTERA_NDI_DIR")?);
    dir.join(DLL).is_file().then_some(dir)
}

pub fn prepare_runtime() -> bool {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let Some(dir) = runtime_dir() else {
        return false;
    };
    ONCE.call_once(|| {
        let old = std::env::var("PATH").unwrap_or_default();
        #[allow(unused_unsafe)]
        unsafe {
            std::env::set_var("PATH", format!("{};{old}", dir.display()))
        };
    });
    true
}

pub use imp::Live;

#[cfg(feature = "ndi")]
mod imp {
    use super::{runtime_dir, Frame, FPS};
    use grafton_ndi::{
        Finder, FinderOptions, FrameSync, Receiver, ReceiverBandwidth, ReceiverColorFormat,
        ReceiverOptions, ScanType, NDI,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const FIRST_FRAME_WAIT: Duration = Duration::from_secs(8);

    struct Shared {
        frame: Mutex<Option<Frame>>,
        spare: Mutex<Vec<u8>>,
        connected: AtomicBool,
    }

    pub struct Live {
        shared: Arc<Shared>,
        stop: Arc<AtomicBool>,
    }

    enum Exit {
        Stopped,
        Lost,
    }

    impl Live {
        pub fn open(name: &str) -> Self {
            let shared = Arc::new(Shared {
                frame: Mutex::new(None),
                spare: Mutex::new(Vec::new()),
                connected: AtomicBool::new(false),
            });
            let stop = Arc::new(AtomicBool::new(false));
            match runtime_dir() {
                Some(dir) => {
                    let _ = &dir;
                    super::prepare_runtime();
                    let (s, st, n) = (shared.clone(), stop.clone(), name.to_string());
                    let spawned = std::thread::Builder::new()
                        .name("ndi-live".into())
                        .spawn(move || run(n, s, st));
                    if let Err(e) = spawned {
                        println!("error: thread NDI gagal dibuat: {e}");
                    }
                }
                None => println!("error: runtime NDI tidak ditemukan"),
            }
            Self { shared, stop }
        }

        pub fn take(&self) -> Option<Frame> {
            self.shared.frame.lock().ok()?.take()
        }

        pub fn give_back(&self, buf: Vec<u8>) {
            if let Ok(mut s) = self.shared.spare.lock() {
                *s = buf;
            }
        }

        pub fn connected(&self) -> bool {
            self.shared.connected.load(Ordering::Relaxed)
        }
    }

    impl Drop for Live {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    fn pause(stop: &AtomicBool, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn run(name: String, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
        let ndi = match NDI::new() {
            Ok(n) => n,
            Err(e) => {
                println!("error: NDI: {e}");
                return;
            }
        };
        let opts = FinderOptions::builder().show_local_sources(true).build();
        let finder = match Finder::new(&ndi, &opts) {
            Ok(f) => f,
            Err(e) => {
                println!("error: NDI: {e}");
                return;
            }
        };
        while !stop.load(Ordering::Relaxed) {
            let mut found = None;
            for _ in 0..4 {
                if stop.load(Ordering::Relaxed) {
                    return;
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
                println!("info: NDI {name} belum ditemukan, mencoba lagi");
                continue;
            };
            let recv_opts = ReceiverOptions::builder(source)
                .color(ReceiverColorFormat::BGRX_BGRA)
                .bandwidth(ReceiverBandwidth::Highest)
                .build();
            let receiver = match Receiver::new(&ndi, &recv_opts) {
                Ok(r) => r,
                Err(e) => {
                    println!("error: NDI: {e}");
                    pause(&stop, 2000);
                    continue;
                }
            };
            let sync = match FrameSync::new(receiver) {
                Ok(s) => s,
                Err(_) => {
                    println!("error: NDI framesync gagal");
                    pause(&stop, 2000);
                    continue;
                }
            };
            println!("info: NDI tersambung: {name}");
            let exit = capture(&sync, &shared, &stop);
            shared.connected.store(false, Ordering::Relaxed);
            drop(sync);
            match exit {
                Exit::Stopped => return,
                Exit::Lost => {
                    println!("info: NDI {name} berhenti mengirim, menyambung ulang");
                    pause(&stop, 500);
                }
            }
        }
    }

    fn sample_hash(data: &[u8]) -> u64 {
        let mut h: u64 = data.len() as u64;
        for b in data.iter().step_by(4099) {
            h = h.wrapping_mul(31).wrapping_add(*b as u64);
        }
        h
    }

    fn capture(sync: &FrameSync, shared: &Shared, stop: &AtomicBool) -> Exit {
        let started = Instant::now();
        let mut last_hash: Option<u64> = None;
        let mut had_frame = false;
        let mut next = Instant::now();

        while !stop.load(Ordering::Relaxed) {
            if let Some(v) = sync.capture_video(ScanType::Progressive) {
                let w = v.width() as usize;
                let h = v.height() as usize;
                let data = v.data();
                let hash = sample_hash(data);
                if last_hash != Some(hash) {
                    last_hash = Some(hash);
                    if copy_frame(w, h, data, shared) {
                        had_frame = true;
                        shared.connected.store(true, Ordering::Relaxed);
                    }
                }
            }

            if !had_frame && started.elapsed() > FIRST_FRAME_WAIT {
                return Exit::Lost;
            }

            let fps = FPS.load(Ordering::Relaxed).clamp(1, 120) as u64;
            next += Duration::from_micros(1_000_000 / fps);
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
        Exit::Stopped
    }

    fn copy_frame(w: usize, h: usize, data: &[u8], shared: &Shared) -> bool {
        if w == 0 || h == 0 {
            return false;
        }
        let row = w * 4;
        let stride = data.len() / h;
        if stride < row {
            return false;
        }

        let mut buf = shared
            .spare
            .lock()
            .map(|mut s| std::mem::take(&mut *s))
            .unwrap_or_default();
        buf.clear();
        if stride == row {
            buf.extend_from_slice(&data[..row * h]);
        } else {
            for y in 0..h {
                buf.extend_from_slice(&data[y * stride..y * stride + row]);
            }
        }

        let fresh = Frame {
            w: w as u32,
            h: h as u32,
            bgra: buf,
        };
        if let Ok(mut slot) = shared.frame.lock() {
            if let Some(old) = slot.replace(fresh) {
                if let Ok(mut s) = shared.spare.lock() {
                    *s = old.bgra;
                }
            }
            return true;
        }
        false
    }
}

#[cfg(not(feature = "ndi"))]
mod imp {
    use super::Frame;

    pub struct Live;

    impl Live {
        pub fn open(_name: &str) -> Self {
            println!("error: core_player dibangun tanpa fitur ndi");
            Live
        }

        pub fn take(&self) -> Option<Frame> {
            None
        }

        pub fn give_back(&self, _buf: Vec<u8>) {}

        pub fn connected(&self) -> bool {
            false
        }
    }
}
