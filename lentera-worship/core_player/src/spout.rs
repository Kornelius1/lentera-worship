use crate::renderer::Readback;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerId {
    Combined,
    Background,
    Foreground,
    Message,
    Props,
    Look(u8),
}

impl LayerId {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "combined" => Some(LayerId::Combined),
            "background" => Some(LayerId::Background),
            "foreground" => Some(LayerId::Foreground),
            "message" => Some(LayerId::Message),
            "props" => Some(LayerId::Props),
            _ => s
                .strip_prefix("look-")
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|n| (1..=15).contains(n))
                .map(LayerId::Look),
        }
    }

    pub fn mask(self) -> crate::scene::LayerMask {
        use crate::scene::LayerMask as M;
        match self {
            LayerId::Combined => M::ALL,
            LayerId::Background => M::BACKGROUND,
            LayerId::Foreground => M::FOREGROUND,
            LayerId::Message => M::MESSAGE,
            LayerId::Props => M::PROPS,
            LayerId::Look(bits) => M::from_bits(bits),            
        }
    }

    #[cfg(feature = "spout")]
    fn label(self) -> &'static str {
        match self {
            LayerId::Combined => "Combined",
            LayerId::Background => "Background",
            LayerId::Foreground => "Foreground",
            LayerId::Message => "Message",
            LayerId::Props => "Props",
            LayerId::Look(_) => "Look",
        }
    }

    pub fn parse_spec(s: &str) -> Option<(Self, Option<u32>)> {
        let (name, h) = match s.split_once(':') {
            Some((n, h)) => (n, h.parse::<u32>().ok()),
            None => (s, None),
        };
        Some((Self::parse(name)?, h.filter(|h| *h >= 144)))
    }
}

pub fn scaled_size(out: (u32, u32), height: Option<u32>) -> (u32, u32) {
    match height {
        Some(h) if h < out.1 => {
            let h = h & !1;
            let w = (((h as u64 * out.0 as u64 + out.1 as u64 / 2) / out.1 as u64) as u32) & !1;
            (w.max(2), h)
        }
        _ => out,
    }
}

#[cfg(feature = "spout")]
mod imp {
    use super::{LayerId, Readback};
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CString};

    extern "C" {
        fn spout_create(name: *const c_char) -> *mut c_void;
        fn spout_send(handle: *mut c_void, data: *const u8, w: u32, h: u32) -> i32;
        fn spout_destroy(handle: *mut c_void);
    }

    struct Sender(*mut c_void);

    impl Drop for Sender {
        fn drop(&mut self) {
            unsafe { spout_destroy(self.0) };
        }
    }

    pub struct SpoutOutput {
        senders: HashMap<LayerId, Sender>,
        scratch: Vec<u8>,
        logged: std::collections::HashSet<LayerId>,
    }

    unsafe impl Send for SpoutOutput {}

    impl SpoutOutput {
        pub fn new() -> Self {
            Self {
                senders: HashMap::new(),
                scratch: Vec::new(),
                logged: std::collections::HashSet::new(),
            }
        }

        pub fn send(&mut self, id: LayerId, rb: &Readback) {
            if !self.senders.contains_key(&id) {
                let name = CString::new(format!("Lentera-{}", id.label())).unwrap();
                let handle = unsafe { spout_create(name.as_ptr()) };
                if handle.is_null() {
                    println!("error: Spout gagal dibuat untuk {}", id.label());
                    return;
                }
                self.senders.insert(id, Sender(handle));
            }
            let handle = self.senders[&id].0;
            let data: &[u8] = if rb.bgr {
                &rb.rgba
            } else {
                self.scratch.clear();
                self.scratch.extend_from_slice(&rb.rgba);
                for p in self.scratch.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                &self.scratch
            };

            if self.logged.len() < 8 {
                let i1 = (200 * rb.w as usize + 1500) * 4;
                let i2 = (950 * rb.w as usize + 400) * 4;
                println!(
                    "info: spout {} kosong={:?} kotak={:?}",
                    id.label(),
                    &data[i1..i1 + 4],
                    &data[i2..i2 + 4]
                );
            }
            let ok = unsafe { spout_send(handle, data.as_ptr(), rb.w, rb.h) };
            if self.logged.insert(id) {
                println!("info: spout {} kirim {}x{} hasil={}", id.label(), rb.w, rb.h, ok);
            }
        }

        pub fn close_all(&mut self) {
            self.senders.clear();
            self.logged.clear();
        }
    }
}

#[cfg(not(feature = "spout"))]
mod imp {
    use super::{LayerId, Readback};

    pub struct SpoutOutput;

    impl SpoutOutput {
        pub fn new() -> Self {
            SpoutOutput
        }

        pub fn send(&mut self, _id: LayerId, _rb: &Readback) {}

        pub fn close_all(&mut self) {}
    }
}

pub use imp::SpoutOutput;