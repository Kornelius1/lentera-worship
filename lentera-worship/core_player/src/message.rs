use cosmic_text::Align;

use crate::protocol::Message;
use crate::scene::parse_color;
use crate::text::{Plain, TextEngine};

pub type Clip = (u32, u32, u32, u32);

const MARGIN: f32 = 48.0;

pub enum PartKind {
    Solid([f32; 4]),
    Image { w: u32, h: u32, rgba: Vec<u8> },
}

pub struct Ticker {
    pub pps: f32,
    pub cw: f32,
}

pub struct Part {
    pub kind: PartKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub clip: Option<Clip>,
    pub ticker: Option<Ticker>,
}

fn rrect(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - hx + r;
    let qy = py.abs() - hy + r;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn card_image(
    t: &Plain,
    bw: f32,
    bh: f32,
    padx: f32,
    pady: f32,
    radius: f32,
    text: [f32; 4],
    bg: [f32; 4],
) -> (u32, u32, Vec<u8>) {
    let w = (bw + 2.0 * MARGIN).ceil() as usize;
    let h = (bh + 2.0 * MARGIN).ceil() as usize;
    let cx = MARGIN + bw / 2.0;
    let cy = MARGIN + bh / 2.0;
    let hx = bw / 2.0;
    let hy = bh / 2.0;
    let r = radius.min(hx).min(hy);
    let tx0 = (MARGIN + padx).round() as i32;
    let ty0 = (MARGIN + pady).round() as i32;
    let mut out = vec![0u8; w * h * 4];
    for py in 0..h {
        for px in 0..w {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let sd = rrect(fx - cx, fy - cy, hx, hy, r);
            let sh = rrect(fx - cx, fy - cy - 8.0, hx, hy, r);
            let shadow_a = 0.333 * (1.0 - smooth(-28.0, 28.0, sh));
            let box_a = (0.5 - sd).clamp(0.0, 1.0);
            let mut rgb = [bg[0] * box_a, bg[1] * box_a, bg[2] * box_a];
            let mut a = box_a + shadow_a * (1.0 - box_a);
            let tx = px as i32 - tx0;
            let ty = py as i32 - ty0;
            if tx >= 0 && ty >= 0 && (tx as u32) < t.w && (ty as u32) < t.h {
                let idx = ((ty as u32 * t.w + tx as u32) * 4 + 3) as usize;
                let ta = t.rgba[idx] as f32 / 255.0;
                rgb = [
                    text[0] * ta + rgb[0] * (1.0 - ta),
                    text[1] * ta + rgb[1] * (1.0 - ta),
                    text[2] * ta + rgb[2] * (1.0 - ta),
                ];
                a = ta + a * (1.0 - ta);
            }
            if a > 0.0001 {
                let o = (py * w + px) * 4;
                out[o] = ((rgb[0] / a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out[o + 1] = ((rgb[1] / a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out[o + 2] = ((rgb[2] / a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out[o + 3] = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
    (w as u32, h as u32, out)
}

pub fn build(engine: &mut TextEngine, m: &Message, ww: u32, wh: u32) -> Vec<Part> {
    let w = ww as f32;
    let h = wh as f32;
    let fs = h * m.size / 100.0;
    let mut parts: Vec<Part> = Vec::new();
    if fs < 1.0 {
        return parts;
    }
    let color = m
        .color
        .as_deref()
        .and_then(parse_color)
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let mut bg =
        m.bg.as_deref()
            .and_then(parse_color)
            .unwrap_or([1.0, 1.0, 1.0, 1.0]);
    bg[3] = 1.0;
    let top = m.pos.as_deref() == Some("top");

    match m.mode.as_str() {
        "ticker" | "banner" => {
            let bh = fs * 1.7;
            let by = if top { 0.0 } else { h - bh };
            let cy = by.max(0.0).round() as u32;
            let ch = (bh.round() as u32).max(1).min(wh.saturating_sub(cy)).max(1);
            let clip: Clip = (0, cy, ww, ch);
            parts.push(Part {
                kind: PartKind::Solid(bg),
                x: 0.0,
                y: by,
                w,
                h: bh,
                clip: Some(clip),
                ticker: None,
            });
            if m.mode == "ticker" {
                let line = m.text.replace('\n', " ");
                if let Some(t) = engine.plain(&line, fs, bh, color, None, Align::Left) {
                    let pps = (m.speed.unwrap_or(120.0) * h / 1080.0).max(20.0);
                    parts.push(Part {
                        x: 0.0,
                        y: by,
                        w: t.w as f32,
                        h: t.h as f32,
                        kind: PartKind::Image {
                            w: t.w,
                            h: t.h,
                            rgba: t.rgba,
                        },
                        clip: Some(clip),
                        ticker: Some(Ticker { pps, cw: w }),
                    });
                }
            } else if let Some(t) =
                engine.plain(&m.text, fs, fs * 1.25, color, Some(w * 0.94), Align::Center)
            {
                parts.push(Part {
                    x: w * 0.03,
                    y: by + (bh - t.h as f32) / 2.0,
                    w: t.w as f32,
                    h: t.h as f32,
                    kind: PartKind::Image {
                        w: t.w,
                        h: t.h,
                        rgba: t.rgba,
                    },
                    clip: Some(clip),
                    ticker: None,
                });
            }
        }
        "lower" | "card" => {
            let lower = m.mode == "lower";
            let (maxw, padx, pady) = if lower {
                (w * 0.62, fs, fs * 0.6)
            } else {
                (w * 0.32, fs * 0.8, fs * 0.6)
            };
            let Some(t) = engine.plain(&m.text, fs, fs * 1.25, color, Some(maxw), Align::Left)
            else {
                return parts;
            };
            let bw = t.w as f32 + 2.0 * padx;
            let bh = t.h as f32 + 2.0 * pady;
            let (bx, by) = if lower {
                (w * 0.04, h - h * 0.06 - bh)
            } else {
                (w - w * 0.03 - bw, h * 0.05)
            };
            let (iw, ih, rgba) = card_image(&t, bw, bh, padx, pady, fs * 0.4, color, bg);
            parts.push(Part {
                kind: PartKind::Image { w: iw, h: ih, rgba },
                x: bx - MARGIN,
                y: by - MARGIN,
                w: iw as f32,
                h: ih as f32,
                clip: None,
                ticker: None,
            });
        }
        _ => {
            parts.push(Part {
                kind: PartKind::Solid(bg),
                x: 0.0,
                y: 0.0,
                w,
                h,
                clip: None,
                ticker: None,
            });
            if let Some(t) =
                engine.plain(&m.text, fs, fs * 1.25, color, Some(w * 0.88), Align::Center)
            {
                parts.push(Part {
                    x: w * 0.06,
                    y: (h - t.h as f32) / 2.0,
                    w: t.w as f32,
                    h: t.h as f32,
                    kind: PartKind::Image {
                        w: t.w,
                        h: t.h,
                        rgba: t.rgba,
                    },
                    clip: None,
                    ticker: None,
                });
            }
        }
    }
    parts
}
