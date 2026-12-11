//! Tipe data keluaran parser (dikirim ke frontend lewat serde).

use serde::Serialize;

/// Persegi dalam persen (0..100).
#[derive(Serialize, Debug, Clone)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Serialize, Debug, Clone)]
pub struct TextShadow {
    pub angle_deg: f32,
    pub offset: f32,
    pub radius: f32,
    pub color: [f32; 4],
    pub opacity: f32,
}

#[derive(Serialize, Debug, Clone)]
pub struct TextStyle {
    pub font_name: Option<String>,
    pub font_size_pt: Option<f32>,
    pub bold: bool,
    pub italic: bool,
    pub fill: Option<[f32; 4]>,
    pub stroke_color: Option<[f32; 4]>,
    pub stroke_width_proto: f32,
    pub stroke_width_rtf: Option<f32>,
    pub shadow: Option<TextShadow>,
    pub kerning_pt: f32,
    pub align: TextAlign,
    pub line_height: f32,
    pub vertical_align_raw: i32,
    pub scale_behavior_raw: i32,
    pub margins: [f32; 4],
}

#[derive(Serialize, Debug, Clone)]
pub struct Layer {
    pub kind: String,
    pub z: usize,
    pub rect: Rect,
    pub rotation: f32,
    pub opacity: f32,
    pub path: Option<String>,
    pub status: Option<String>,
    #[serde(skip)]
    pub rel: Option<String>,
    pub inner: Option<Rect>,
    pub scale: Option<String>,
    pub muted: Option<bool>,
    pub looped: Option<bool>,
    pub stop_on_clear: Option<bool>,
    pub color: Option<String>,
    pub text: Option<String>,
    pub style: Option<TextStyle>,
}

impl Layer {
    pub(super) fn new(kind: &str, z: usize, rect: Rect, rotation: f32, opacity: f32) -> Self {
        Layer {
            kind: kind.into(),
            z,
            rect,
            rotation,
            opacity,
            path: None,
            status: None,
            rel: None,
            inner: None,
            scale: None,
            muted: None,
            looped: None,
            stop_on_clear: None,
            color: None,
            text: None,
            style: None,
        }
    }
}

#[derive(Serialize, Debug)]
pub struct Slide {
    pub slide_number: usize,
    pub content: String,
    pub group_name: String,
    pub group_color: String,
    pub song: String,
    pub background_media: Option<String>,
    pub media_status: Option<String>,
    pub slide_width: f32,
    pub slide_height: f32,
    pub background_color: Option<[f32; 4]>,
    pub layers: Vec<Layer>,
}

#[derive(Serialize, Debug)]
pub struct ParsedPro {
    pub slides: Vec<Slide>,
    pub warnings: Vec<String>,
}
