use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::message::{self, Clip, PartKind};
use crate::protocol::Message;
use crate::renderer::{DrawItem, Gpu, Kind};
use crate::text::TextEngine;

use super::layout::{ease, premul, EASE_STD};
use super::media::MsgPart;

pub(crate) struct MessageState {
    cfg: Option<Message>,
    on: bool,
    a0: f32,
    t0: Instant,
    epoch: Instant,
    key: String,
    cache: HashMap<(u32, u32), Vec<MsgPart>>,
}

impl MessageState {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            cfg: None,
            on: false,
            a0: 0.0,
            t0: now,
            epoch: now,
            key: String::new(),
            cache: HashMap::new(),
        }
    }

    pub(crate) fn alpha(&self, now: Instant) -> f32 {
        let t = (now.duration_since(self.t0).as_secs_f32() / 0.35).clamp(0.0, 1.0);
        let target = if self.on { 1.0 } else { 0.0 };
        self.a0 + (target - self.a0) * ease(EASE_STD, t)
    }

    pub(crate) fn animating(&self) -> bool {
        let Some(m) = &self.cfg else {
            return false;
        };
        let now = Instant::now();
        if m.mode == "ticker" && (self.on || self.alpha(now) > 0.001) {
            return true;
        }
        now.duration_since(self.t0) < Duration::from_millis(400)
    }

    pub(crate) fn set(&mut self, m: Option<Message>) {
        let now = Instant::now();
        let current = self.alpha(now);
        match m {
            Some(m) if m.visible && !m.text.trim().is_empty() && m.size > 0.0 => {
                let key = format!(
                    "{}|{}|{}|{}|{:?}",
                    m.text,
                    m.mode,
                    m.pos.clone().unwrap_or_default(),
                    m.size,
                    m.speed
                );
                if key != self.key {
                    self.key = key;
                    self.epoch = now;
                }
                self.cfg = Some(m);
                self.cache.clear();
                self.on = true;
            }
            _ => {
                self.on = false;
            }
        }
        self.a0 = current;
        self.t0 = now;
    }

    pub(crate) fn tick_cleanup(&mut self, now: Instant) {
        if !self.on && self.cfg.is_some() && self.alpha(now) <= 0.001 {
            self.cfg = None;
            self.cache.clear();
        }
    }

    pub(crate) fn prepare(&mut self, gpu: &Gpu, engine: &mut Option<TextEngine>, w: u32, h: u32) {
        let now = Instant::now();
        let active = self.cfg.is_some() && (self.on || self.alpha(now) > 0.001);
        if !active || self.cache.contains_key(&(w, h)) {
            return;
        }
        let Some(m) = self.cfg.clone() else {
            return;
        };
        if self.cache.len() >= 3 {
            self.cache.clear();
        }
        let eng = engine.get_or_insert_with(TextEngine::new);
        let parts: Vec<MsgPart> = message::build(eng, &m, w, h)
            .into_iter()
            .map(|p| {
                let tex = match &p.kind {
                    PartKind::Image { w, h, rgba } => Some(gpu.new_image_tex(*w, *h, rgba)),
                    PartKind::Solid(_) => None,
                };
                MsgPart { part: p, tex }
            })
            .collect();
        self.cache.insert((w, h), parts);
    }

    pub(crate) fn push_items<'a>(
        &'a self,
        items: &mut Vec<DrawItem<'a>>,
        win_w: u32,
        win_h: u32,
        now: Instant,
    ) {
        let a = self.alpha(now);
        if a <= 0.001 {
            return;
        }
        let Some(parts) = self.cache.get(&(win_w, win_h)) else {
            return;
        };
        let ww = win_w as f32;
        let wh = win_h as f32;
        let full: Clip = (0, 0, win_w, win_h);
        let t = now.duration_since(self.epoch).as_secs_f32();
        let wnd = |x: f32, y: f32| -> [f32; 2] { [x / ww * 2.0 - 1.0, 1.0 - y / wh * 2.0] };
        for mp in parts {
            let p = &mp.part;
            let x = match &p.ticker {
                Some(tk) => tk.cw - ((t * tk.pps) % (tk.cw + p.w)),
                None => p.x,
            };
            let corners = [
                wnd(x, p.y),
                wnd(x + p.w, p.y),
                wnd(x, p.y + p.h),
                wnd(x + p.w, p.y + p.h),
            ];
            let clip = Some(p.clip.unwrap_or(full));
            match &p.kind {
                PartKind::Solid(c) => items.push(DrawItem {
                    corners,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    kind: Kind::Solid(premul(*c, a)),
                    clip,
                    blur: [0.0, 0.0],
                }),
                PartKind::Image { .. } => {
                    if let Some(tex) = mp.tex.as_ref() {
                        items.push(DrawItem {
                            corners,
                            uv: [0.0, 0.0, 1.0, 1.0],
                            kind: Kind::Image { tex, opacity: a },
                            clip,
                            blur: [0.0, 0.0],
                        });
                    }
                }
            }
        }
    }
}