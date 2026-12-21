use crate::renderer::Readback;
use crate::spout::LayerId;

#[cfg(feature = "ndi")]
mod imp {
    use super::{LayerId, Readback};
    use grafton_ndi::{PixelFormat, Sender, SenderOptions, VideoFrame, NDI};
    use std::collections::HashMap;

    pub struct NdiOutput {
        ndi: Option<NDI>,
        name: String,
        fps: i32,
        senders: HashMap<LayerId, Sender>,
        scratch: Vec<u8>,
        failed: HashMap<LayerId, std::time::Instant>,
        hashes: HashMap<LayerId, u64>,
        sent: u32,
        changed: u32,
        since: std::time::Instant,
    }

    fn label(id: LayerId) -> &'static str {
        match id {
            LayerId::Combined => "Combined",
            LayerId::Background => "Background",
            LayerId::Foreground => "Foreground",
            LayerId::Message => "Message",
            LayerId::Props => "Props",
        }
    }

    impl NdiOutput {
        pub fn new() -> Self {
            Self {
                ndi: None,
                name: "LenteraWorship".into(),
                fps: 30,
                senders: HashMap::new(),
                scratch: Vec::new(),
                failed: HashMap::new(),
                hashes: HashMap::new(),
                sent: 0,
                changed: 0,
                since: std::time::Instant::now(),
            }
        }

        pub fn configure(&mut self, name: String, fps: u32) {
            let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
            let name = if name.is_empty() {
                "LenteraWorship".to_string()
            } else {
                name
            };
            if name != self.name {
                let old = std::mem::take(&mut self.senders);
                std::thread::spawn(move || drop(old));
                self.failed.clear();
                self.name = name;
            }
            self.fps = fps.clamp(1, 60) as i32;
        }

        fn ensure_ndi(&mut self) -> bool {
            if self.ndi.is_some() {
                return true;
            }
            if !crate::ndi::prepare_runtime() {
                println!("error: runtime NDI tidak ditemukan");
                return false;
            }
            match NDI::new() {
                Ok(n) => {
                    self.ndi = Some(n);
                    true
                }
                Err(e) => {
                    println!("error: NDI gagal dimulai: {e}");
                    false
                }
            }
        }

        pub fn send(&mut self, id: LayerId, rb: &Readback) {
            if !self.ensure_ndi() {
                return;
            }
            if !self.senders.contains_key(&id) {
                if let Some(t) = self.failed.get(&id) {
                    if t.elapsed() < std::time::Duration::from_secs(5) {
                        return;
                    }
                }
                let source = format!("{} - {}", self.name, label(id));
                let opts = SenderOptions::builder(&source).clock_video(false).build();
                let Some(ndi) = self.ndi.as_ref() else {
                    return;
                };
                crate::app::stage("ndi buat sender");
                match Sender::new(ndi, &opts) {
                    Ok(s) => {
                        println!("info: NDI sender dibuat: {source}");
                        self.failed.remove(&id);
                        self.senders.insert(id, s);
                    }
                    Err(e) => {
                        self.failed.insert(id, std::time::Instant::now());
                        println!("error: NDI sender {source} gagal: {e}");
                        return;
                    }
                }
            }
            let opaque = matches!(id, LayerId::Background | LayerId::Combined);
            let data: &[u8] = if rb.bgr && !opaque {
                &rb.rgba
            } else {
                self.scratch.clear();
                self.scratch.extend_from_slice(&rb.rgba);
                for p in self.scratch.chunks_exact_mut(4) {
                    if !rb.bgr {
                        p.swap(0, 2);
                    }
                    if opaque {
                        p[3] = 255;
                    }
                }
                &self.scratch
            };

            let mut hash: u64 = data.len() as u64;
            for b in data.iter().step_by(4099) {
                hash = hash.wrapping_mul(31).wrapping_add(*b as u64);
            }
            if self.hashes.insert(id, hash) != Some(hash) {
                self.changed += 1;
            }
            self.sent += 1;
            if self.since.elapsed() >= std::time::Duration::from_secs(2) {
                println!(
                    "info: NDI kirim {} frame, isi berubah {} kali (2 dtk)",
                    self.sent, self.changed
                );
                self.sent = 0;
                self.changed = 0;
                self.since = std::time::Instant::now();
            }
            
                       let Some(sender) = self.senders.get(&id) else {
                return;
            };
            match VideoFrame::builder()
                .resolution(rb.w as i32, rb.h as i32)
                .pixel_format(PixelFormat::BGRA)
                .frame_rate(self.fps, 1)
                .build()
            {
                Ok(mut frame) => {
                    frame.data = data.to_vec();
                    crate::app::stage("ndi kirim sync");
                    sender.send_video(&frame);
                    crate::app::stage("ndi selesai");
                }
                Err(e) => println!("error: NDI frame {} gagal: {e}", label(id)),
            }
        }

        pub fn close_all(&mut self) {
            let Ok(mut frame) = VideoFrame::builder()
                .resolution(16, 9)
                .pixel_format(PixelFormat::BGRA)
                .frame_rate(self.fps, 1)
                .build()
            else {
                return;
            };
            frame.data = vec![0; 16 * 9 * 4];
            for sender in self.senders.values() {
                sender.send_video(&frame);
            }
        }
    }
}

#[cfg(not(feature = "ndi"))]
mod imp {
    use super::{LayerId, Readback};

    pub struct NdiOutput;

    impl NdiOutput {
        pub fn new() -> Self {
            NdiOutput
        }
        pub fn configure(&mut self, _name: String, _fps: u32) {}
        pub fn send(&mut self, _id: LayerId, _rb: &Readback) {}
        pub fn close_all(&mut self) {}
    }
}

pub use imp::NdiOutput;