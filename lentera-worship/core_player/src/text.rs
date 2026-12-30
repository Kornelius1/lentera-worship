use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight,
    Wrap,
};

use crate::protocol::Layer;

pub struct TextRaster {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub y_off: f32,
    pub h_units: f32,
}

pub struct TextEngine {
    fonts: FontSystem,
    swash: SwashCache,
}

enum Fam {
    Named(String),
    Generic(Family<'static>),
}

fn installed(fonts: &FontSystem, name: &str) -> bool {
    fonts
        .db()
        .faces()
        .any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)))
}

fn pick_family(fonts: &FontSystem, css: &str) -> Fam {
    for part in css.split(',') {
        let name = part.trim().trim_matches(|c| c == '"' || c == '\'');
        match name.to_ascii_lowercase().as_str() {
            "" => continue,
            "serif" => return Fam::Generic(Family::Serif),
            "sans-serif" => return Fam::Generic(Family::SansSerif),
            "monospace" => return Fam::Generic(Family::Monospace),
            "cursive" => return Fam::Generic(Family::Cursive),
            "fantasy" => return Fam::Generic(Family::Fantasy),
            _ => {
                if installed(fonts, name) {
                    return Fam::Named(name.to_string());
                }
            }
        }
    }
    Fam::Generic(Family::SansSerif)
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            swash: SwashCache::new(),
        }
    }

    pub fn rasterize(
        &mut self,
        layer: &Layer,
        box_w: f32,
        box_h: f32,
        k: f32,
    ) -> Option<TextRaster> {
        let st = layer.style.clone().unwrap_or_default();
        let size = st.font_size.unwrap_or(54.0).max(1.0);
        let color = st
            .color
            .as_deref()
            .and_then(crate::scene::parse_color)
            .unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let fs = size * k;
        let lh = fs * 1.15;
        let w_px = (box_w * k).ceil().clamp(1.0, 4096.0);
        let box_h_px = (box_h * k).ceil().clamp(1.0, 4096.0);

        let fam = pick_family(
            &self.fonts,
            st.font_family.as_deref().unwrap_or("Arial, sans-serif"),
        );
        let family = match &fam {
            Fam::Named(n) => Family::Name(n.as_str()),
            Fam::Generic(f) => f.clone(),
        };
        let base = Attrs::new()
            .family(family)
            .weight(if st.bold == Some(true) {
                Weight::BOLD
            } else {
                Weight::NORMAL
            })
            .style(if st.italic == Some(true) {
                Style::Italic
            } else {
                Style::Normal
            });
        let sup = base
            .clone()
            .metadata(1)
            .metrics(Metrics::new(fs * 0.55, fs * 0.55 * 1.15));

        let pieces: Vec<(String, bool)> = match &layer.runs {
            Some(r) if !r.is_empty() => r.iter().map(|x| (x.text.clone(), x.sup)).collect(),
            _ => vec![(layer.text.clone().unwrap_or_default(), false)],
        };
        if pieces.iter().all(|p| p.0.trim().is_empty()) {
            return None;
        }
        let align = match st.align.as_deref() {
            Some("left") | Some("start") => Align::Left,
            Some("right") | Some("end") => Align::Right,
            _ => Align::Center,
        };

        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(fs, lh));
        {
            let mut b = buffer.borrow_with(&mut self.fonts);
            b.set_wrap(Wrap::WordOrGlyph);
            b.set_size(Some(w_px), None);
            let spans: Vec<(&str, Attrs)> = pieces
                .iter()
                .map(|(t, s)| (t.as_str(), if *s { sup.clone() } else { base.clone() }))
                .collect();
            b.set_rich_text(spans, &base, Shaping::Advanced, Some(align));
            b.shape_until_scroll(true);
        }

        let mut text_h = 0.0f32;
        for run in buffer.layout_runs() {
            text_h = text_h.max(run.line_top + run.line_height);
        }
        if text_h <= 0.0 {
            return None;
        }
        let tex_h = box_h_px.max(text_h.ceil()).min(4096.0);
        let valign = st.valign.as_deref().unwrap_or("middle");
        let top = match valign {
            "top" => 0.0,
            "bottom" => tex_h - text_h,
            _ => (tex_h - text_h) / 2.0,
        };

        let (w, h) = (w_px as usize, tex_h as usize);
        let mut alpha = vec![0f32; w * h];
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let is_sup = glyph.metadata == 1;
                let raise = if is_sup { fs * 0.3 } else { 0.0 };
                let weight = if is_sup { 0.85 } else { 1.0 };
                let p = glyph.physical((0.0, 0.0), 1.0);
                let base_y = (run.line_y + top - raise).round() as i32;
                self.swash.with_pixels(
                    &mut self.fonts,
                    p.cache_key,
                    Color::rgb(255, 255, 255),
                    |x, y, c| {
                        let px = p.x + x;
                        let py = base_y + p.y + y;
                        if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                            return;
                        }
                        let sa = c.a() as f32 / 255.0 * weight;
                        let i = py as usize * w + px as usize;
                        alpha[i] = sa + alpha[i] * (1.0 - sa);
                    },
                );
            }
        }

        let r = (color[0] * 255.0 + 0.5) as u8;
        let g = (color[1] * 255.0 + 0.5) as u8;
        let bl = (color[2] * 255.0 + 0.5) as u8;
        let mut rgba = vec![0u8; w * h * 4];
        for (i, a) in alpha.iter().enumerate() {
            rgba[i * 4] = r;
            rgba[i * 4 + 1] = g;
            rgba[i * 4 + 2] = bl;
            rgba[i * 4 + 3] = ((a * color[3]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }

        let h_units = tex_h / k;
        let y_off = match valign {
            "top" => 0.0,
            "bottom" => box_h - h_units,
            _ => (box_h - h_units) / 2.0,
        };
        Some(TextRaster {
            w: w as u32,
            h: h as u32,
            rgba,
            y_off,
            h_units,
        })
    }
}

