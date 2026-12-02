use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use video_core::{Decoder, RgbaDecoder};

use crate::assets::Asset;
use crate::message::{self, Clip, PartKind};
use crate::ndi::Live;
use crate::protocol::{Background, Layer, Message, Slide, Transition};
use crate::renderer::{DrawItem, Gpu, ImageTex, Kind, VideoTex};
use crate::text::TextEngine;

pub static PULLED: AtomicU32 = AtomicU32::new(0);
pub static STARVED: AtomicU32 = AtomicU32::new(0);

fn ndi_name(input: &Option<serde_json::Value>) -> Option<String> {
    let n = input.as_ref()?.get("ndi")?.as_str()?.trim();
    if n.is_empty() {
        None
    } else {
        Some(n.to_string())
    }
}

struct LiveTex {
    live: Live,
    tex: Option<ImageTex>,
}

impl LiveTex {
    fn new(name: &str) -> Self {
        Self {
            live: Live::open(name),
            tex: None,
        }
    }

    fn tick(&mut self, gpu: &Gpu) {
        let Some(f) = self.live.take() else {
            return;
        };
        let stale = match &self.tex {
            Some(t) => t.size != (f.w as f32, f.h as f32),
            None => true,
        };
        if stale {
            self.tex = Some(gpu.new_live_tex(f.w, f.h));
        }
        if let Some(t) = &self.tex {
            gpu.upload_image(t, &f.bgra);
        }
        self.live.give_back(f.bgra);
    }
}

#[derive(Clone, Copy)]
enum Fit {
    Stretch,
    Contain,
    Cover,
}

struct Clock {
    fps: f64,
    duration: f64,
    origin: f64,
    elapsed: f64,
    last: Instant,
    started: bool,
    pulled: u64,
    playing: bool,
    rate: f64,
    looping: bool,
}

impl Clock {
    fn new(fps: f64, duration: f64) -> Self {
        Self {
            fps: if fps > 0.0 { fps } else { 25.0 },
            duration,
            origin: 0.0,
            elapsed: 0.0,
            last: Instant::now(),
            started: false,
            pulled: 0,
            playing: true,
            rate: 1.0,
            looping: true,
        }
    }

    fn reset(&mut self, origin: f64) {
        self.origin = origin;
        self.elapsed = 0.0;
        self.started = false;
        self.pulled = 0;
        self.last = Instant::now();
    }

    fn end_gap(&self) -> f64 {
        (self.duration - self.origin).max(0.0)
    }

    fn ended(&self) -> bool {
        !self.looping && self.duration > 0.0 && self.elapsed >= self.end_gap()
    }

    fn mark_started(&mut self, now: Instant) {
        if !self.started {
            self.started = true;
            self.last = now;
        }
    }

    fn due(&mut self, now: Instant) -> u64 {
        let dt = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        if self.started && self.playing {
            self.elapsed += dt * self.rate;
        }
        if !self.looping && self.duration > 0.0 {
            let end = self.end_gap();
            if self.elapsed >= end {
                self.elapsed = end;
            }
            let last = ((end * self.fps).round() as u64).saturating_sub(1);
            return ((self.elapsed * self.fps) as u64).min(last);
        }
        (self.elapsed * self.fps) as u64
    }

    fn position(&self) -> f64 {
        let t = self.origin + self.elapsed;
        if self.duration > 0.0 {
            if self.looping {
                t % self.duration
            } else {
                t.min(self.duration)
            }
        } else {
            t
        }
    }
}

trait Playable {
    fn clock(&self) -> &Clock;
    fn clock_mut(&mut self) -> &mut Clock;
    fn restart_at(&mut self, secs: f64);
}

fn resume(c: &mut dyn Playable) {
    if c.clock().ended() {
        c.restart_at(0.0);
    }
    c.clock_mut().playing = true;
}

fn seek_to(c: &mut dyn Playable, secs: f64) {
    let d = c.clock().duration;
    let max = if d > 0.0 {
        (d - 1.0 / c.clock().fps).max(0.0)
    } else {
        secs.max(0.0)
    };
    c.restart_at(secs.clamp(0.0, max));
}

fn apply_transport(c: &mut dyn Playable, action: &str, value: f64) {
    match action {
        "play" => resume(c),
        "pause" => c.clock_mut().playing = false,
        "restart" => {
            c.restart_at(0.0);
            c.clock_mut().playing = true;
        }
        "seek" => seek_to(c, value),
        "loop" => c.clock_mut().looping = value != 0.0,
        "rate" => c.clock_mut().rate = value.clamp(0.25, 4.0),
        _ => {}
    }
}

struct VideoLayer {
    tex: VideoTex,
    decoder: Decoder,
    path: String,
    clock: Clock,
    size: (f32, f32),
    info: video_core::ClipInfo,
}

impl VideoLayer {
    fn open(gpu: &Gpu, path: &str) -> Result<Self, String> {
        let info = video_core::probe(path)?;
        println!(
            "info: klip {}x{} @ {:.2} fps, {}, {}",
            info.width, info.height, info.fps, info.codec, info.pix_fmt
        );
        if info.pix_fmt != video_core::SUPPORTED_PIX_FMT {
            return Err(format!(
                "format piksel {} belum didukung, butuh {}",
                info.pix_fmt,
                video_core::SUPPORTED_PIX_FMT
            ));
        }
        let decoder = Decoder::start(path, &info, 4)?;
        Ok(Self {
            tex: gpu.new_video_tex(info.width, info.height),
            decoder,
            path: path.to_string(),
            clock: Clock::new(info.fps, info.duration),
            size: (info.width as f32, info.height as f32),
            info,
        })
    }

