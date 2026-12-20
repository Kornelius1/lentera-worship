use std::time::Instant;

use crate::assets::{self, Asset};
use crate::protocol::Background;

use super::{App, Command};

pub(super) struct BgQueue {
    pub(super) seq: u64,
    pub(super) pending: Option<Background>,
    pub(super) loading: bool,
    pub(super) asked: Instant,
}

impl BgQueue {
    pub(super) fn new() -> Self {
        Self {
            seq: 0,
            pending: None,
            loading: false,
            asked: Instant::now(),
        }
    }
}

impl App {
    pub(super) fn apply_background(
        &mut self,
        id: &str,
        bg: Option<Background>,
        asset: Option<Asset>,
    ) {
        if let (Some(gpu), Some(sc)) = (self.gpu.as_ref(), self.scenes.get_mut(id)) {
            sc.set_background(gpu, bg, asset);
        }
    }

    pub(super) fn request_background(&mut self, id: &str, bg: Option<Background>) {
        if !self.scenes.contains_key(id) {
            return;
        }
        let q = self.bgs.entry(id.to_string()).or_insert_with(BgQueue::new);
        let Some(b) = bg else {
            q.seq += 1;
            q.pending = None;
            self.apply_background(id, None, None);
            return;
        };
        if let Some(p) = &q.pending {
            if p.kind == b.kind && p.src == b.src {
                q.pending = Some(b);
                return;
            }
        }
        q.seq += 1;
        let same = self.scenes.get(id).map_or(false, |s| s.same_background(&b));
        if same || b.kind == "color" {
            q.pending = None;
            self.apply_background(id, Some(b), None);
            return;
        }
        match b.kind.as_str() {
            "video" | "image" => {
                q.asked = Instant::now();
                q.pending = Some(b);
                if !q.loading {
                    self.start_bg_load(id);
                }
            }
            "input" => {
                q.pending = None;
                self.apply_background(id, Some(b), None);
            }
            other => {
                q.pending = None;
                println!("info: latar {other} belum didukung");
            }
        }
    }

    pub(super) fn start_bg_load(&mut self, id: &str) {
        let Some(q) = self.bgs.get_mut(id) else {
            return;
        };
        let Some(b) = q.pending.as_ref() else {
            return;
        };
        let as_clip = b.kind == "video" || b.src.to_ascii_lowercase().ends_with(".gif");
        let path = b.src.clone();
        let seq = q.seq;
        q.loading = true;
        let screen = id.to_string();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let result = if as_clip {
                assets::load_clip(&path)
            } else {
                assets::load_image(&path)
            };
            println!(
                "info: latar dimuat {} ms ({})",
                t0.elapsed().as_millis(),
                path
            );
            let _ = proxy.send_event(Command::BgReady { screen, seq, result });
        });
    }
}