use crate::renderer::Readback;
use crate::spout::LayerId;

#[cfg(feature = "ndi")]
mod imp {
    use super::{LayerId, Readback};
    use grafton_ndi::{BorrowedVideoFrame, PixelFormat, Sender, SenderOptions, NDI};
    use std::collections::HashMap;

    pub struct NdiOutput {
        ndi: Option<NDI>,
        name: String,
        fps: i32,
        senders: HashMap<LayerId, Sender>,
        scratch: Vec<u8>,
        failed: HashMap<LayerId, std::time::Instant>,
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
                name: "Lentera Worship".into(),
                fps: 30,
                senders: HashMap::new(),
                scratch: Vec::new(),
                failed: HashMap::new(),
            }
        }

        pub fn configure(&mut self, name: String, fps: u32) {
            let name = name.trim().to_string();
            self.name = if name.is_empty() {
                "Lentera Worship".into()
            } else {
                name
            };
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
                match Sender::new(ndi, &opts) {
                    Ok(s) => {
                        self.failed.remove(&id);
                        self.senders.insert(id, s);
                    }
                    Err(e) => {
                        self.failed.insert(id, std::time::Instant::now());
                        println!("error: NDI sender {} gagal: {e}", label(id));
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

            if rb.rgba.len() >= 4 && rb.w > 1500 && rb.h > 200 {
                let i = (200 * rb.w as usize + 1500) * 4;
                println!(
                    "info: NDI {} piksel={:?} bgr={}",
                    label(id),
                    &rb.rgba[i..i + 4],
                    rb.bgr
                );
            }
            let fps = self.fps;
            let Some(sender) = self.senders.get_mut(&id) else {
                return;
            };
            match BorrowedVideoFrame::try_from_uncompressed(
                data,
                rb.w as i32,
                rb.h as i32,
                PixelFormat::BGRA,
                fps,
                1,
            ) {
                Ok(frame) => {
                    let token = sender.send_video_async(&frame);
                    drop(token);
                }
                Err(e) => println!("error: NDI frame {} gagal: {e}", label(id)),
            }
        }

        pub fn close_all(&mut self) {
            self.senders.clear();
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