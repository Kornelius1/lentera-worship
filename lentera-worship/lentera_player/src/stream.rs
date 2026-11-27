use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::decoder::{probe, Decoder};

pub struct Stream {
    mode: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

fn apply_mode(buf: &mut [u8], mode: u32) {
    match mode {
        1 => {
            for px in buf.chunks_exact_mut(4) {
                let a = px[3] as u32;
                if a != 0 && a != 255 {
                    for c in &mut px[..3] {
                        *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
        2 => {
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        3 => {
            for px in buf.chunks_exact_mut(4) {
                let a = px[3];
                px[0] = a;
                px[1] = a;
                px[2] = a;
                px[3] = 255;
            }
        }
        _ => {}
    }
}

impl Stream {
    pub fn start<F>(path: String, mode: u32, send: F) -> Result<Self, String>
    where
        F: Fn(Vec<u8>) -> bool + Send + 'static,
    {
        let info = probe(&path)?;
        let decoder = Decoder::start(&path, &info, 4, false)?;
        let mode = Arc::new(AtomicU32::new(mode));
        let stop = Arc::new(AtomicBool::new(false));
        let fps = info.fps;
        let (w, h) = (info.width, info.height);
        let m = mode.clone();
        let s = stop.clone();

        let handle = thread::spawn(move || {
            let mut started: Option<Instant> = None;
            let mut pulled: u64 = 0;
            while !s.load(Ordering::Relaxed) {
                let due = match started {
                    Some(t) => (t.elapsed().as_secs_f64() * fps) as u64,
                    None => 0,
                };
                let mut latest: Option<Vec<u8>> = None;
                while pulled <= due {
                    match decoder.frames.try_recv() {
                        Ok(buf) => {
                            pulled += 1;
                            if started.is_none() {
                                started = Some(Instant::now());
                            }
                            if let Some(old) = latest.replace(buf) {
                                decoder.give_back(old);
                            }
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return,
                    }
                }
                if let Some(mut buf) = latest {
                    apply_mode(&mut buf, m.load(Ordering::Relaxed));
                    let mut out = Vec::with_capacity(8 + buf.len());
                    out.extend_from_slice(&w.to_le_bytes());
                    out.extend_from_slice(&h.to_le_bytes());
                    out.extend_from_slice(&buf);
                    decoder.give_back(buf);
                    if !send(out) {
                        return;
                    }
                }
                thread::sleep(Duration::from_millis(2));
            }
        });

        Ok(Self {
            mode,
            stop,
            handle: Some(handle),
        })
    }

    pub fn set_mode(&self, mode: u32) {
        self.mode.store(mode, Ordering::Relaxed);
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}