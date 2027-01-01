mod clock;
mod layout;
mod media;
mod message;
mod perf;
mod render;
mod slide;
mod cam;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU32;
use std::time::{Duration, Instant};

use crate::assets::Asset;
use crate::message::Clip;
use crate::protocol::{Background, Message, Slide, Transition};
use crate::renderer::{DrawItem, Gpu, ImageTex};
use crate::text::TextEngine;

use layout::{ease, fx_kind, upload_bg_asset, BgMedia, FxKind, EASE_STD};
use media::{ndi_name, LiveTex, RgbaLayer, VideoLayer};
use message::MessageState;
use render::{build_items, RenderCtx};
use slide::{build_slide_texts, prepare_layer, prune_images, BgOut, Outgoing, SlideState};

pub use layout::parse_color;
pub use render::LayerMask;

use perf::Perf;

pub static PULLED: AtomicU32 = AtomicU32::new(0);
pub static STARVED: AtomicU32 = AtomicU32::new(0);

const FG_READY_TIMEOUT_MS: u64 = 1500;
const BG_READY_TIMEOUT_MS: u64 = 400;
const BG_LIVE_READY_TIMEOUT_MS: u64 = 5000;

const PROP_FADE_S: f32 = 0.25;

pub(crate) struct PropEntry {
    pub(crate) id: String,
    pub(crate) st: SlideState,
    on: bool,
    a0: f32,
    t0: Instant,
}

impl PropEntry {
    pub(crate) fn alpha(&self, now: Instant) -> f32 {
        let t = (now.duration_since(self.t0).as_secs_f32() / PROP_FADE_S).clamp(0.0, 1.0);
        let target = if self.on { 1.0 } else { 0.0 };
        self.a0 + (target - self.a0) * ease(EASE_STD, t)
    }

    fn animating(&self) -> bool {
        Instant::now().duration_since(self.t0).as_secs_f32() < PROP_FADE_S + 0.05
    }
}

pub struct Scene {
    out: (u32, u32),
    cur: SlideState,
    old: Option<Outgoing>,
    images: HashMap<String, ImageTex>,
    bg: Option<Background>,
    bg_media: Option<BgMedia>,
    bg_old: Option<BgOut>,
    bg_visible: bool,
    engine: Option<TextEngine>,
    trans: Transition,
    msg: MessageState,
    live: HashMap<String, LiveTex>,
    perf: Perf,
    props: Vec<PropEntry>,
    prop_images: HashMap<String, ImageTex>,
}

