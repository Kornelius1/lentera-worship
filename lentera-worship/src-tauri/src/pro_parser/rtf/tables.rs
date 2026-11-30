use std::collections::HashMap;

pub(super) struct Tables {
    pub fonts: HashMap<i32, String>,
    pub colors: Vec<Option<[f32; 4]>>,
}

pub(super) fn control_word<'a>(s: &'a [u8], i: &mut usize) -> (&'a [u8], Option<i32>) {
    let start = *i;
    while *i < s.len() && s[*i].is_ascii_alphabetic() {
        *i += 1;
    }
    let word = &s[start..*i];
    let num_start = *i;
    if *i < s.len() && s[*i] == b'-' {
        *i += 1;
    }
    while *i < s.len() && s[*i].is_ascii_digit() {
        *i += 1;
    }
    let param = std::str::from_utf8(&s[num_start..*i])
        .ok()
        .and_then(|p| p.parse::<i32>().ok());
    if *i < s.len() && s[*i] == b' ' {
        *i += 1;
    }
    (word, param)
}

pub(super) fn group_end(s: &[u8], open: usize) -> usize {
    let mut depth = 0i32;
    let mut i = open;
    while i < s.len() {
        match s[i] {
            b'\\' => i += 2,
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    s.len()
}

fn find_group(s: &[u8], name: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'\\' => i += 2,
            b'{' => {
                if s[i + 1..].starts_with(name) {
                    return Some((i, group_end(s, i)));
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

fn parse_fonts(s: &[u8]) -> HashMap<i32, String> {
    let mut fonts = HashMap::new();
    let Some((start, end)) = find_group(s, b"\\fonttbl") else {
        return fonts;
    };
    let mut i = start + 1;
    let mut cur: Option<i32> = None;
    let mut name = String::new();
    while i + 1 < end {
        match s[i] {
            b'\\' => {
                i += 1;
                if i < end && s[i].is_ascii_alphabetic() {
                    let (word, param) = control_word(s, &mut i);
                    if word == b"f" {
                        cur = param;
                    }
                } else {
                    i += 1;
                }
            }
            b'{' => i = group_end(s, i),
            b';' => {
                if let Some(idx) = cur.take() {
                    let n = name.trim().to_string();
                    if !n.is_empty() {
                        fonts.insert(idx, n);
                    }
                }
                name.clear();
                i += 1;
            }
            b'\r' | b'\n' => i += 1,
            c => {
                name.push(c as char);
                i += 1;
            }
        }
    }
    fonts
}

fn parse_colors(s: &[u8]) -> Vec<Option<[f32; 4]>> {
    let mut colors = Vec::new();
    let Some((start, end)) = find_group(s, b"\\colortbl") else {
        return colors;
    };
    let mut rgb = [0.0f32; 3];
    let mut seen = false;
    let mut i = start + 1;
    while i + 1 < end {
        match s[i] {
            b'\\' => {
                i += 1;
                if i < end && s[i].is_ascii_alphabetic() {
                    let (word, param) = control_word(s, &mut i);
                    if let Some(v) = param {
                        let v = (v as f32 / 255.0).clamp(0.0, 1.0);
                        match word {
                            b"red" => {
                                rgb[0] = v;
                                seen = true;
                            }
                            b"green" => {
                                rgb[1] = v;
                                seen = true;
                            }
                            b"blue" => {
                                rgb[2] = v;
                                seen = true;
                            }
                            _ => {}
                        }
                    }
                } else {
                    i += 1;
                }
            }
            b';' => {
                colors.push(if seen {
                    Some([rgb[0], rgb[1], rgb[2], 1.0])
                } else {
                    None
                });
                rgb = [0.0; 3];
                seen = false;
                i += 1;
            }
            _ => i += 1,
        }
    }
    colors
}

pub(super) fn parse_tables(s: &[u8]) -> Tables {
    Tables {
        fonts: parse_fonts(s),
        colors: parse_colors(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &[u8] = br"{\rtf0\ansi\ansicpg1252\cocoartf2758{\fonttbl\f0\fnil\fcharset0 Gotham-Medium;\f1\fswiss\fcharset0 Helvetica;}{\colortbl;\red255\green255\blue255;\red3\green3\blue3;}{\*\expandedcolortbl;;\csgenericrgb\c1176\c1176\c1176;}\f0 teks}";

    #[test]
    fn reads_font_table() {
        let t = parse_tables(HEAD);
        assert_eq!(t.fonts.get(&0).map(String::as_str), Some("Gotham-Medium"));
        assert_eq!(t.fonts.get(&1).map(String::as_str), Some("Helvetica"));
    }

    #[test]
    fn reads_color_table() {
        let t = parse_tables(HEAD);
        assert_eq!(t.colors.len(), 3);
        assert_eq!(t.colors[0], None);
        assert_eq!(t.colors[1], Some([1.0, 1.0, 1.0, 1.0]));
        assert_eq!(
            t.colors[2],
            Some([3.0 / 255.0, 3.0 / 255.0, 3.0 / 255.0, 1.0])
        );
    }

    #[test]
    fn empty_font_table_is_empty() {
        let t = parse_tables(br"{\rtf0{\fonttbl}{\colortbl;\red255\green255\blue255;}}");
        assert!(t.fonts.is_empty());
        assert_eq!(t.colors.len(), 2);
    }
}
