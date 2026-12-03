use std::time::Instant;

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

pub(crate) fn anim_p(start: Option<Instant>, ms: u32, now: Instant) -> f32 {
    match start {
        Some(s) => {
            (now.duration_since(s).as_secs_f32() * 1000.0 / ms.max(1) as f32).clamp(0.0, 1.0)
        }
        None => 0.0,
    }
}