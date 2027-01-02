use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::renderer::{Offscreen, DrawItem};
use crate::scene::{LayerMask, Scene};
use crate::spout::{scaled_size, LayerId};
use crate::message::Clip;

use super::{App, AUDIENCE, STREAM};

const SPOUT_HEARTBEAT: Duration = Duration::from_secs(1);
const SPOUT_SETTLE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct LayerStat {
    pub(super) hot_until: Option<Instant>,
    pub(super) last: Option<Instant>,
    pub(super) sent: u32,
}

pub(super) struct SpoutCfg {
    pub(super) layers: Vec<(LayerId, Option<u32>)>,
    pub(super) interval: Duration,
    pub(super) next: Instant,
    pub(super) since: Instant,
    pub(super) state: HashMap<LayerId, LayerStat>,
    pub(super) instant: bool,
    pub(super) lower_third: bool,
}

pub(super) fn compose<'a>(
    scenes: &'a HashMap<String, Scene>,
    w: u32,
    h: u32,
    mask: LayerMask,
    instant: bool,
    lower: bool,
) -> (Vec<DrawItem<'a>>, Clip) {
    let audience = scenes.get(AUDIENCE).expect("scene audience");
    if !lower || !mask.has(LayerMask::FOREGROUND) {
        return audience.build_items_output(w, h, mask, instant);
    }
    let stream = scenes.get(STREAM).expect("scene stream");
    let (mut items, scissor) =
        audience.build_items_output(w, h, mask.only(LayerMask::BACKGROUND), instant);
    items.extend(stream.build_items_output(w, h, LayerMask::FOREGROUND, instant).0);
    let above = LayerMask::from_bits(12);
    items.extend(audience.build_items_output(w, h, mask.only(above), instant).0);
    (items, scissor)
}

impl App {
    pub(super) fn pump_spout(&mut self) {
        let (Some(gpu), Some(cfg)) = (self.gpu.as_ref(), self.spout.as_mut()) else {
            return;
        };
        gpu.offscreen_poll();
        for (id, off) in self.spout_offs.iter_mut() {
            if off.in_flight {
                if let Some(rb) = gpu.offscreen_take(off) {
                    self.spout_out.send(*id, &rb);
                    if let Some(st) = cfg.state.get_mut(id) {
                        st.sent += 1;
                    }
                }
            }
        }
        if cfg.since.elapsed() >= Duration::from_secs(2) {
            let secs = cfg.since.elapsed().as_secs_f32();
            let top = cfg.state.values().map(|s| s.sent).max().unwrap_or(0);
            if top > 0 {
                println!("info: spout fps tertinggi {:.1}", top as f32 / secs);
            }
            for s in cfg.state.values_mut() {
                s.sent = 0;
            }
            cfg.since = Instant::now();
        }
        let now = Instant::now();
        if now < cfg.next {
            return;
        }
        let out = scene!(self).output();
        for i in 0..cfg.layers.len() {
            let (id, height) = cfg.layers[i];
            let (w, h) = scaled_size(out, height);
            if self.spout_offs.get(&id).map_or(false, |o| o.in_flight) {
                continue;
            }
            let stale = self
                .spout_offs
                .get(&id)
                .map_or(true, |o| o.w != w || o.h != h);
            let mask = id.mask();
            let st = cfg.state.entry(id).or_default();
            let due = stale
                || st.hot_until.map_or(false, |t| now < t)
                || st.last.map_or(true, |t| now.duration_since(t) >= SPOUT_HEARTBEAT)
                || scene!(self).layer_active(mask);
            if !due {
                continue;
            }
            if stale {
                let mut off = gpu.new_offscreen(w, h);
                off.transparent = !mask.has(LayerMask::BACKGROUND);
                self.spout_offs.insert(id, off);
            }
            if mask.has(LayerMask::MESSAGE) {
                scene!(self).prepare(gpu, w, h);
            }
            if let Some(off) = self.spout_offs.get_mut(&id) {
                let (items, scissor) =
                    compose(&self.scenes, w, h, mask, cfg.instant, cfg.lower_third);
                gpu.offscreen_submit(off, scissor, &items);
                st.last = Some(now);
            }
        }
        cfg.next = (cfg.next + cfg.interval).max(now);
    }

    pub(super) fn pump_ndi(&mut self) {
        let (Some(gpu), Some(cfg)) = (self.gpu.as_ref(), self.ndi.as_mut()) else {
            return;
        };
        gpu.offscreen_poll();
        for (id, off) in self.ndi_offs.iter_mut() {
            if off.in_flight {
                if let Some(rb) = gpu.offscreen_take(off) {
                    self.ndi_out.send(*id, &rb);
                    if let Some(st) = cfg.state.get_mut(id) {
                        st.sent += 1;
                    }
                }
            }
        }

        let now = Instant::now();
        if now < cfg.next {
            return;
        }
        let out = scene!(self).output();
        for i in 0..cfg.layers.len() {
            let (id, height) = cfg.layers[i];
            let (w, h) = scaled_size(out, height);
            if self.ndi_offs.get(&id).map_or(false, |o| o.in_flight) {
                continue;
            }
            let stale = self
                .ndi_offs
                .get(&id)
                .map_or(true, |o| o.w != w || o.h != h);
            let mask = id.mask();
            let st = cfg.state.entry(id).or_default();
            let due = stale
                || st.hot_until.map_or(false, |t| now < t)
                || st.last.map_or(true, |t| now.duration_since(t) >= SPOUT_HEARTBEAT)
                || scene!(self).layer_active(mask);
            if !due {
                continue;
            }
            if stale {
                let mut off = gpu.new_offscreen(w, h);
                off.transparent = !mask.has(LayerMask::BACKGROUND);
                self.ndi_offs.insert(id, off);
            }
            if mask.has(LayerMask::MESSAGE) {
                scene!(self).prepare(gpu, w, h);
            }
            if let Some(off) = self.ndi_offs.get_mut(&id) {
                let (items, scissor) =
                    compose(&self.scenes, w, h, mask, cfg.instant, cfg.lower_third);
                gpu.offscreen_submit(off, scissor, &items);
                st.last = Some(now);
            }
        }
        cfg.next = (cfg.next + cfg.interval).max(now);
    }

    pub(super) fn spout_touch(&mut self, m: LayerMask) {
        let until = Instant::now() + SPOUT_SETTLE;
        for cfg in [self.spout.as_mut(), self.ndi.as_mut()].into_iter().flatten() {
            for (id, _) in &cfg.layers {
                if id.mask().has(m) {
                    cfg.state.entry(*id).or_default().hot_until = Some(until);
                }
            }
        }
    }

    pub(super) fn out_wake(
        &self,
        cfg: &SpoutCfg,
        offs: &HashMap<LayerId, Offscreen>,
    ) -> Option<Instant> {
        let now = Instant::now();
        if offs.values().any(|o| o.in_flight) {
            return Some(now + Duration::from_millis(5));
        }
        let audience = self.scenes.get(AUDIENCE);
        let mut earliest: Option<Instant> = None;
        for (id, _) in &cfg.layers {
            let st = cfg.state.get(id);
            let hot = st.and_then(|s| s.hot_until).map_or(false, |t| now < t);
            let active = audience.map_or(false, |s| s.layer_active(id.mask()));
            let t = if hot || active {
                cfg.next
            } else {
                st.and_then(|s| s.last)
                    .map_or(cfg.next, |l| l + SPOUT_HEARTBEAT)
            };
            earliest = Some(earliest.map_or(t, |e| e.min(t)));
        }
        earliest.map(|t| t.max(cfg.next))
    }
}