    fn advance(&mut self, gpu: &Gpu) {
        let now = Instant::now();
        let due = self.clock.due(now);
        let mut latest: Option<Vec<u8>> = None;
        while self.clock.pulled <= due {
            match self.decoder.frames.try_recv() {
                Ok(buf) => {
                    PULLED.fetch_add(1, AtomicOrdering::Relaxed);
                    self.clock.pulled += 1;
                    self.clock.mark_started(now);
                    if let Some(old) = latest.replace(buf) {
                        self.decoder.give_back(old);
                    }
                }
                Err(TryRecvError::Empty) => {
                    if self.clock.started {
                        STARVED.fetch_add(1, AtomicOrdering::Relaxed);
                    }
                    break;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }
        if let Some(buf) = latest {
            gpu.upload(&self.tex, &buf);
            self.decoder.give_back(buf);
        }
    }
}

impl Playable for VideoLayer {
    fn clock(&self) -> &Clock {
        &self.clock
    }

    fn clock_mut(&mut self) -> &mut Clock {
        &mut self.clock
    }

    fn restart_at(&mut self, secs: f64) {
        match Decoder::start_at(&self.path, &self.info, 4, secs) {
            Ok(d) => {
                self.decoder = d;
                self.clock.reset(secs);
            }
            Err(e) => println!("error: {e}"),
        }
    }
}

struct RgbaLayer {
    tex: ImageTex,
    decoder: RgbaDecoder,
    path: String,
    clock: Clock,
    size: (f32, f32),
    info: video_core::ClipInfo,
}

impl RgbaLayer {
    fn open(gpu: &Gpu, path: &str) -> Result<Self, String> {
        let info = video_core::probe(path)?;
        let decoder = RgbaDecoder::start(path, &info, 3)?;
        let blank = vec![0u8; info.rgba_bytes()];
        Ok(Self {
            tex: gpu.new_image_tex(info.width, info.height, &blank),
            decoder,
            path: path.to_string(),
            clock: Clock::new(info.fps, info.duration),
            size: (info.width as f32, info.height as f32),
            info,
        })
    }

    fn advance(&mut self, gpu: &Gpu) {
        let now = Instant::now();
        let due = self.clock.due(now);
        let mut latest: Option<Vec<u8>> = None;
        while self.clock.pulled <= due {
            match self.decoder.frames.try_recv() {
                Ok(buf) => {
                    PULLED.fetch_add(1, AtomicOrdering::Relaxed);
                    self.clock.pulled += 1;
                    self.clock.mark_started(now);
                    if let Some(old) = latest.replace(buf) {
                        self.decoder.give_back(old);
                    }
                }
                Err(TryRecvError::Empty) => {
                    if self.clock.started {
                        STARVED.fetch_add(1, AtomicOrdering::Relaxed);
                    }
                    break;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }
        if let Some(buf) = latest {
            gpu.upload_image(&self.tex, &buf);
            self.decoder.give_back(buf);
        }
    }

    fn from_parts(
        gpu: &Gpu,
        path: &str,
        info: &video_core::ClipInfo,
        decoder: RgbaDecoder,
        first: Option<Vec<u8>>,
    ) -> Self {
        let tex = match &first {
            Some(f) => gpu.new_image_tex(info.width, info.height, f),
            None => gpu.new_image_tex(info.width, info.height, &vec![0u8; info.rgba_bytes()]),
        };
        let got = first.is_some();
        if let Some(f) = first {
            decoder.give_back(f);
        }
        let mut clock = Clock::new(info.fps, info.duration);
        if got {
            clock.started = true;
            clock.pulled = 1;
            clock.last = Instant::now();
        }
        Self {
            tex,
            decoder,
            path: path.to_string(),
            clock,
            size: (info.width as f32, info.height as f32),
            info: info.clone(),
        }
    }
}

impl Playable for RgbaLayer {
    fn clock(&self) -> &Clock {
        &self.clock
    }

    fn clock_mut(&mut self) -> &mut Clock {
        &mut self.clock
    }

    fn restart_at(&mut self, secs: f64) {
        match RgbaDecoder::start_at(&self.path, &self.info, 3, secs) {
            Ok(d) => {
                self.decoder = d;
                self.clock.reset(secs);
            }
            Err(e) => println!("error: {e}"),
        }
    }
}

pub struct TransportStatus {
    pub n: usize,
    pub t: f64,
    pub d: f64,
    pub playing: bool,
    pub looping: bool,
    pub rate: f64,
}

fn is_gif(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".gif")
}

struct TextTex {
    tex: ImageTex,
    y_off: f32,
    h: f32,
}

struct MsgPart {
    part: message::Part,
    tex: Option<ImageTex>,
}

#[derive(Default)]
struct SlideState {
    slide: Option<Slide>,
    keys: Vec<Option<String>>,
    pool: HashMap<String, VideoLayer>,
    plain: HashMap<String, RgbaLayer>,
    texts: Vec<Option<TextTex>>,
}

impl SlideState {
    fn has_media(&self) -> bool {
        match &self.slide {
            Some(s) => s.layers.iter().any(|l| {
                l.kind == "image"
                    || l.kind == "input"
                    || (l.kind == "video" && l.alpha_mode.is_none())
            }),
            None => false,
        }
    }

    fn ready(&self) -> bool {
        self.pool.values().all(|v| v.clock.started) && self.plain.values().all(|v| v.clock.started)
    }

    fn advance(&mut self, gpu: &Gpu) {
        for v in self.pool.values_mut() {
            v.advance(gpu);
        }
        for v in self.plain.values_mut() {
            v.advance(gpu);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum FxKind {
    Cut,
    Fade,
    Zoom,
    Slide,
    Wipe,
    Dip,
    Blur,
}

fn fx_kind(name: &str) -> FxKind {
    match name {
        "fade" => FxKind::Fade,
        "blur" => FxKind::Blur,
        "zoom" => FxKind::Zoom,
        "slide" => FxKind::Slide,
        "wipe" => FxKind::Wipe,
        "dip" => FxKind::Dip,
        _ => FxKind::Cut,
    }
}

struct Outgoing {
    st: SlideState,
    queued: Instant,
    start: Option<Instant>,
    kind: FxKind,
    ms: u32,
    text_only: bool,
}

struct BgOut {
    bg: Option<Background>,
    video: Option<(String, RgbaLayer)>,
    queued: Instant,
    start: Option<Instant>,
    kind: FxKind,
    ms: u32,
}

type Curve = (f32, f32, f32, f32);

const EASE_IO: Curve = (0.65, 0.0, 0.35, 1.0);
const EASE_OUT: Curve = (0.22, 1.0, 0.36, 1.0);
const EASE_IN: Curve = (0.64, 0.0, 0.78, 0.0);
const EASE_STD: Curve = (0.25, 0.1, 0.25, 1.0);

fn ease(c: Curve, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let cx = 3.0 * c.0;
    let bx = 3.0 * (c.2 - c.0) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * c.1;
    let by = 3.0 * (c.3 - c.1) - cy;
    let ay = 1.0 - cy - by;
    let mut u = t;
    for _ in 0..8 {
        let x = ((ax * u + bx) * u + cx) * u - t;
        let dx = (3.0 * ax * u + 2.0 * bx) * u + cx;
        if dx.abs() < 1e-6 {
            break;
        }
        u -= x / dx;
    }
    let u = u.clamp(0.0, 1.0);
    ((ay * u + by) * u + cy) * u
}

#[derive(Clone, Copy)]
struct Look {
    op: f32,
    sc: f32,
    tx: f32,
    reveal: f32,
    blur: f32,
}

const FULL: Look = Look {
    op: 1.0,
    sc: 1.0,
    tx: 0.0,
    reveal: 1.0,
    blur: 0.0,
};

fn look_in(kind: FxKind, p: f32, ow: f32) -> Look {
    match kind {
        FxKind::Fade => Look {
            op: ease(EASE_IO, p),
            ..FULL
        },
        FxKind::Zoom => {
            let e = ease(EASE_OUT, p);
            Look {
                op: e,
                sc: 1.08 + (1.0 - 1.08) * e,
                ..FULL
            }
        }
        FxKind::Slide => {
            let e = ease(EASE_OUT, p);
            Look {
                tx: (1.0 - e) * ow,
                ..FULL
            }
        }
        FxKind::Wipe => Look {
            reveal: ease(EASE_IO, p),
            ..FULL
        },
        FxKind::Blur => {
            let e = ease(EASE_OUT, p);
            Look {
                op: e,
                blur: 14.0 * (1.0 - e),
                ..FULL
            }
        }
        _ => FULL,
    }
}

fn look_out(kind: FxKind, p: f32, ow: f32) -> Look {
    match kind {
        FxKind::Fade => Look {
            op: 1.0 - ease(EASE_IO, p),
            ..FULL
        },
        FxKind::Zoom => {
            let e = ease(EASE_IN, p);
            Look {
                op: 1.0 - e,
                sc: 1.0 + (0.96 - 1.0) * e,
                ..FULL
            }
        }
        FxKind::Slide => {
            let e = ease(EASE_OUT, p);
            Look {
                op: 1.0 - 0.6 * e,
                tx: -0.3 * ow * e,
                ..FULL
            }
        }
        FxKind::Blur => {
            let e = ease(EASE_IN, p);
            Look {
                op: 1.0 - e,
                blur: 14.0 * e,
                ..FULL
            }
        }
        _ => FULL,
    }
}

fn fx_looks(kind: FxKind, p: f32, ow: f32, text_only: bool) -> (Option<Look>, Option<Look>, f32) {
    if kind == FxKind::Dip {
        if p < 0.5 {
            (Some(FULL), None, ease(EASE_IN, p * 2.0))
        } else {
            (None, Some(FULL), 1.0 - ease(EASE_OUT, (p - 0.5) * 2.0))
        }
    } else {
        let (po, pn) = if text_only {
            ((p * 2.0).min(1.0), ((p - 0.5) * 2.0).max(0.0))
        } else {
            (p, p)
        };
        (
            Some(look_out(kind, po, ow)),
            Some(look_in(kind, pn, ow)),
            0.0,
        )
    }
}

fn anim_p(start: Option<Instant>, ms: u32, now: Instant) -> f32 {
    match start {
        Some(s) => {
            (now.duration_since(s).as_secs_f32() * 1000.0 / ms.max(1) as f32).clamp(0.0, 1.0)
        }
        None => 0.0,
    }
}

#[derive(Clone, Copy)]
struct Geo {
    ow: f32,
    oh: f32,
    ww: f32,
    wh: f32,
    s: f32,
    ox: f32,
    oy: f32,
    scissor: Clip,
}

fn to_ndc(g: &Geo, l: &Look, x: f32, y: f32) -> [f32; 2] {
    let x2 = (x - g.ow / 2.0) * l.sc + g.ow / 2.0 + l.tx;
    let y2 = (y - g.oh / 2.0) * l.sc + g.oh / 2.0;
    [
        (g.ox + x2 * g.s) / g.ww * 2.0 - 1.0,
        1.0 - (g.oy + y2 * g.s) / g.wh * 2.0,
    ]
}

fn clip_for(g: &Geo, l: &Look) -> Option<Clip> {
    if l.reveal >= 0.999 {
        return None;
    }
    let (sx, sy, sw, sh) = g.scissor;
    Some((sx, sy, ((sw as f32 * l.reveal) as u32).max(1), sh))
}

fn apply_blur(items: &mut [DrawItem<'_>], g: &Geo, px: f32) {
    if px <= 0.0 {
        return;
    }
    let r = px * g.s * 1.5;
    for it in items {
        let dx = (it.corners[1][0] - it.corners[0][0]) * g.ww / 2.0;
        let dy = (it.corners[1][1] - it.corners[0][1]) * g.wh / 2.0;
        let ex = (it.corners[2][0] - it.corners[0][0]) * g.ww / 2.0;
        let ey = (it.corners[2][1] - it.corners[0][1]) * g.wh / 2.0;
        let w = (dx * dx + dy * dy).sqrt().max(1.0);
        let h = (ex * ex + ey * ey).sqrt().max(1.0);
        let uw = (it.uv[2] - it.uv[0]).abs();
        let uh = (it.uv[3] - it.uv[1]).abs();
        it.blur = [r / w * uw, r / h * uh];
    }
}

fn push_veil<'a>(items: &mut Vec<DrawItem<'a>>, g: &Geo, a: f32) {
    let l = FULL;
    items.push(DrawItem {
        corners: [
            to_ndc(g, &l, 0.0, 0.0),
            to_ndc(g, &l, g.ow, 0.0),
            to_ndc(g, &l, 0.0, g.oh),
            to_ndc(g, &l, g.ow, g.oh),
        ],
        uv: [0.0, 0.0, 1.0, 1.0],
        kind: Kind::Solid([0.0, 0.0, 0.0, a.clamp(0.0, 1.0)]),
        clip: None,
        blur: [0.0, 0.0],
    });
}

pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let s = s.trim().to_ascii_lowercase();
    match s.as_str() {
        "transparent" => return Some([0.0, 0.0, 0.0, 0.0]),
        "black" => return Some([0.0, 0.0, 0.0, 1.0]),
        "white" => return Some([1.0, 1.0, 1.0, 1.0]),
        _ => {}
    }
    if let Some(h) = s.strip_prefix('#') {
        if !h.is_ascii() {
            return None;
        }
        let v: Vec<u8> = match h.len() {
            3 | 4 => h
                .chars()
                .map(|c| c.to_digit(16).map(|d| (d * 17) as u8))
                .collect::<Option<Vec<u8>>>()?,
            6 | 8 => (0..h.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok())
                .collect::<Option<Vec<u8>>>()?,
            _ => return None,
        };
        let a = if v.len() == 4 {
            v[3] as f32 / 255.0
        } else {
            1.0
        };
        return Some([
            v[0] as f32 / 255.0,
            v[1] as f32 / 255.0,
            v[2] as f32 / 255.0,
            a,
        ]);
    }
    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let p: Vec<f32> = inner
        .split(',')
        .map(|x| x.trim().parse::<f32>().ok())
        .collect::<Option<Vec<f32>>>()?;
    if p.len() < 3 {
        return None;
    }
    Some([
        p[0] / 255.0,
        p[1] / 255.0,
        p[2] / 255.0,
        p.get(3).copied().unwrap_or(1.0),
    ])
}

fn premul(c: [f32; 4], opacity: f32) -> [f32; 4] {
    let a = c[3] * opacity.clamp(0.0, 1.0);
    [c[0] * a, c[1] * a, c[2] * a, a]
}

fn fit_box(fit: Fit, b: [f32; 4], v: (f32, f32)) -> ([f32; 4], [f32; 4]) {
    let [bx, by, bw, bh] = b;
    match fit {
        Fit::Stretch => (b, [0.0, 0.0, 1.0, 1.0]),
        Fit::Contain => {
            let sc = (bw / v.0).min(bh / v.1);
            let dw = v.0 * sc;
            let dh = v.1 * sc;
            (
                [bx + (bw - dw) / 2.0, by + (bh - dh) / 2.0, dw, dh],
                [0.0, 0.0, 1.0, 1.0],
            )
        }
        Fit::Cover => {
            let sc = (bw / v.0).max(bh / v.1);
            let fw = (bw / (v.0 * sc)).min(1.0);
            let fh = (bh / (v.1 * sc)).min(1.0);
            let u0 = (1.0 - fw) / 2.0;
            let v0 = (1.0 - fh) / 2.0;
            (b, [u0, v0, u0 + fw, v0 + fh])
        }
    }
}

fn load_image(gpu: &Gpu, path: &str) -> Result<ImageTex, String> {
    let img = image::open(path).map_err(|e| format!("gambar {path}: {e}"))?;
    let img = if img.width() > 4096 || img.height() > 4096 {
        img.resize(4096, 4096, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok(gpu.new_image_tex(rgba.width(), rgba.height(), rgba.as_raw()))
}

fn layer_fit(l: &Layer, rw: f32, rh: f32) -> ([f32; 4], Fit) {
    match &l.inner {
        Some(r) => (
            [
                r.x / 100.0 * rw,
                r.y / 100.0 * rh,
                r.w / 100.0 * rw,
                r.h / 100.0 * rh,
            ],
            Fit::Stretch,
        ),
        None => {
            let fit = match l.scale.as_deref() {
                Some(sc) if sc.contains("STRETCH") => Fit::Stretch,
                Some(sc) if sc.contains("FILL") => Fit::Cover,
                _ => Fit::Contain,
            };
            ([0.0, 0.0, rw, rh], fit)
        }
    }
}

pub struct Scene {
    out: (u32, u32),
    cur: SlideState,
    old: Option<Outgoing>,
    images: HashMap<String, ImageTex>,
    bg: Option<Background>,
    bg_video: Option<(String, RgbaLayer)>,
    bg_old: Option<BgOut>,
    bg_visible: bool,
    engine: Option<TextEngine>,
    trans: Transition,
    msg_cfg: Option<Message>,
    msg_on: bool,
    msg_a0: f32,
    msg_t0: Instant,
    msg_epoch: Instant,
    msg_key: String,
    msg_cache: HashMap<(u32, u32), Vec<MsgPart>>,
    live: HashMap<String, LiveTex>,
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
            bg_video: None,
            bg_old: None,
            bg_visible: true,
            engine: None,
            trans: Transition {
                fg: "fade".to_string(),
                bg: "fade".to_string(),
                ms_fg: 300,
                ms_bg: 300,
            },
            msg_cfg: None,
            msg_on: false,
            msg_a0: 0.0,
            msg_t0: now,
            msg_epoch: now,
            msg_key: String::new(),
            msg_cache: HashMap::new(),
            live: HashMap::new(),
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
        self.prune_images();
    }

    pub fn has_video(&self) -> bool {
        !self.cur.pool.is_empty()
            || !self.cur.plain.is_empty()
            || self
                .old
                .as_ref()
                .map_or(false, |o| !o.st.pool.is_empty() || !o.st.plain.is_empty())
            || self.bg_video.is_some()
            || self.bg_old.as_ref().map_or(false, |o| o.video.is_some())
            || !self.live.is_empty()
    }

    pub fn animating(&self) -> bool {
        if self.old.is_some() || self.bg_old.is_some() {
            return true;
        }
        if let Some(m) = &self.msg_cfg {
            let now = Instant::now();
            if m.mode == "ticker" && (self.msg_on || self.msg_alpha(now) > 0.001) {
                return true;
            }
            return now.duration_since(self.msg_t0) < Duration::from_millis(400);
        }
        false
    }

    fn msg_alpha(&self, now: Instant) -> f32 {
        let t = (now.duration_since(self.msg_t0).as_secs_f32() / 0.35).clamp(0.0, 1.0);
        let target = if self.msg_on { 1.0 } else { 0.0 };
        self.msg_a0 + (target - self.msg_a0) * ease(EASE_STD, t)
    }

    pub fn set_message(&mut self, m: Option<Message>) {
        let now = Instant::now();
        let current = self.msg_alpha(now);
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
                if key != self.msg_key {
                    self.msg_key = key;
                    self.msg_epoch = now;
                }
                self.msg_cfg = Some(m);
                self.msg_cache.clear();
                self.msg_on = true;
            }
            _ => {
                self.msg_on = false;
            }
        }
        self.msg_a0 = current;
        self.msg_t0 = now;
    }

    pub fn same_background(&self, b: &Background) -> bool {
        matches!(&self.bg, Some(c) if c.kind == b.kind && c.src == b.src)
    }

    pub fn set_background(&mut self, gpu: &Gpu, bg: Option<Background>, asset: Option<Asset>) {
        let same = match (&self.bg, &bg) {
            (Some(a), Some(b)) => a.kind == b.kind && a.src == b.src,
            (None, None) => true,
            _ => false,
        };
        if same && asset.is_none() {
            self.bg = bg;
            return;
        }
        let kind = fx_kind(&self.trans.bg);
        let animate =
            self.bg.is_some() && bg.is_some() && kind != FxKind::Cut && self.trans.ms_bg > 0;

        let old_video = self.bg_video.take();
        let mut new_video: Option<(String, RgbaLayer)> = None;
        if let (Some(b), Some(a)) = (&bg, asset) {
            match a {
                Asset::Image { w, h, rgba } => {
                    let tex = gpu.new_image_tex(w, h, &rgba);
                    self.images.insert(b.src.clone(), tex);
                }
                Asset::Clip {
                    info,
                    decoder,
                    first,
                } => {
                    new_video = Some((
                        b.src.clone(),
                        RgbaLayer::from_parts(gpu, &b.src, &info, decoder, first),
                    ));
                }
            }
        }
        self.bg_video = new_video;
        let old_bg = std::mem::replace(&mut self.bg, bg);
        self.bg_old = if animate {
            Some(BgOut {
                bg: old_bg,
                video: old_video,
                queued: Instant::now(),
                start: None,
                kind,
                ms: self.trans.ms_bg,
            })
        } else {
            None
        };
        self.prune_images();
    }

    pub fn set_slide(&mut self, gpu: &Gpu, mut slide: Slide) {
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
            keys.push(self.prepare_layer(
                gpu,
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
        self.prune_images();
    }

    fn prepare_plain(
        gpu: &Gpu,
        layer: &Layer,
        plain: &mut HashMap<String, RgbaLayer>,
        reuse: &mut HashMap<String, RgbaLayer>,
    ) -> Option<String> {
        if matches!(layer.status.as_deref(), Some(s) if s != "OK") {
            return None;
        }
        let path = layer.path.as_ref()?;
        let base = format!("plain|{path}");
        let mut key = base.clone();
        let mut n = 0;
        while plain.contains_key(&key) {
            n += 1;
            key = format!("{base}#{n}");
        }
        let mut rl = match reuse.remove(&key) {
            Some(v) => v,
            None => match RgbaLayer::open(gpu, path) {
                Ok(v) => v,
                Err(e) => {
                    println!("error: {e}");
                    return None;
                }
            },
        };
        rl.clock.looping = layer.looped == Some(true);
        plain.insert(key.clone(), rl);
        Some(key)
    }

    fn prepare_layer(
        &mut self,
        gpu: &Gpu,
        layer: &Layer,
        pool: &mut HashMap<String, VideoLayer>,
        plain: &mut HashMap<String, RgbaLayer>,
        reuse: &mut HashMap<String, VideoLayer>,
        reuse_plain: &mut HashMap<String, RgbaLayer>,
    ) -> Option<String> {
        let gif = layer.kind == "image" && layer.path.as_deref().map_or(false, is_gif);
        match layer.kind.as_str() {
            "color" | "text" => None,
            "video" if layer.alpha_mode.is_none() => {
                Self::prepare_plain(gpu, layer, plain, reuse_plain)
            }
            "video" => {
                let mode = match layer.alpha_mode {
                    Some(m) if m <= 1 => m,
                    _ => return None,
                };
                if layer.status.as_deref() != Some("OK") {
                    return None;
                }
                let path = layer.path.as_ref()?;
                let base = format!("{path}|{mode}");
                let mut key = base.clone();
                let mut n = 0;
                while pool.contains_key(&key) {
                    n += 1;
                    key = format!("{base}#{n}");
                }
                let mut vl = match reuse.remove(&key) {
                    Some(v) => v,
                    None => match VideoLayer::open(gpu, path) {
                        Ok(v) => v,
                        Err(e) => {
                            println!("error: {e}");
                            return None;
                        }
                    },
                };
                vl.clock.looping = layer.looped == Some(true);
                pool.insert(key.clone(), vl);
                Some(key)
            }
            "image" if gif => Self::prepare_plain(gpu, layer, plain, reuse_plain),
            "image" => {
                if let Some(p) = layer.path.as_ref() {
                    self.ensure_image(gpu, p);
                }
                None
            }
            "input" => {
                if ndi_name(&layer.input).is_none() {
                    println!("info: kamera belum didukung di pemutar native");
                }
                None
            }
            other => {
                println!("info: layer {other} belum didukung");
                None
            }
        }
    }

    fn ensure_image(&mut self, gpu: &Gpu, path: &str) {
        if self.images.contains_key(path) {
            return;
        }
        match load_image(gpu, path) {
            Ok(t) => {
                self.images.insert(path.to_string(), t);
            }
            Err(e) => println!("error: {e}"),
        }
    }

    fn prune_images(&mut self) {
        let mut used: HashSet<String> = HashSet::new();
        let mut bgs: Vec<&Option<Background>> = vec![&self.bg];
        if let Some(o) = &self.bg_old {
            bgs.push(&o.bg);
        }
        for b in bgs.into_iter().flatten() {
            if b.kind == "image" {
                used.insert(b.src.clone());
            }
        }
        let mut slides: Vec<&SlideState> = vec![&self.cur];
        if let Some(o) = &self.old {
            slides.push(&o.st);
        }
        for st in slides {
            if let Some(s) = &st.slide {
                for l in &s.layers {
                    if l.kind == "image" {
                        if let Some(p) = &l.path {
                            used.insert(p.clone());
                        }
                    }
                }
            }
        }
        self.images.retain(|k, _| used.contains(k));
    }

    pub fn rebuild_text(&mut self, gpu: &Gpu) {
        let Some(slide) = self.cur.slide.as_ref() else {
            self.cur.texts.clear();
            return;
        };
        let k = (self.out.0 as f32 / slide.width).min(self.out.1 as f32 / slide.height);
        let engine = self.engine.get_or_insert_with(TextEngine::new);
        let mut built: Vec<Option<TextTex>> = Vec::with_capacity(slide.layers.len());
        for l in &slide.layers {
            if l.kind != "text" {
                built.push(None);
                continue;
            }
            let bw = l.rect.w / 100.0 * slide.width;
            let bh = l.rect.h / 100.0 * slide.height;
            if bw <= 0.0 || bh <= 0.0 {
                built.push(None);
                continue;
            }
            built.push(engine.rasterize(l, bw, bh, k).map(|r| TextTex {
                tex: gpu.new_image_tex(r.w, r.h, &r.rgba),
                y_off: r.y_off,
                h: r.h_units,
            }));
        }
        self.cur.texts = built;
    }

    pub fn tick(&mut self, gpu: &Gpu) {
        let now = Instant::now();
        self.cur.advance(gpu);
        if let Some(o) = self.old.as_mut() {
            o.st.advance(gpu);
        }
        if let Some((_, v)) = self.bg_video.as_mut() {
            v.advance(gpu);
        }
        if let Some(o) = self.bg_old.as_mut() {
            if let Some((_, v)) = o.video.as_mut() {
                v.advance(gpu);
            }
        }

        let cur_ready = self.cur.ready();
        if let Some(o) = self.old.as_mut() {
            if o.start.is_none()
                && (cur_ready || now.duration_since(o.queued) >= Duration::from_millis(400))
            {
                o.start = Some(now);
            }
        }
        let bg_ready = self
            .bg_video
            .as_ref()
            .map_or(true, |(_, v)| v.clock.started);
        if let Some(o) = self.bg_old.as_mut() {
            if o.start.is_none()
                && (bg_ready || now.duration_since(o.queued) >= Duration::from_millis(1500))
            {
                o.start = Some(now);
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
            self.prune_images();
        }

        if !self.msg_on && self.msg_cfg.is_some() && self.msg_alpha(now) <= 0.001 {
            self.msg_cfg = None;
            self.msg_cache.clear();
        }
    }

    pub fn prepare(&mut self, gpu: &Gpu, w: u32, h: u32) {
        let now = Instant::now();
        let active = self.msg_cfg.is_some() && (self.msg_on || self.msg_alpha(now) > 0.001);
        if !active || self.msg_cache.contains_key(&(w, h)) {
            return;
        }
        let Some(m) = self.msg_cfg.clone() else {
            return;
        };
        if self.msg_cache.len() >= 3 {
            self.msg_cache.clear();
        }
        let engine = self.engine.get_or_insert_with(TextEngine::new);
        let parts: Vec<MsgPart> = message::build(engine, &m, w, h)
            .into_iter()
            .map(|p| {
                let tex = match &p.kind {
                    PartKind::Image { w, h, rgba } => Some(gpu.new_image_tex(*w, *h, rgba)),
                    PartKind::Solid(_) => None,
                };
                MsgPart { part: p, tex }
            })
            .collect();
        self.msg_cache.insert((w, h), parts);
    }

    pub fn build_items(&self, win_w: u32, win_h: u32) -> (Vec<DrawItem<'_>>, Clip) {
        let now = Instant::now();
        let ow = self.out.0 as f32;
        let oh = self.out.1 as f32;
        let ww = win_w as f32;
        let wh = win_h as f32;
        let s = (ww / ow).min(wh / oh);
        let ox = (ww - ow * s) / 2.0;
        let oy = (wh - oh * s) / 2.0;
        let sx = ox.max(0.0).round() as u32;
        let sy = oy.max(0.0).round() as u32;
        let sw = ((ow * s).round() as u32)
            .min(win_w.saturating_sub(sx))
            .max(1);
        let sh = ((oh * s).round() as u32)
            .min(win_h.saturating_sub(sy))
            .max(1);
        let scissor: Clip = (sx, sy, sw, sh);
        let g = Geo {
            ow,
            oh,
            ww,
            wh,
            s,
            ox,
            oy,
            scissor,
        };

        let mut items: Vec<DrawItem<'_>> = Vec::new();
        self.push_background(&mut items, &g, now);
        self.push_foreground(&mut items, &g, now);
        self.push_message(&mut items, win_w, win_h, now);
        (items, scissor)
    }

    fn push_background<'a>(&'a self, items: &mut Vec<DrawItem<'a>>, g: &Geo, now: Instant) {
        if !self.bg_visible {
            return;
        }
        match &self.bg_old {
            Some(o) => {
                let p = anim_p(o.start, o.ms, now);
                let (lo, ln, veil) = fx_looks(o.kind, p, g.ow, false);
                let solid = self.bg.as_ref().map_or(false, |b| b.opacity >= 0.999);
                let keep = solid && matches!(o.kind, FxKind::Fade | FxKind::Zoom);
                if let Some(mut l) = lo {
                    if keep {
                        l.op = 1.0;
                    }
                    self.push_bg(items, g, &o.bg, o.video.as_ref(), l);
                }
                if let Some(l) = ln {
                    self.push_bg(items, g, &self.bg, self.bg_video.as_ref(), l);
                }
                if veil > 0.0 {
                    push_veil(items, g, veil);
                }
            }
            None => self.push_bg(items, g, &self.bg, self.bg_video.as_ref(), FULL),
        }
    }

    fn push_bg<'a>(
        &'a self,
        items: &mut Vec<DrawItem<'a>>,
        g: &Geo,
        bg: &'a Option<Background>,
        video: Option<&'a (String, RgbaLayer)>,
        look: Look,
    ) {
        let Some(b) = bg else {
            return;
        };
        if look.op <= 0.0 || look.reveal <= 0.0 {
            return;
        }
        let first = items.len();
        let clip = clip_for(g, &look);
        let opacity = b.opacity.clamp(0.0, 1.0) * look.op;
        let quad = |bx: [f32; 4]| -> [[f32; 2]; 4] {
            [
                to_ndc(g, &look, bx[0], bx[1]),
                to_ndc(g, &look, bx[0] + bx[2], bx[1]),
                to_ndc(g, &look, bx[0], bx[1] + bx[3]),
                to_ndc(g, &look, bx[0] + bx[2], bx[1] + bx[3]),
            ]
        };
        let fit = if b.scale.as_deref() == Some("fit") {
            Fit::Contain
        } else {
            Fit::Cover
        };
        if b.kind == "color" {
            if let Some(c) = parse_color(&b.src) {
                items.push(DrawItem {
                    corners: quad([0.0, 0.0, g.ow, g.oh]),
                    uv: [0.0, 0.0, 1.0, 1.0],
                    kind: Kind::Solid(premul(c, opacity)),
                    clip,
                    blur: [0.0, 0.0],
                });
            }
        } else if let Some((_, v)) = video.filter(|kv| kv.0 == b.src) {
            let (bx, uv) = fit_box(fit, [0.0, 0.0, g.ow, g.oh], v.size);
            items.push(DrawItem {
                corners: quad(bx),
                uv,
                kind: Kind::Image {
                    tex: &v.tex,
                    opacity,
                },
                clip,
                blur: [0.0, 0.0],
            });
        } else if b.kind == "image" {
            if let Some(t) = self.images.get(&b.src) {
                let (bx, uv) = fit_box(fit, [0.0, 0.0, g.ow, g.oh], t.size);
                items.push(DrawItem {
                    corners: quad(bx),
                    uv,
                    kind: Kind::Image { tex: t, opacity },
                    clip,
                    blur: [0.0, 0.0],
                });
            }
        }
        apply_blur(&mut items[first..], g, look.blur);
    }

    fn push_foreground<'a>(&'a self, items: &mut Vec<DrawItem<'a>>, g: &Geo, now: Instant) {
        match &self.old {
            Some(o) => {
                let p = anim_p(o.start, o.ms, now);
                let (lo, ln, veil) = fx_looks(o.kind, p, g.ow, o.text_only);
                if let Some(l) = lo {
                    self.push_slide(items, g, &o.st, l);
                }
                if let Some(l) = ln {
                    self.push_slide(items, g, &self.cur, l);
                }
                if veil > 0.0 {
                    push_veil(items, g, veil);
                }
            }
            None => self.push_slide(items, g, &self.cur, FULL),
        }
    }

    fn push_slide<'a>(
        &'a self,
        items: &mut Vec<DrawItem<'a>>,
        g: &Geo,
        st: &'a SlideState,
        look: Look,
    ) {
        let Some(slide) = &st.slide else {
            return;
        };
        if look.op <= 0.0 || look.reveal <= 0.0 {
            return;
        }
        let first = items.len();
        let clip = clip_for(g, &look);
        let k = (g.ow / slide.width).min(g.oh / slide.height);
        let tx = (g.ow - slide.width * k) / 2.0;
        let ty = (g.oh - slide.height * k) / 2.0;
        for (i, l) in slide.layers.iter().enumerate() {
            let rx = l.rect.x / 100.0 * slide.width;
            let ry = l.rect.y / 100.0 * slide.height;
            let rw = l.rect.w / 100.0 * slide.width;
            let rh = l.rect.h / 100.0 * slide.height;
            if rw <= 0.0 || rh <= 0.0 {
                continue;
            }
            let opacity = l.opacity.unwrap_or(1.0).clamp(0.0, 1.0) * look.op;
            let angle = -l.rotation.unwrap_or(0.0).to_radians();
            let (sn, cs) = angle.sin_cos();
            let corner = |x: f32, y: f32| -> [f32; 2] {
                let dx = x - rw / 2.0;
                let dy = y - rh / 2.0;
                let lx = dx * cs - dy * sn + rw / 2.0;
                let ly = dx * sn + dy * cs + rh / 2.0;
                to_ndc(g, &look, tx + (rx + lx) * k, ty + (ry + ly) * k)
            };
            let quad = |b: [f32; 4]| -> [[f32; 2]; 4] {
                [
                    corner(b[0], b[1]),
                    corner(b[0] + b[2], b[1]),
                    corner(b[0], b[1] + b[3]),
                    corner(b[0] + b[2], b[1] + b[3]),
                ]
            };

            match l.kind.as_str() {
                "color" => {
                    if let Some(c) = l.color.as_deref().and_then(parse_color) {
                        items.push(DrawItem {
                            corners: quad([0.0, 0.0, rw, rh]),
                            uv: [0.0, 0.0, 1.0, 1.0],
                            kind: Kind::Solid(premul(c, opacity)),
                            clip,
                            blur: [0.0, 0.0],
                        });
                    }
                }
                "video" => {
                    let key = st.keys.get(i).and_then(|key| key.as_ref());
                    match l.alpha_mode {
                        Some(mode) => {
                            let Some(vl) = key.and_then(|key| st.pool.get(key)) else {
                                continue;
                            };
                            let (bx, fit) = layer_fit(l, rw, rh);
                            let (boxed, uv) = fit_box(fit, bx, vl.size);
                            items.push(DrawItem {
                                corners: quad(boxed),
                                uv,
                                kind: Kind::Video {
                                    tex: &vl.tex,
                                    mode: mode as u32,
                                    opacity,
                                },
                                clip,
                                blur: [0.0, 0.0],
                            });
                        }
                        None => {
                            let Some(vl) = key.and_then(|key| st.plain.get(key)) else {
                                continue;
                            };
                            let (bx, fit) = layer_fit(l, rw, rh);
                            let (boxed, uv) = fit_box(fit, bx, vl.size);
                            items.push(DrawItem {
                                corners: quad(boxed),
                                uv,
                                kind: Kind::Image {
                                    tex: &vl.tex,
                                    opacity,
                                },
                                clip,
                                blur: [0.0, 0.0],
                            });
                        }
                    }
                }
                "image" => {
                    let gif = l.path.as_deref().map_or(false, is_gif);
                    let found = if gif {
                        st.keys
                            .get(i)
                            .and_then(|key| key.as_ref())
                            .and_then(|key| st.plain.get(key))
                            .map(|v| (&v.tex, v.size))
                    } else {
                        l.path
                            .as_ref()
                            .and_then(|p| self.images.get(p))
                            .map(|t| (t, t.size))
                    };
                    let Some((tex, size)) = found else {
                        continue;
                    };
                    let (bx, fit) = layer_fit(l, rw, rh);
                    let (boxed, uv) = fit_box(fit, bx, size);
                    items.push(DrawItem {
                        corners: quad(boxed),
                        uv,
                        kind: Kind::Image { tex, opacity },
                        clip,
                        blur: [0.0, 0.0],
                    });
                }
                "text" => {
                    let Some(Some(t)) = st.texts.get(i) else {
                        continue;
                    };
                    items.push(DrawItem {
                        corners: quad([0.0, t.y_off, rw, t.h]),
                        uv: [0.0, 0.0, 1.0, 1.0],
                        kind: Kind::Image {
                            tex: &t.tex,
                            opacity,
                        },
                        clip,
                        blur: [0.0, 0.0],
                    });
                }
                _ => {}
            }
        }
        apply_blur(&mut items[first..], g, look.blur);
    }

    fn push_message<'a>(
        &'a self,
        items: &mut Vec<DrawItem<'a>>,
        win_w: u32,
        win_h: u32,
        now: Instant,
    ) {
        let a = self.msg_alpha(now);
        if a <= 0.001 {
            return;
        }
        let Some(parts) = self.msg_cache.get(&(win_w, win_h)) else {
            return;
        };
        let ww = win_w as f32;
        let wh = win_h as f32;
        let full: Clip = (0, 0, win_w, win_h);
        let t = now.duration_since(self.msg_epoch).as_secs_f32();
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
    pub fn transport_status(&self) -> Option<TransportStatus> {
        let mut clocks: Vec<&Clock> = Vec::new();
        for v in self.cur.pool.values() {
            clocks.push(&v.clock);
        }
        for v in self.cur.plain.values() {
            clocks.push(&v.clock);
        }
        if let Some((_, v)) = self.bg_video.as_ref() {
            clocks.push(&v.clock);
        }
        let main = clocks.iter().copied().max_by(|a, b| {
            a.duration
                .partial_cmp(&b.duration)
                .unwrap_or(Ordering::Equal)
        })?;
        Some(TransportStatus {
            n: clocks.len(),
            t: main.position(),
            d: main.duration,
            playing: main.playing && !main.ended(),
            looping: main.looping,
            rate: main.rate,
        })
    }

    pub fn transport(&mut self, action: &str, value: f64) {
        let status = self.transport_status();
        let (action, value) = match action {
            "toggle" => (
                if status.as_ref().map_or(false, |s| s.playing) {
                    "pause"
                } else {
                    "play"
                },
                value,
            ),
            "seek_by" => ("seek", status.as_ref().map_or(0.0, |s| s.t) + value),
            other => (other, value),
        };
        for v in self.cur.pool.values_mut() {
            apply_transport(v, action, value);
        }
        for v in self.cur.plain.values_mut() {
            apply_transport(v, action, value);
        }
        if let Some((_, v)) = self.bg_video.as_mut() {
            apply_transport(v, action, value);
        }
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
        self.bg_video
            .as_ref()
            .map_or(true, |(_, v)| v.clock.started)
    }
}