pub struct Plain {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl TextEngine {
    pub fn plain(
        &mut self,
        text: &str,
        fs: f32,
        lh: f32,
        color: [f32; 4],
        max_w: Option<f32>,
        align: Align,
    ) -> Option<Plain> {
        if text.trim().is_empty() {
            return None;
        }
        let left = matches!(align, Align::Left);
        let fam = pick_family(&self.fonts, "Arial, sans-serif");
        let family = match &fam {
            Fam::Named(n) => Family::Name(n.as_str()),
            Fam::Generic(f) => f.clone(),
        };
        let attrs = Attrs::new().family(family).weight(Weight::BOLD);
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(fs, lh));
        {
            let mut b = buffer.borrow_with(&mut self.fonts);
            b.set_wrap(if max_w.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            });
            b.set_size(max_w, None);
            b.set_text(text, &attrs, Shaping::Advanced, Some(align));
            b.shape_until_scroll(true);
        }

        let mut text_w = 0.0f32;
        let mut text_h = 0.0f32;
        for run in buffer.layout_runs() {
            text_w = text_w.max(run.line_w);
            text_h = text_h.max(run.line_top + run.line_height);
        }
        if text_w <= 0.0 || text_h <= 0.0 {
            return None;
        }
        let tex_w = match (left, max_w) {
            (false, Some(mw)) => mw.ceil(),
            _ => text_w.ceil() + 2.0,
        }
        .clamp(1.0, 4096.0);
        let tex_h = text_h.ceil().clamp(1.0, 4096.0);

        let (w, h) = (tex_w as usize, tex_h as usize);
        let mut alpha = vec![0f32; w * h];
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let p = glyph.physical((0.0, 0.0), 1.0);
                let base_y = run.line_y.round() as i32;
                self.swash.with_pixels(
                    &mut self.fonts,
                    p.cache_key,
                    Color::rgb(255, 255, 255),
                    |x, y, c| {
                        let px = p.x + x;
                        let py = base_y + p.y + y;
                        if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                            return;
                        }
                        let sa = c.a() as f32 / 255.0;
                        let i = py as usize * w + px as usize;
                        alpha[i] = sa + alpha[i] * (1.0 - sa);
                    },
                );
            }
        }

        let r = (color[0] * 255.0 + 0.5) as u8;
        let g = (color[1] * 255.0 + 0.5) as u8;
        let bl = (color[2] * 255.0 + 0.5) as u8;
        let mut rgba = vec![0u8; w * h * 4];
        for (i, a) in alpha.iter().enumerate() {
            rgba[i * 4] = r;
            rgba[i * 4 + 1] = g;
            rgba[i * 4 + 2] = bl;
            rgba[i * 4 + 3] = ((a * color[3]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        Some(Plain {
            w: w as u32,
            h: h as u32,
            rgba,
        })
    }
}
