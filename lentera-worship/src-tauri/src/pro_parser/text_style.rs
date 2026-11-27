use super::model::{TextAlign, TextShadow, TextStyle};
use super::reflect::{flag, msg, num, string};
use super::reflect_ext::int;
use super::rtf::{parse_rtf_style, RtfAlign};
use prost_reflect::DynamicMessage;

fn rgba(c: &DynamicMessage) -> [f32; 4] {
    [
        num(c, "red"),
        num(c, "green"),
        num(c, "blue"),
        num(c, "alpha"),
    ]
}

fn positive(v: f32) -> Option<f32> {
    if v > 0.0 {
        Some(v)
    } else {
        None
    }
}

fn non_empty(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn align_of(a: RtfAlign) -> TextAlign {
    match a {
        RtfAlign::Left => TextAlign::Left,
        RtfAlign::Center => TextAlign::Center,
        RtfAlign::Right => TextAlign::Right,
        RtfAlign::Justify => TextAlign::Justify,
    }
}

fn shadow_of(text: &DynamicMessage) -> Option<TextShadow> {
    let s = msg(text, "shadow").filter(|s| flag(s, "enable"))?;
    Some(TextShadow {
        angle_deg: num(&s, "angle"),
        offset: num(&s, "offset"),
        radius: num(&s, "radius"),
        color: msg(&s, "color")
            .map(|c| rgba(&c))
            .unwrap_or([0.0, 0.0, 0.0, 1.0]),
        opacity: num(&s, "opacity"),
    })
}

pub(super) fn text_style(text: &DynamicMessage, rtf: &[u8]) -> TextStyle {
    let r = parse_rtf_style(rtf);
    let attrs = msg(text, "attributes");
    let font = attrs.as_ref().and_then(|a| msg(a, "font"));
    let para = attrs.as_ref().and_then(|a| msg(a, "paragraph_style"));
    let fill = attrs
        .as_ref()
        .and_then(|a| msg(a, "text_solid_fill"))
        .map(|c| rgba(&c));
    let stroke_color = attrs
        .as_ref()
        .and_then(|a| msg(a, "stroke_color"))
        .map(|c| rgba(&c));
    let stroke_width = attrs
        .as_ref()
        .map(|a| num(a, "stroke_width"))
        .unwrap_or(0.0);
    let kerning = attrs.as_ref().map(|a| num(a, "kerning")).unwrap_or(0.0);
    let margins = msg(text, "margins")
        .map(|m| {
            [
                num(&m, "left"),
                num(&m, "right"),
                num(&m, "top"),
                num(&m, "bottom"),
            ]
        })
        .unwrap_or([0.0; 4]);

    TextStyle {
        font_name: font
            .as_ref()
            .and_then(|f| non_empty(string(f, "name")))
            .or(r.font_name),
        font_size_pt: font
            .as_ref()
            .and_then(|f| positive(num(f, "size")))
            .or(r.font_size_pt),
        bold: font.as_ref().map(|f| flag(f, "bold")).unwrap_or(false) || r.bold,
        italic: font.as_ref().map(|f| flag(f, "italic")).unwrap_or(false) || r.italic,
        fill: fill.or(r.fill),
        stroke_color: stroke_color.or(r.stroke_color),
        stroke_width_proto: stroke_width,
        stroke_width_rtf: r.stroke_width,
        kerning_pt: if kerning != 0.0 {
            kerning
        } else {
            r.kerning_pt.unwrap_or(0.0)
        },
        align: align_of(r.align),
        line_height: para
            .as_ref()
            .and_then(|p| positive(num(p, "line_height_multiple")))
            .unwrap_or(1.0),
        vertical_align_raw: int(text, "vertical_alignment"),
        scale_behavior_raw: int(text, "scale_behavior"),
        margins,
        shadow: shadow_of(text),
    }
}