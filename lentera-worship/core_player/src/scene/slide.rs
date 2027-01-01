use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::protocol::{Background, Layer, Slide};
use crate::renderer::{Gpu, ImageTex};
use crate::text::TextEngine;

use super::layout::{load_image, BgMedia, FxKind};
use super::media::{is_gif, ndi_name, RgbaLayer, TextTex, VideoLayer};

const BUILD_MS: u32 = 500;

pub(crate) fn build_progress(at: Option<Instant>, delay: u32, now: Instant) -> f32 {
    at.map_or(1.0, |t| {
        let ms = now.duration_since(t).as_secs_f32() * 1000.0 - delay as f32;
        (ms / BUILD_MS as f32).clamp(0.0, 1.0)
    })
}


#[derive(Default)]
pub(crate) struct SlideState {
    pub(crate) slide: Option<Slide>,
    pub(crate) keys: Vec<Option<String>>,
    pub(crate) pool: HashMap<String, VideoLayer>,
    pub(crate) plain: HashMap<String, RgbaLayer>,
    pub(crate) texts: Vec<Option<TextTex>>,
    pub(crate) built_at: Option<Instant>,
    pub(crate) steps: Vec<Instant>,
}

impl SlideState {
    pub(crate) fn has_media(&self) -> bool {
        match &self.slide {
            Some(s) => s.layers.iter().any(|l| {
                l.kind == "image"
                    || l.kind == "input"
                    || (l.kind == "video" && l.alpha_mode.is_none())
            }),
            None => false,
        }
    }

    pub(crate) fn ready(&self) -> bool {
        self.pool.values().all(|v| v.clock.started) && self.plain.values().all(|v| v.clock.started)
    }

    pub(crate) fn advance(&mut self, gpu: &Gpu, now: Instant) {
        for v in self.pool.values_mut() {
            v.advance(gpu, now);
        }
        for v in self.plain.values_mut() {
            v.advance(gpu, now);
        }
    }
 
    pub(crate) fn build_start(&self, index: usize) -> Option<Instant> {
        let layers = &self.slide.as_ref()?.layers;
        let build = layers.get(index)?.build_in.as_ref()?;
        if !build.click {
            return self.built_at;
        }
        let order = layers[..index]
            .iter()
            .filter(|l| l.build_in.as_ref().map_or(false, |b| b.click))
            .count();
        self.steps.get(order).copied()
    }

    pub(crate) fn building(&self, now: Instant) -> bool {
        let Some(s) = &self.slide else {
            return false;
        };
        s.layers.iter().enumerate().any(|(i, l)| {
            match (l.build_in.as_ref(), self.build_start(i)) {
                (Some(b), Some(t)) => {
                    now.duration_since(t).as_millis() < (b.delay + BUILD_MS + 50) as u128
                }
                _ => false,
            }
        })
    }
}

pub(crate) struct Outgoing {
    pub(crate) st: SlideState,
    pub(crate) queued: Instant,
    pub(crate) start: Option<Instant>,
    pub(crate) kind: FxKind,
    pub(crate) ms: u32,
    pub(crate) text_only: bool,
}

pub(crate) struct BgOut {
    pub(crate) bg: Option<Background>,
    pub(crate) media: Option<BgMedia>,
    pub(crate) queued: Instant,
    pub(crate) start: Option<Instant>,
    pub(crate) kind: FxKind,
    pub(crate) ms: u32,
}

pub(crate) fn prepare_plain(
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

pub(crate) fn prepare_layer(
    gpu: &Gpu,
    images: &mut HashMap<String, ImageTex>,
    layer: &Layer,
    pool: &mut HashMap<String, VideoLayer>,
    plain: &mut HashMap<String, RgbaLayer>,
    reuse: &mut HashMap<String, VideoLayer>,
    reuse_plain: &mut HashMap<String, RgbaLayer>,
) -> Option<String> {
    let gif = layer.kind == "image" && layer.path.as_deref().map_or(false, is_gif);
    match layer.kind.as_str() {
        "color" | "text" => None,
        "video" if layer.alpha_mode.is_none() => prepare_plain(gpu, layer, plain, reuse_plain),
        "video" => {
            if !matches!(layer.alpha_mode, Some(m) if m <= 2) {
                return None;
            }
            if layer.status.as_deref() != Some("OK") {
                return None;
            }
            let path = layer.path.as_ref()?;
            let base = format!("{path}");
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
                        println!("info: {e}, memakai jalur RGBA");
                        return prepare_plain(gpu, layer, plain, reuse_plain);
                    }
                },
            };
            vl.clock.looping = layer.looped == Some(true);
            pool.insert(key.clone(), vl);
            Some(key)
        }
        "image" if gif => prepare_plain(gpu, layer, plain, reuse_plain),
        "image" => {
            if let Some(p) = layer.path.as_ref() {
                ensure_image(gpu, images, p);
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

pub(crate) fn ensure_image(gpu: &Gpu, images: &mut HashMap<String, ImageTex>, path: &str) {
    if images.contains_key(path) {
        return;
    }
    match load_image(gpu, path) {
        Ok(t) => {
            images.insert(path.to_string(), t);
        }
        Err(e) => println!("error: {e}"),
    }
}

pub(crate) fn prune_images(
    images: &mut HashMap<String, ImageTex>,
    bg: &Option<Background>,
    bg_old: &Option<BgOut>,
    cur: &SlideState,
    old: &Option<Outgoing>,
) {
    let mut used: HashSet<String> = HashSet::new();
    let mut bgs: Vec<&Option<Background>> = vec![bg];
    if let Some(o) = bg_old {
        bgs.push(&o.bg);
    }
    for b in bgs.into_iter().flatten() {
        if b.kind == "image" {
            used.insert(b.src.clone());
        }
    }
    let mut slides: Vec<&SlideState> = vec![cur];
    if let Some(o) = old {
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
    images.retain(|k, _| used.contains(k));
}

pub(crate) fn build_slide_texts(
    gpu: &Gpu,
    engine: &mut Option<TextEngine>,
    slide: &Slide,
    out: (u32, u32),
) -> Vec<Option<TextTex>> {
    let k = (out.0 as f32 / slide.width).min(out.1 as f32 / slide.height);
    let eng = engine.get_or_insert_with(TextEngine::new);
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
        built.push(eng.rasterize(l, bw, bh, k).map(|r| TextTex {
            tex: gpu.new_image_tex(r.w, r.h, &r.rgba),
            y_off: r.y_off,
            h: r.h_units,
        }));
    }
    built
}
