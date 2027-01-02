use std::collections::HashMap;
use std::time::Instant;

use crate::message::Clip;
use crate::protocol::Background;
use crate::renderer::{DrawItem, ImageTex, Kind};

use super::layout::{
    anim_p, apply_blur, clip_for, fit_box, fx_looks, layer_fit, parse_color, premul, push_veil,
    to_ndc, BgMedia, Fit, FxKind, Geo, Look, FULL,
};
use super::media::{is_gif, ndi_name, LiveTex};
use super::slide::{BgOut, Outgoing, SlideState};
use super::MessageState;
use super::PropEntry;
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LayerMask(u8);

impl LayerMask {
    pub const NONE: Self = Self(0);
    pub const BACKGROUND: Self = Self(1);
    pub const FOREGROUND: Self = Self(2);
    pub const PROPS: Self = Self(4);
    pub const MESSAGE: Self = Self(8);
    pub const ALL: Self = Self(15);

    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
    pub fn from_bits(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    pub fn only(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }    
}

pub(crate) struct RenderCtx<'a> {
    pub(crate) out: (u32, u32),
    pub(crate) cur: &'a SlideState,
    pub(crate) old: &'a Option<Outgoing>,
    pub(crate) images: &'a HashMap<String, ImageTex>,
    pub(crate) bg: &'a Option<Background>,
    pub(crate) bg_media: Option<&'a BgMedia>,
    pub(crate) bg_old: &'a Option<BgOut>,
    pub(crate) bg_visible: bool,
    pub(crate) live: &'a HashMap<String, LiveTex>,
    pub(crate) msg: &'a MessageState,
    pub(crate) props: &'a [PropEntry],
    pub(crate) prop_images: &'a HashMap<String, ImageTex>,
    pub(crate) builds: bool,
}

fn push_background<'a>(ctx: &RenderCtx<'a>, items: &mut Vec<DrawItem<'a>>, g: &Geo, now: Instant) {
    if !ctx.bg_visible {
        return;
    }

    let bg_old: &'a Option<BgOut> = ctx.bg_old;
    match bg_old {
        Some(o) => {
            let p = anim_p(o.start, o.ms, now);
            let (lo, ln, veil) = fx_looks(o.kind, p, g.ow, false);
            let solid = ctx.bg.as_ref().map_or(false, |b| b.opacity >= 0.999);
            let keep = solid && matches!(o.kind, FxKind::Fade | FxKind::Zoom);

            if let Some(mut l) = lo {
                if keep {
                    l.op = 1.0;
                }
                push_bg(ctx, items, g, &o.bg, o.media.as_ref(), l);
            }

            let waiting = o.start.is_none();

            if let Some(l) = ln {
                if !(waiting && o.kind == FxKind::Cut) {
                    push_bg(ctx, items, g, ctx.bg, ctx.bg_media, l);
                }
            }

            if veil > 0.0 {
                push_veil(items, g, veil);
            }
        }
        None => push_bg(ctx, items, g, ctx.bg, ctx.bg_media, FULL),
    }
}

