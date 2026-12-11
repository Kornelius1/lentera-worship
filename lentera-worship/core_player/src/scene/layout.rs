use std::collections::HashMap;
use std::time::Instant;

use crate::assets::Asset;
use crate::message::Clip;
use crate::protocol::{Background, Layer};
use crate::renderer::{DrawItem, Gpu, ImageTex, Kind};

use super::media::RgbaLayer;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum FxKind {
    Cut,
    Fade,
    Zoom,
    Slide,
    Wipe,
    Dip,
    Blur,
}

pub(crate) fn fx_kind(name: &str) -> FxKind {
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

pub(crate) type Curve = (f32, f32, f32, f32);

pub(crate) const EASE_IO: Curve = (0.65, 0.0, 0.35, 1.0);
pub(crate) const EASE_OUT: Curve = (0.22, 1.0, 0.36, 1.0);
pub(crate) const EASE_IN: Curve = (0.64, 0.0, 0.78, 0.0);
pub(crate) const EASE_STD: Curve = (0.25, 0.1, 0.25, 1.0);
pub(crate) const EASE_FADE: Curve = (0.4, 0.0, 0.2, 1.0);

pub(crate) fn ease(c: Curve, t: f32) -> f32 {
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
pub(crate) struct Look {
    pub(crate) op: f32,
    pub(crate) sc: f32,
    pub(crate) tx: f32,
    pub(crate) reveal: f32,
    pub(crate) blur: f32,
}

pub(crate) const FULL: Look = Look {
    op: 1.0,
    sc: 1.0,
    tx: 0.0,
    reveal: 1.0,
    blur: 0.0,
};

fn look_in(kind: FxKind, p: f32, ow: f32) -> Look {
    match kind {
        FxKind::Fade => Look {
            op: ease(EASE_FADE, p),
            ..FULL
        },
        FxKind::Zoom => {
            let e = ease(EASE_OUT, p);
            Look {
                op: e,
                sc: 1.2 + (1.0 - 1.2) * e,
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
            let e = ease(EASE_FADE, p);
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
            op: 1.0 - ease(EASE_FADE, p),
            ..FULL
        },
        FxKind::Zoom => {
            let e = ease(EASE_IN, p);
            Look {
                op: 1.0 - e,
                sc: 1.0 + (0.88 - 1.0) * e,
                ..FULL
            }
        }
        FxKind::Slide => {
            let e = ease(EASE_FADE, p);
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

pub(crate) fn fx_looks(
    kind: FxKind,
    p: f32,
    ow: f32,
    text_only: bool,
) -> (Option<Look>, Option<Look>, f32) {
    if kind == FxKind::Dip {
        if p < 0.5 {
            (Some(FULL), None, ease(EASE_IN, p * 2.0))
        } else {
            (None, Some(FULL), 1.0 - ease(EASE_OUT, (p - 0.5) * 2.0))
        }
    } else {
        let (po, pn) = if text_only {
            ((p * 1.5).min(1.0), ((p - 0.33) * 1.5).max(0.0))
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

pub(crate) fn anim_p(start: Option<Instant>, ms: u32, now: Instant) -> f32 {
    match start {
        Some(s) => {
            (now.duration_since(s).as_secs_f32() * 1000.0 / ms.max(1) as f32).clamp(0.0, 1.0)
        }
        None => 0.0,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Fit {
    Stretch,
    Contain,
    Cover,
}

#[derive(Clone, Copy)]
pub(crate) struct Geo {
    pub(crate) ow: f32,
    pub(crate) oh: f32,
    pub(crate) ww: f32,
    pub(crate) wh: f32,
    pub(crate) s: f32,
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    pub(crate) scissor: Clip,
}

pub(crate) fn to_ndc(g: &Geo, l: &Look, x: f32, y: f32) -> [f32; 2] {
    let x2 = (x - g.ow / 2.0) * l.sc + g.ow / 2.0 + l.tx;
    let y2 = (y - g.oh / 2.0) * l.sc + g.oh / 2.0;
    [
        (g.ox + x2 * g.s) / g.ww * 2.0 - 1.0,
        1.0 - (g.oy + y2 * g.s) / g.wh * 2.0,
    ]
}

pub(crate) fn clip_for(g: &Geo, l: &Look) -> Option<Clip> {
    if l.reveal >= 0.999 {
        return None;
    }
    let (sx, sy, sw, sh) = g.scissor;
    Some((sx, sy, ((sw as f32 * l.reveal) as u32).max(1), sh))
}

pub(crate) fn apply_blur(items: &mut [DrawItem<'_>], g: &Geo, px: f32) {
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

pub(crate) fn push_veil<'a>(items: &mut Vec<DrawItem<'a>>, g: &Geo, a: f32) {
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

pub(crate) fn premul(c: [f32; 4], opacity: f32) -> [f32; 4] {
    let a = c[3] * opacity.clamp(0.0, 1.0);
    [c[0] * a, c[1] * a, c[2] * a, a]
}

pub(crate) fn fit_box(fit: Fit, b: [f32; 4], v: (f32, f32)) -> ([f32; 4], [f32; 4]) {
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

pub(crate) fn load_image(gpu: &Gpu, path: &str) -> Result<ImageTex, String> {
    let img = image::open(path).map_err(|e| format!("gambar {path}: {e}"))?;
    let img = if img.width() > 4096 || img.height() > 4096 {
        img.resize(4096, 4096, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok(gpu.new_image_tex(rgba.width(), rgba.height(), rgba.as_raw()))
}

pub(crate) fn layer_fit(l: &Layer, rw: f32, rh: f32) -> ([f32; 4], Fit) {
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

pub(crate) enum BgMedia {
    Video(String, super::media::VideoLayer),
    Rgba(String, RgbaLayer),
}

impl BgMedia {
    pub(crate) fn advance(&mut self, gpu: &Gpu, now: Instant) {
        match self {
            BgMedia::Video(_, v) => v.advance(gpu, now),
            BgMedia::Rgba(_, v) => v.advance(gpu, now),
        }
    }

    pub(crate) fn started(&self) -> bool {
        match self {
            BgMedia::Video(_, v) => v.clock.started,
            BgMedia::Rgba(_, v) => v.clock.started,
        }
    }
}

pub(crate) fn upload_bg_asset(
    gpu: &Gpu,
    bg: &Background,
    asset: Asset,
    images: &mut HashMap<String, ImageTex>,
) -> Option<BgMedia> {
    match asset {
        Asset::Image { w, h, rgba } => {
            let tex = gpu.new_image_tex(w, h, &rgba);
            images.insert(bg.src.clone(), tex);
            None
        }
        Asset::Video {
            info,
            decoder,
            first,
        } => {
            let mut vl = super::media::VideoLayer::from_parts(gpu, &info, decoder, first);
            vl.clock.looping = bg.looped;
            Some(BgMedia::Video(bg.src.clone(), vl))
        }
        Asset::Clip {
            info,
            decoder,
            first,
        } => {
            let mut rl = RgbaLayer::from_parts(gpu, &info, decoder, first);
            rl.clock.looping = bg.looped;
            Some(BgMedia::Rgba(bg.src.clone(), rl))
        }
    }
}
