use std::time::{Duration, Instant};

use super::{App, AUDIENCE};

pub(super) struct PreviewCfg {
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) path: String,
    pub(super) interval: Duration,
    pub(super) next: Instant,
    pub(super) dirty: bool,
}

impl App {
    pub(super) fn pump_preview(&mut self, active: bool) {
        let shown = self.audience_ticked();
        let (Some(gpu), Some(p)) = (self.gpu.as_ref(), self.preview.as_mut()) else {
            return;
        };
        if let Some(off) = self.offscreen.as_mut() {
            if off.in_flight {
                gpu.offscreen_poll();
                if let Some(rb) = gpu.offscreen_take(off) {
                    let sent = self.encoder.submit(crate::preview::Job {
                        w: rb.w,
                        h: rb.h,
                        rgba: rb.rgba,
                        bgr: rb.bgr,
                        path: p.path.clone(),
                    });
                    if !sent {
                        self.pv_skip += 1;
                    }
                }
            }
        }
        let busy = self.offscreen.as_ref().map_or(false, |o| o.in_flight);
        if busy || Instant::now() < p.next || !(p.dirty || active) {
            return;
        }
        let t0 = Instant::now();
        if !shown {
            scene!(self).tick(gpu);
        }
        let t1 = Instant::now();
        scene!(self).prepare(gpu, p.w, p.h);
        let stale = self
            .offscreen
            .as_ref()
            .map_or(true, |o| o.w != p.w || o.h != p.h);
        if stale {
            self.offscreen = Some(gpu.new_offscreen(p.w, p.h));
        }
        if let Some(off) = self.offscreen.as_mut() {
            let (items, scissor) = scene!(self).build_items(p.w, p.h);
            gpu.offscreen_submit(off, scissor, &items);
        }
        let t2 = Instant::now();
        p.next = t2 + p.interval;
        p.dirty = active;
        self.pv_tick += (t1 - t0).as_secs_f32() * 1000.0;
        self.pv_render += (t2 - t1).as_secs_f32() * 1000.0;
        self.pv_ms += (t2 - t0).as_secs_f32() * 1000.0;
        self.pv_n += 1;
    }
}