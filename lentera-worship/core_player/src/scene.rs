use crate::protocol::{Background, Slide};
use crate::renderer::{DrawItem, Gpu, ImageTex, Kind, VideoTex};
use crate::text::TextEngine;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::TryRecvError;
use std::time::Instant;
use video_core::{Decoder, RgbaDecoder};

#[derive(Clone, Copy)]
enum Fit {
    Stretch,
    Contain,
    Cover,
}

struct VideoLayer {
    tex: VideoTex,
    decoder: Decoder,
    fps: f64,
    started: Option<Instant>,
    pulled: u64,
    size: (f32, f32),
}

impl VideoLayer {
    fn open(gpu: &Gpu, path: &str) -> Result<Self, String> {
        let info = video_core::probe(path)?;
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
            fps: info.fps,
            started: None,
            pulled: 0,
            size: (info.width as f32, info.height as f32),
        })
    }

    fn advance(&mut self, gpu: &Gpu) {
        let due = match self.started {
            Some(t) => (t.elapsed().as_secs_f64() * self.fps) as u64,
            None => 0,
        };
        let mut latest: Option<Vec<u8>> = None;
        while self.pulled <= due {
            match self.decoder.frames.try_recv() {
                Ok(buf) => {
                    self.pulled += 1;
                    if self.started.is_none() {
                        self.started = Some(Instant::now());
                    }
                    if let Some(old) = latest.replace(buf) {
                        self.decoder.give_back(old);
                    }
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        if let Some(buf) = latest {
            gpu.upload(&self.tex, &buf);
            self.decoder.give_back(buf);
        }
    }
}

struct RgbaLayer {
    tex: ImageTex,
    decoder: RgbaDecoder,
    fps: f64,
    started: Option<Instant>,
    pulled: u64,
    size: (f32, f32),
}

impl RgbaLayer {
    fn open(gpu: &Gpu, path: &str) -> Result<Self, String> {
        let info = video_core::probe(path)?;
        let decoder = RgbaDecoder::start(path, &info, 3)?;
        let blank = vec![0u8; info.rgba_bytes()];
        Ok(Self {
            tex: gpu.new_image_tex(info.width, info.height, &blank),
            decoder,
            fps: if info.fps > 0.0 { info.fps } else { 25.0 },
            started: None,
            pulled: 0,
            size: (info.width as f32, info.height as f32),
        })
    }

    fn advance(&mut self, gpu: &Gpu) {
        let due = match self.started {
            Some(t) => (t.elapsed().as_secs_f64() * self.fps) as u64,
            None => 0,
        };
        let mut latest: Option<Vec<u8>> = None;
        while self.pulled <= due {
            match self.decoder.frames.try_recv() {
                Ok(buf) => {
                    self.pulled += 1;
                    if self.started.is_none() {
                        self.started = Some(Instant::now());
                    }
                    if let Some(old) = latest.replace(buf) {
                        self.decoder.give_back(old);
                    }
                }
                Err(_) => break,
            }
        }
        if let Some(buf) = latest {
            gpu.upload_image(&self.tex, &buf);
            self.decoder.give_back(buf);
        }
    }
}

struct TextTex {
    tex: ImageTex,
    y_off: f32,
    h: f32,
}
pub struct Scene {
    out: (u32, u32),
    slide: Option<Slide>,
    keys: Vec<Option<String>>,
    pool: HashMap<String, VideoLayer>,
    bg: Option<Background>,
    bg_visible: bool,
    images: HashMap<String, ImageTex>,
    bg_video: Option<(String, RgbaLayer)>,
    texts: Vec<Option<TextTex>>,
    engine: Option<TextEngine>,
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

fn layer_fit(l: &crate::protocol::Layer, rw: f32, rh: f32) -> ([f32; 4], Fit) {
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

impl Scene {
    pub fn new() -> Self {
        Self {
            out: (1920, 1080),
            slide: None,
            keys: Vec::new(),
            pool: HashMap::new(),
            bg: None,
            bg_visible: true,
            images: HashMap::new(),
            bg_video: None,
            texts: Vec::new(),
            engine: None,
        }
    }

    pub fn set_output(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            self.out = (w, h);
        }
    }

    pub fn set_background(&mut self, gpu: &Gpu, bg: Option<Background>) {
        let mut want_video: Option<String> = None;
        if let Some(b) = &bg {
            let gif = b.src.to_ascii_lowercase().ends_with(".gif");
            match b.kind.as_str() {
                "color" => {}
                "video" => want_video = Some(b.src.clone()),
                "image" if gif => want_video = Some(b.src.clone()),
                "image" => self.ensure_image(gpu, &b.src),
                other => println!("info: latar {other} belum didukung"),
            }
        }
        match want_video {
            Some(p) => {
                let same = matches!(&self.bg_video, Some((k, _)) if *k == p);
                if !same {
                    self.bg_video = None;
                    match RgbaLayer::open(gpu, &p) {
                        Ok(v) => self.bg_video = Some((p, v)),
                        Err(e) => println!("error: {e}"),
                    }
                }
            }
            None => self.bg_video = None,
        }
        self.bg = bg;
        self.prune_images();
    }

    pub fn set_background_visible(&mut self, visible: bool) {
        self.bg_visible = visible;
    }

    pub fn clear_slide(&mut self) {
        self.slide = None;
        self.keys.clear();
        self.pool.clear();
        self.prune_images();
        self.texts.clear();
    }

    pub fn has_video(&self) -> bool {
        !self.pool.is_empty() || self.bg_video.is_some()
    }

    pub fn set_slide(&mut self, gpu: &Gpu, mut slide: Slide) {
        if !(slide.width > 0.0 && slide.height > 0.0) {
            println!("error: ukuran slide tidak valid");
            return;
        }
        slide.layers.sort_by_key(|l| l.z);
        let mut old = std::mem::take(&mut self.pool);
        let mut keys = Vec::with_capacity(slide.layers.len());
        for layer in &slide.layers {
            keys.push(self.prepare(gpu, layer, &mut old));
        }
        self.keys = keys;
        self.slide = Some(slide);
        self.prune_images();
        self.rebuild_text(gpu);
    }

    fn prepare(
        &mut self,
        gpu: &Gpu,
        layer: &crate::protocol::Layer,
        old: &mut HashMap<String, VideoLayer>,
    ) -> Option<String> {
        match layer.kind.as_str() {
            "color" => None,
            "video" => {
                let mode = match layer.alpha_mode {
                    Some(m) if m <= 1 => m,
                    _ => {
                        println!("info: video tanpa alpha belum didukung");
                        return None;
                    }
                };
                if layer.status.as_deref() != Some("OK") {
                    return None;
                }
                let path = layer.path.as_ref()?;
                let base = format!("{path}|{mode}");
                let mut key = base.clone();
                let mut n = 0;
                while self.pool.contains_key(&key) {
                    n += 1;
                    key = format!("{base}#{n}");
                }
                let vl = match old.remove(&key) {
                    Some(v) => v,
                    None => match VideoLayer::open(gpu, path) {
                        Ok(v) => v,
                        Err(e) => {
                            println!("error: {e}");
                            return None;
                        }
                    },
                };
                self.pool.insert(key.clone(), vl);
                Some(key)
            }
            "image" => {
                if let Some(p) = layer.path.as_ref() {
                    self.ensure_image(gpu, p);
                }
                None
            }
            "text" => None,
            other => {
                println!("info: layer {other} belum didukung");
                None
            }
        }
    }

    pub fn advance(&mut self, gpu: &Gpu) {
        if let Some((_, v)) = self.bg_video.as_mut() {
            v.advance(gpu);
        }
        for v in self.pool.values_mut() {
            v.advance(gpu);
        }
    }

    pub fn build_items(&self, win_w: u32, win_h: u32) -> (Vec<DrawItem<'_>>, (u32, u32, u32, u32)) {
        let ow = self.out.0 as f32;
        let oh = self.out.1 as f32;
        let ww = win_w as f32;
        let wh = win_h as f32;
        let s = (ww / ow).min(wh / oh);
        let ox = (ww - ow * s) / 2.0;
        let oy = (wh - oh * s) / 2.0;
        let ndc = move |x: f32, y: f32| -> [f32; 2] {
            [(ox + x * s) / ww * 2.0 - 1.0, 1.0 - (oy + y * s) / wh * 2.0]
        };

        let mut items: Vec<DrawItem<'_>> = Vec::new();

        if self.bg_visible {
            if let Some(b) = &self.bg {
                let full = |bx: [f32; 4]| -> [[f32; 2]; 4] {
                    [
                        ndc(bx[0], bx[1]),
                        ndc(bx[0] + bx[2], bx[1]),
                        ndc(bx[0], bx[1] + bx[3]),
                        ndc(bx[0] + bx[2], bx[1] + bx[3]),
                    ]
                };
                if b.kind == "color" {
                    if let Some(c) = parse_color(&b.src) {
                        items.push(DrawItem {
                            corners: full([0.0, 0.0, ow, oh]),
                            uv: [0.0, 0.0, 1.0, 1.0],
                            kind: Kind::Solid(premul(c, b.opacity)),
                        });
                    }
                } else if let Some((_, v)) = self.bg_video.as_ref().filter(|kv| kv.0 == b.src) {
                    let fit = if b.scale.as_deref() == Some("fit") {
                        Fit::Contain
                    } else {
                        Fit::Cover
                    };
                    let (bx, uv) = fit_box(fit, [0.0, 0.0, ow, oh], v.size);
                    items.push(DrawItem {
                        corners: full(bx),
                        uv,
                        kind: Kind::Image {
                            tex: &v.tex,
                            opacity: b.opacity.clamp(0.0, 1.0),
                        },
                    });
                } else if b.kind == "image" {
                    if let Some(t) = self.images.get(&b.src) {
                        let fit = if b.scale.as_deref() == Some("fit") {
                            Fit::Contain
                        } else {
                            Fit::Cover
                        };
                        let (bx, uv) = fit_box(fit, [0.0, 0.0, ow, oh], t.size);
                        items.push(DrawItem {
                            corners: full(bx),
                            uv,
                            kind: Kind::Image {
                                tex: t,
                                opacity: b.opacity.clamp(0.0, 1.0),
                            },
                        });
                    }
                }
            }
        }

        if let Some(slide) = &self.slide {
            let k = (ow / slide.width).min(oh / slide.height);
            let tx = (ow - slide.width * k) / 2.0;
            let ty = (oh - slide.height * k) / 2.0;
            for (i, l) in slide.layers.iter().enumerate() {
                let rx = l.rect.x / 100.0 * slide.width;
                let ry = l.rect.y / 100.0 * slide.height;
                let rw = l.rect.w / 100.0 * slide.width;
                let rh = l.rect.h / 100.0 * slide.height;
                if rw <= 0.0 || rh <= 0.0 {
                    continue;
                }
                let opacity = l.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
                let angle = -l.rotation.unwrap_or(0.0).to_radians();
                let (sn, cs) = angle.sin_cos();
                let corner = |x: f32, y: f32| -> [f32; 2] {
                    let dx = x - rw / 2.0;
                    let dy = y - rh / 2.0;
                    let lx = dx * cs - dy * sn + rw / 2.0;
                    let ly = dx * sn + dy * cs + rh / 2.0;
                    ndc(tx + (rx + lx) * k, ty + (ry + ly) * k)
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
                            });
                        }
                    }
                    "video" => {
                        let vl = self
                            .keys
                            .get(i)
                            .and_then(|k| k.as_ref())
                            .and_then(|k| self.pool.get(k));
                        let (Some(vl), Some(mode)) = (vl, l.alpha_mode) else {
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
                        });
                    }
                    "image" => {
                        let Some(t) = l.path.as_ref().and_then(|p| self.images.get(p)) else {
                            continue;
                        };
                        let (bx, fit) = layer_fit(l, rw, rh);
                        let (boxed, uv) = fit_box(fit, bx, t.size);
                        items.push(DrawItem {
                            corners: quad(boxed),
                            uv,
                            kind: Kind::Image { tex: t, opacity },
                        });
                    }
                    "text" => {
                        let Some(Some(t)) = self.texts.get(i) else {
                            continue;
                        };
                        items.push(DrawItem {
                            corners: quad([0.0, t.y_off, rw, t.h]),
                            uv: [0.0, 0.0, 1.0, 1.0],
                            kind: Kind::Image {
                                tex: &t.tex,
                                opacity,
                            },
                        });
                    }
                    _ => {}
                }
            }
        }

        let sx = ox.max(0.0).round() as u32;
        let sy = oy.max(0.0).round() as u32;
        let sw = ((ow * s).round() as u32)
            .min(win_w.saturating_sub(sx))
            .max(1);
        let sh = ((oh * s).round() as u32)
            .min(win_h.saturating_sub(sy))
            .max(1);
        (items, (sx, sy, sw, sh))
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
        if let Some(b) = &self.bg {
            if b.kind == "image" {
                used.insert(b.src.clone());
            }
        }
        if let Some(s) = &self.slide {
            for l in &s.layers {
                if l.kind == "image" {
                    if let Some(p) = &l.path {
                        used.insert(p.clone());
                    }
                }
            }
        }
        self.images.retain(|k, _| used.contains(k));
    }

    pub fn rebuild_text(&mut self, gpu: &Gpu) {
        let Some(slide) = self.slide.as_ref() else {
            self.texts.clear();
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
        self.texts = built;
    }
}