fn push_bg<'a>(
    ctx: &RenderCtx<'a>,
    items: &mut Vec<DrawItem<'a>>,
    g: &Geo,
    bg: &'a Option<Background>,
    media: Option<&'a BgMedia>,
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
    } else if let Some(BgMedia::Video(_, v)) = media.filter(|m| match m {
        BgMedia::Video(src, _) => src == &b.src,
        BgMedia::Rgba(_, _) => false,
    }) {
        let (bx, uv) = fit_box(fit, [0.0, 0.0, g.ow, g.oh], v.size);
        items.push(DrawItem {
            corners: quad(bx),
            uv,
            kind: Kind::Video {
                tex: &v.tex,
                mode: 0,
                opacity,
            },
            clip,
            blur: [0.0, 0.0],
        });
    } else if let Some(BgMedia::Rgba(_, v)) = media.filter(|m| match m {
        BgMedia::Rgba(src, _) => src == &b.src,
        BgMedia::Video(_, _) => false,
    }) {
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
    } else if b.kind == "input" {
        if let Some(t) = ndi_name(&b.input)
            .and_then(|n| ctx.live.get(&n))
            .and_then(|lt| lt.tex.as_ref())
        {
            let (bx, uv) = fit_box(fit, [0.0, 0.0, g.ow, g.oh], t.size);
            items.push(DrawItem {
                corners: quad(bx),
                uv,
                kind: Kind::Live { tex: t, opacity },
                clip,
                blur: [0.0, 0.0],
            });
        }
    } else if b.kind == "image" {
        if let Some(t) = ctx.images.get(&b.src) {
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

pub(crate) fn build_items<'a>(
    ctx: &RenderCtx<'a>,
    win_w: u32,
    win_h: u32,
    mask: LayerMask,
) -> (Vec<DrawItem<'a>>, Clip) {
    let now = Instant::now();
    let ow = ctx.out.0 as f32;
    let oh = ctx.out.1 as f32;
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

        let mut items: Vec<DrawItem<'a>> = Vec::new();
    if mask.has(LayerMask::BACKGROUND) {
        push_background(ctx, &mut items, &g, now);
    }
    if mask.has(LayerMask::FOREGROUND) {
        push_foreground(ctx, &mut items, &g, now);
    }
    if mask.has(LayerMask::PROPS) {
        for p in ctx.props {
            let a = p.alpha(now);
            if a <= 0.001 {
                continue;
            }
            let mut look = FULL;
            look.op = a;
            push_slide(ctx, &mut items, &g, &p.st, ctx.prop_images, look);
        }
    }
    if mask.has(LayerMask::MESSAGE) {
        ctx.msg.push_items(&mut items, win_w, win_h, now);
    }
    (items, scissor)
}

fn push_foreground<'a>(ctx: &RenderCtx<'a>, items: &mut Vec<DrawItem<'a>>, g: &Geo, now: Instant) {
    let old: &'a Option<Outgoing> = ctx.old;
    let cur: &'a SlideState = ctx.cur;
    match old {
        Some(o) => {
            let p = anim_p(o.start, o.ms, now);
            let (lo, ln, veil) = fx_looks(o.kind, p, g.ow, o.text_only);
            if let Some(l) = lo {
                push_slide(ctx, items, g, &o.st, ctx.images, l);
            }
            if let Some(l) = ln {
                push_slide(ctx, items, g, cur, ctx.images, l);
            }
            if veil > 0.0 {
                push_veil(items, g, veil);
            }
        }
        None => push_slide(ctx, items, g, cur, ctx.images, FULL),
    }
}

fn push_slide<'a>(
    ctx: &RenderCtx<'a>,
    items: &mut Vec<DrawItem<'a>>,
    g: &Geo,
    st: &'a SlideState,
    images: &'a HashMap<String, ImageTex>,
    look: Look,
) {
    let live: &'a HashMap<String, LiveTex> = ctx.live;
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
        let build = l.build_in.as_ref().filter(|_| st.built_at.is_some());
        let p = match build {
            Some(b) => match st.build_start(i) {
                None => 0.0,
                Some(t) if ctx.builds && b.effect != "none" => {
                    super::slide::build_progress(Some(t), b.delay, Instant::now())
                }
                Some(_) => 1.0,
            },
            None => 1.0,
        };
        let eased = 1.0 - (1.0 - p).powi(3);
        let lift = match build {
            Some(b) if b.effect == "up" => (1.0 - eased) * 0.06 * slide.height,
            _ => 0.0,
        };
        let ry = l.rect.y / 100.0 * slide.height + lift;
        let rw = l.rect.w / 100.0 * slide.width;
        let rh = l.rect.h / 100.0 * slide.height;
        if rw <= 0.0 || rh <= 0.0 {
            continue;
        }
        let opacity = l.opacity.unwrap_or(1.0).clamp(0.0, 1.0) * look.op * eased;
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
                let Some(key) = st.keys.get(i).and_then(|key| key.as_ref()) else {
                    continue;
                };
                let (bx, fit) = layer_fit(l, rw, rh);
                let (kind, boxed, uv) = if let Some(vl) = st.pool.get(key) {
                    let (boxed, uv) = fit_box(fit, bx, vl.size);
                    let mode = l.alpha_mode.unwrap_or(0) as u32;
                    (Kind::Video { tex: &vl.tex, mode, opacity }, boxed, uv)
                } else if let Some(vl) = st.plain.get(key) {
                    let (boxed, uv) = fit_box(fit, bx, vl.size);
                    (Kind::Image { tex: &vl.tex, opacity }, boxed, uv)
                } else {
                    continue;
                };
                items.push(DrawItem {
                    corners: quad(boxed),
                    uv,
                    kind,
                    clip,
                    blur: [0.0, 0.0],
                });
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
                        .and_then(|p| images.get(p))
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
            "input" => {
                let Some(t) = ndi_name(&l.input)
                    .and_then(|n| live.get(&n))
                    .and_then(|lt| lt.tex.as_ref())
                else {
                    continue;
                };
                let (bx, fit) = layer_fit(l, rw, rh);
                let (boxed, uv) = fit_box(fit, bx, t.size);
                items.push(DrawItem {
                    corners: quad(boxed),
                    uv,
                    kind: Kind::Live { tex: t, opacity },
                    clip,
                    blur: [0.0, 0.0],
                });
            }
            _ => {}
        }
    }
    apply_blur(&mut items[first..], g, look.blur);
}