impl Scene {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            out: (1920, 1080),
            cur: SlideState::default(),
            old: None,
            images: HashMap::new(),
            bg: None,
            bg_media: None,
            bg_old: None,
            bg_visible: true,
            engine: None,
            trans: Transition {
                fg: "fade".to_string(),
                bg: "fade".to_string(),
                ms_fg: 500,
                ms_bg: 500,
                screen: None,
            },
            msg: MessageState::new(now),
            live: HashMap::new(),
            perf: Perf::new(),
            props: Vec::new(),
            prop_images: HashMap::new(),
        }
    }

    pub fn set_output(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            self.out = (w, h);
        }
    }

    pub fn set_transition(&mut self, t: Transition) {
        self.trans = t;
    }

    pub fn set_background_visible(&mut self, visible: bool) {
        self.bg_visible = visible;
    }

    pub fn clear_slide(&mut self) {
        self.cur = SlideState::default();
        self.old = None;
        prune_images(
            &mut self.images,
            &self.bg,
            &self.bg_old,
            &self.cur,
            &self.old,
        );
        self.sync_live();
    }

    pub fn has_video(&self) -> bool {
        !self.cur.pool.is_empty()
            || !self.cur.plain.is_empty()
            || self
                .old
                .as_ref()
                .map_or(false, |o| !o.st.pool.is_empty() || !o.st.plain.is_empty())
            || self.bg_media.is_some()
            || self.bg_old.as_ref().map_or(false, |o| o.media.is_some())
            || !self.live.is_empty()
            || self
                .props
                .iter()
                .any(|p| !p.st.pool.is_empty() || !p.st.plain.is_empty())
    }

    pub fn animating(&self) -> bool {
        self.old.is_some()
            || self.bg_old.is_some()
            || self.msg.animating()
            || self.props.iter().any(|p| p.animating())
            || self.cur.building(Instant::now())

    }

    pub fn set_message(&mut self, m: Option<Message>) {
        self.msg.set(m);
    }

    pub fn set_prop(&mut self, gpu: &Gpu, id: String, slide: Option<Slide>) {
        let now = Instant::now();
        let Some(mut slide) = slide else {
            if let Some(p) = self.props.iter_mut().find(|p| p.id == id) {
                p.a0 = p.alpha(now);
                p.t0 = now;
                p.on = false;
            }
            return;
        };
        if !(slide.width > 0.0 && slide.height > 0.0) {
            println!("error: ukuran prop tidak valid");
            return;
        }
        slide.layers.sort_by_key(|l| l.z);
        let mut pool: HashMap<String, VideoLayer> = HashMap::new();
        let mut plain: HashMap<String, RgbaLayer> = HashMap::new();
        let mut reuse: HashMap<String, VideoLayer> = HashMap::new();
        let mut reuse_plain: HashMap<String, RgbaLayer> = HashMap::new();
        let mut keys = Vec::with_capacity(slide.layers.len());
        for layer in &slide.layers {
            keys.push(prepare_layer(
                gpu,
                &mut self.prop_images,
                layer,
                &mut pool,
                &mut plain,
                &mut reuse,
                &mut reuse_plain,
            ));
        }
        let texts = build_slide_texts(gpu, &mut self.engine, &slide, self.out);
        let st = SlideState {
            slide: Some(slide),
            keys,
            pool,
            plain,
            texts,
            built_at: None,
            steps: Vec::new(),
        };
        match self.props.iter().position(|p| p.id == id) {
            Some(i) => {
                let p = &mut self.props[i];
                let a = p.alpha(now);
                p.st = st;
                p.a0 = a;
                p.t0 = now;
                p.on = true;
            }
            None => self.props.push(PropEntry {
                id,
                st,
                on: true,
                a0: 0.0,
                t0: now,
            }),
        }
        self.prune_prop_images();
    }

    pub fn clear_props(&mut self) {
        let now = Instant::now();
        for p in self.props.iter_mut() {
            if p.on {
                p.a0 = p.alpha(now);
                p.t0 = now;
                p.on = false;
            }
        }
    }

    fn prune_prop_images(&mut self) {
        let mut used: HashSet<String> = HashSet::new();
        for p in &self.props {
            if let Some(s) = &p.st.slide {
                for l in &s.layers {
                    if l.kind == "image" {
                        if let Some(path) = &l.path {
                            used.insert(path.clone());
                        }
                    }
                }
            }
        }
        self.prop_images.retain(|k, _| used.contains(k));
    }

    pub fn same_background(&self, b: &Background) -> bool {
        matches!(&self.bg, Some(c) if c.kind == b.kind && c.src == b.src)
    }

    pub fn set_background_inner(
        &mut self,
        gpu: &Gpu,
        bg: Option<Background>,
        asset: Option<Asset>,
    ) {
        let same = match (&self.bg, &bg) {
            (Some(a), Some(b)) => {
                a.kind == b.kind && a.src == b.src && ndi_name(&a.input) == ndi_name(&b.input)
            }
            (None, None) => true,
            _ => false,
        };
        if same && asset.is_none() {
            if let (Some(b), Some(m)) = (&bg, self.bg_media.as_mut()) {
                match m {
                    BgMedia::Video(_, v) => v.clock.looping = b.looped,
                    BgMedia::Rgba(_, v) => v.clock.looping = b.looped,
                }
            }
            self.bg = bg;
            self.sync_live();
            return;
        }
        let live_new = bg
            .as_ref()
            .map_or(false, |b| b.kind == "input" && ndi_name(&b.input).is_some());
        let mut kind = fx_kind(&self.trans.bg);
        let mut ms = self.trans.ms_bg;
        if live_new && (kind == FxKind::Cut || ms == 0) {
            kind = FxKind::Fade;
            ms = 150;
        }
        let hold = self.bg.is_some() && bg.is_some();
        let animate = hold && kind != FxKind::Cut && ms > 0;

        let old_media = self.bg_media.take();
        let up = Instant::now();
        let new_media = match (&bg, asset) {
            (Some(b), Some(a)) => upload_bg_asset(gpu, b, a, &mut self.images),
            _ => None,
        };
        self.perf.record("bg_upload", up.elapsed());
        self.bg_media = new_media;
        let old_bg = std::mem::replace(&mut self.bg, bg);
        self.bg_old = if animate {
            Some(BgOut {
                bg: old_bg,
                media: old_media,
                queued: Instant::now(),
                start: None,
                kind,
                ms,
            })
        } else {
            None
        };
        prune_images(
            &mut self.images,
            &self.bg,
            &self.bg_old,
            &self.cur,
            &self.old,
        );
        self.sync_live();
    }

    pub fn set_slide_inner(&mut self, gpu: &Gpu, mut slide: Slide) {
        if !(slide.width > 0.0 && slide.height > 0.0) {
            println!("error: ukuran slide tidak valid");
            return;
        }
        slide.layers.sort_by_key(|l| l.z);
        let kind = fx_kind(&self.trans.fg);
        let animate = self.cur.slide.is_some() && kind != FxKind::Cut && self.trans.ms_fg > 0;
        let mut previous = std::mem::take(&mut self.cur);
        let mut reuse: HashMap<String, VideoLayer> = HashMap::new();
        let mut reuse_plain: HashMap<String, RgbaLayer> = HashMap::new();
        if !animate {
            reuse = std::mem::take(&mut previous.pool);
            reuse_plain = std::mem::take(&mut previous.plain);
        }
        let mut pool: HashMap<String, VideoLayer> = HashMap::new();
        let mut plain: HashMap<String, RgbaLayer> = HashMap::new();
        let mut keys = Vec::with_capacity(slide.layers.len());
        for layer in &slide.layers {
            keys.push(prepare_layer(
                gpu,
                &mut self.images,
                layer,
                &mut pool,
                &mut plain,
                &mut reuse,
                &mut reuse_plain,
            ));
        }
        self.cur = SlideState {
            slide: Some(slide),
            keys,
            pool,
            plain,
            texts: Vec::new(),
            built_at: Some(Instant::now()),
            steps: Vec::new(),
        };
        self.rebuild_text(gpu);
        self.old = if animate {
            let text_only = !previous.has_media()
                && !self.cur.has_media()
                && matches!(kind, FxKind::Fade | FxKind::Zoom | FxKind::Blur);
            Some(Outgoing {
                st: previous,
                queued: Instant::now(),
                start: None,
                kind,
                ms: self.trans.ms_fg,
                text_only,
            })
        } else {
            None
        };
        prune_images(
            &mut self.images,
            &self.bg,
            &self.bg_old,
            &self.cur,
            &self.old,
        );
        self.sync_live();
    }

    pub fn set_background(&mut self, gpu: &Gpu, bg: Option<Background>, asset: Option<Asset>) {
        let t = Instant::now();
        self.perf.begin_swap(t);
        self.set_background_inner(gpu, bg, asset);
        self.perf.record("set_background", t.elapsed());
    }

    pub fn set_slide(&mut self, gpu: &Gpu, slide: Slide) {
        let t = Instant::now();
        self.set_slide_inner(gpu, slide);
        self.perf.record("set_slide", t.elapsed());
    }

    pub fn rebuild_text(&mut self, gpu: &Gpu) {
        let Some(slide) = self.cur.slide.as_ref() else {
            self.cur.texts.clear();
            return;
        };
        self.cur.texts = build_slide_texts(gpu, &mut self.engine, slide, self.out);
    }

    pub fn tick(&mut self, gpu: &Gpu) {
        let tick_start = Instant::now();
        let now = tick_start;
        let transitioning = self.animating();

        let t = Instant::now();
        for lt in self.live.values_mut() {
            lt.tick(gpu);
        }
        self.perf.record("live", t.elapsed());

        let t = Instant::now();
        self.cur.advance(gpu, now);
        self.perf.record("fg_cur", t.elapsed());

        if let Some(m) = self.bg_media.as_mut() {
            let t = Instant::now();
            m.advance(gpu, now);
            self.perf.record("bg_cur", t.elapsed());
        }

        let fg_ready = self.cur.ready();

        if let Some(o) = self.old.as_mut() {
            if o.start.is_none() {
                if fg_ready {
                    o.start = Some(now);
                    self.perf.count("fg_start_ready");
                } else if now.duration_since(o.queued) >= Duration::from_millis(FG_READY_TIMEOUT_MS)
                {
                    o.start = Some(now);
                    self.perf.count("fg_start_timeout");
                }
            }
        }

        let bg_ready = self.bg_ready();
        if self.perf.swap_pending() && bg_ready {
            self.perf.swap_done(now);
        }

        let bg_wait_ms = if self.bg_is_live() {
            BG_LIVE_READY_TIMEOUT_MS
        } else {
            BG_READY_TIMEOUT_MS
        };
        if let Some(o) = self.bg_old.as_mut() {
            if o.start.is_none() {
                if bg_ready {
                    o.start = Some(now);
                    self.perf.count("bg_start_ready");
                } else if now.duration_since(o.queued) >= Duration::from_millis(bg_wait_ms) {
                    o.start = Some(now);
                    self.perf.count("bg_start_timeout");
                }
            }
        }

        let fg_done = self.old.as_ref().map_or(false, |o| {
            o.start
                .map_or(false, |s| now.duration_since(s).as_millis() as u32 >= o.ms)
        });
        if fg_done {
            self.old = None;
        }
        let bg_done = self.bg_old.as_ref().map_or(false, |o| {
            o.start
                .map_or(false, |s| now.duration_since(s).as_millis() as u32 >= o.ms)
        });
        if bg_done {
            self.bg_old = None;
        }
        if fg_done || bg_done {
            let t = Instant::now();
            prune_images(
                &mut self.images,
                &self.bg,
                &self.bg_old,
                &self.cur,
                &self.old,
            );
            self.sync_live();
            self.perf.record("prune_after_fx", t.elapsed());
        }

        self.msg.tick_cleanup(now);

        for p in self.props.iter_mut() {
            p.st.advance(gpu, now);
        }
        let before = self.props.len();
        self.props.retain(|p| p.on || p.alpha(now) > 0.001);
        if self.props.len() != before {
            self.prune_prop_images();
        }

        let name = if transitioning {
            "tick_transition"
        } else {
            "tick_idle"
        };
        self.perf.record(name, tick_start.elapsed());
        self.perf.report(Instant::now());
    }

    pub fn prepare(&mut self, gpu: &Gpu, w: u32, h: u32) {
        self.msg.prepare(gpu, &mut self.engine, w, h);
    }

        pub fn build_items(&self, win_w: u32, win_h: u32) -> (Vec<DrawItem<'_>>, Clip) {
        self.build_items_masked(win_w, win_h, LayerMask::ALL)
    }

    pub fn build_items_masked(
        &self,
        win_w: u32,
        win_h: u32,
        mask: LayerMask,
    ) -> (Vec<DrawItem<'_>>, Clip) {
        self.build_items_output(win_w, win_h, mask, false)
    }

    pub fn build_items_output(
        &self,
        win_w: u32,
        win_h: u32,
        mask: LayerMask,
        instant: bool,
    ) -> (Vec<DrawItem<'_>>, Clip) {
        let ctx = RenderCtx {
            out: self.out,
            cur: &self.cur,
            old: if instant { &None } else { &self.old },
            images: &self.images,
            bg: &self.bg,
            bg_media: self.bg_media.as_ref(),
            bg_old: &self.bg_old,
            bg_visible: self.bg_visible,
            live: &self.live,
            msg: &self.msg,
            props: &self.props,
            prop_images: &self.prop_images,
            builds: !instant,
        };
        build_items(&ctx, win_w, win_h, mask)
    }
    
    fn sync_live(&mut self) {
        let mut want: HashSet<String> = HashSet::new();
        let mut slides: Vec<&SlideState> = vec![&self.cur];
        if let Some(o) = &self.old {
            slides.push(&o.st);
        }
        for st in slides {
            if let Some(s) = &st.slide {
                for l in &s.layers {
                    if l.kind == "input" {
                        if let Some(n) = ndi_name(&l.input) {
                            want.insert(n);
                        }
                    }
                }
            }
        }
        let mut bgs: Vec<&Option<Background>> = vec![&self.bg];
        if let Some(o) = &self.bg_old {
            bgs.push(&o.bg);
        }
        for b in bgs.into_iter().flatten() {
            if b.kind == "input" {
                if let Some(n) = ndi_name(&b.input) {
                    want.insert(n);
                }
            }
        }
        self.live.retain(|k, _| want.contains(k));
        for n in want {
            if !self.live.contains_key(&n) {
                self.live.insert(n.clone(), LiveTex::new(&n));
            }
        }
    }

    fn bg_is_live(&self) -> bool {
        self.bg
            .as_ref()
            .filter(|b| b.kind == "input")
            .and_then(|b| ndi_name(&b.input))
            .is_some()
    }

    fn bg_ready(&self) -> bool {
        if let Some(n) = self
            .bg
            .as_ref()
            .filter(|b| b.kind == "input")
            .and_then(|b| ndi_name(&b.input))
        {
            return self.live.get(&n).map_or(true, |l| l.tex.is_some());
        }
        self.bg_media.as_ref().map_or(true, |m| m.started())
    }

    pub fn output(&self) -> (u32, u32) {
        self.out
    }

    pub fn layer_active(&self, m: LayerMask) -> bool {
        let video = |s: &SlideState| !s.pool.is_empty() || !s.plain.is_empty();
        if m.has(LayerMask::BACKGROUND)
            && (self.bg_old.is_some() || self.bg_media.is_some() || self.bg_is_live())
        {
            return true;
        }
        if m.has(LayerMask::FOREGROUND)
            && (self.old.is_some()
                || video(&self.cur)
                || self.old.as_ref().map_or(false, |o| video(&o.st))
                || !self.live.is_empty())
                || self.cur.building(Instant::now())
        {
            return true;
        }
        if m.has(LayerMask::PROPS) && self.props.iter().any(|p| p.animating() || video(&p.st)) {
            return true;
        }
        if m.has(LayerMask::MESSAGE) && self.msg.animating() {
            return true;
        }
        false
    }

    pub fn build_step(&mut self) {
        if self.cur.slide.is_some() {
            self.cur.steps.push(Instant::now());
        }
    }    
}
