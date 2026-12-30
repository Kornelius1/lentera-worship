use super::tables::{Tables, control_word, group_end, parse_tables};

const SKIP: [&[u8]; 5] = [
    b"\\*",
    b"\\fonttbl",
    b"\\colortbl",
    b"\\stylesheet",
    b"\\info",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RtfAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RtfStyle {
    pub font_name: Option<String>,
    pub font_size_pt: Option<f32>,
    pub fill: Option<[f32; 4]>,
    pub stroke_color: Option<[f32; 4]>,
    pub stroke_width: Option<f32>,
    pub kerning_pt: Option<f32>,
    pub bold: bool,
    pub italic: bool,
    pub align: RtfAlign,
}

#[derive(Default)]
struct State {
    font: Option<i32>,
    size_half: Option<f32>,
    cf: Option<i32>,
    stroke_c: Option<i32>,
    stroke_w: Option<f32>,
    expand_tw: Option<f32>,
    expand_q: Option<f32>,
    bold: bool,
    italic: bool,
    align: RtfAlign,
}

impl State {
    fn apply(&mut self, word: &[u8], param: Option<i32>) -> bool {
        match word {
            b"f" => self.font = param,
            b"fs" => self.size_half = param.map(|p| p as f32),
            b"cf" => self.cf = param,
            b"b" => self.bold = param.map(|p| p != 0).unwrap_or(true),
            b"i" => self.italic = param.map(|p| p != 0).unwrap_or(true),
            b"ql" | b"pard" => self.align = RtfAlign::Left,
            b"qc" => self.align = RtfAlign::Center,
            b"qr" => self.align = RtfAlign::Right,
            b"qj" => self.align = RtfAlign::Justify,
            b"plain" => {
                self.bold = false;
                self.italic = false;
            }
            b"expndtw" => self.expand_tw = param.map(|p| p as f32),
            b"expnd" => self.expand_q = param.map(|p| p as f32),
            b"strokewidth" => self.stroke_w = param.map(|p| p as f32),
            b"strokec" => self.stroke_c = param,
            b"u" | b"par" | b"line" | b"tab" => return true,
            _ => {}
        }
        false
    }

    fn finish(self, t: &Tables) -> RtfStyle {
        let kerning = self
            .expand_tw
            .map(|v| v / 20.0)
            .or(self.expand_q.map(|v| v / 4.0));
        RtfStyle {
            font_name: self.font.and_then(|i| t.fonts.get(&i).cloned()),
            font_size_pt: self.size_half.map(|v| v / 2.0),
            fill: color_at(t, self.cf),
            stroke_color: color_at(t, self.stroke_c),
            stroke_width: self.stroke_w,
            kerning_pt: kerning,
            bold: self.bold,
            italic: self.italic,
            align: self.align,
        }
    }
}

fn color_at(t: &Tables, idx: Option<i32>) -> Option<[f32; 4]> {
    let i = usize::try_from(idx?).ok()?;
    t.colors.get(i).copied().flatten()
}

pub(crate) fn parse_rtf_style(s: &[u8]) -> RtfStyle {
    let tables = parse_tables(s);
    let mut state = State::default();
    let mut i = 0usize;
    while i < s.len() {
        match s[i] {
            b'{' => {
                let rest = &s[i + 1..];
                if SKIP.iter().any(|p| rest.starts_with(p)) {
                    i = group_end(s, i);
                } else {
                    i += 1;
                }
            }
            b'}' | b'\r' | b'\n' => i += 1,
            b'\\' => {
                i += 1;
                if i >= s.len() || !s[i].is_ascii_alphabetic() {
                    break;
                }
                let (word, param) = control_word(s, &mut i);
                if state.apply(word, param) {
                    break;
                }
            }
            _ => break,
        }
    }
    state.finish(&tables)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LYRIC: &[u8] = br"{\rtf1\ansi\ansicpg1252\cocoartf2758
\cocoatextscaling0\cocoaplatform0{\fonttbl\f0\fnil\fcharset0 Gotham-Medium;}
{\colortbl;\red255\green255\blue255;\red3\green3\blue3;}
{\*\expandedcolortbl;;\csgenericrgb\c1176\c1176\c1176;}
\pard\tx560\tx1120\tx1680\tx2240\tx2800\tx3360\tx3920\tx4480\tx5040\tx5600\tx6160\tx6720\pardirnatural\qc\partightenfactor0
\f0\fs180 \cf1 \kerning1\expnd8\expndtw40
\outl0\strokewidth-10 \strokec2 I could use some help\
\'92cause I don\'92t like what I see here\
see here}";

    const BLANK: &[u8] = br"{\rtf1\ansi\ansicpg1252\cocoartf2758
\cocoatextscaling0\cocoaplatform0{\fonttbl}
{\colortbl;\red255\green255\blue255;}
{\*\expandedcolortbl;;}}";

    #[test]
    fn reads_lyric_style() {
        let s = parse_rtf_style(LYRIC);
        assert_eq!(s.font_name.as_deref(), Some("Gotham-Medium"));
        assert_eq!(s.font_size_pt, Some(90.0));
        assert_eq!(s.fill, Some([1.0, 1.0, 1.0, 1.0]));
        assert_eq!(
            s.stroke_color,
            Some([3.0 / 255.0, 3.0 / 255.0, 3.0 / 255.0, 1.0])
        );
        assert_eq!(s.stroke_width, Some(-10.0));
        assert_eq!(s.kerning_pt, Some(2.0));
        assert_eq!(s.align, RtfAlign::Center);
        assert!(!s.bold && !s.italic);
    }

    #[test]
    fn blank_element_has_no_style() {
        let s = parse_rtf_style(BLANK);
        assert_eq!(s.font_name, None);
        assert_eq!(s.font_size_pt, None);
        assert_eq!(s.fill, None);
    }

    #[test]
    fn bold_and_italic_flags() {
        let s = parse_rtf_style(br"{\rtf1\b\i Teks}");
        assert!(s.bold && s.italic);
        let s = parse_rtf_style(br"{\rtf1\b\b0 Teks}");
        assert!(!s.bold);
    }
}
