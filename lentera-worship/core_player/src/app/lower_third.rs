use crate::protocol::{Layer, Rect, Slide};

const TOP: f32 = 70.0;
const HEIGHT: f32 = 26.0;
const FONT_SCALE: f32 = 0.6;

fn has_text(l: &Layer) -> bool {
    l.kind == "text"
        && (l.text.as_deref().map_or(false, |t| !t.trim().is_empty())
            || l.runs.as_ref().map_or(false, |r| !r.is_empty()))
}

pub(super) fn lower_third(slide: &Slide) -> Slide {
    let mut layers: Vec<Layer> = slide.layers.iter().filter(|l| has_text(l)).cloned().collect();
    layers.sort_by_key(|l| l.z);
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by(|&a, &b| layers[a].rect.y.total_cmp(&layers[b].rect.y));
    let total = layers.iter().map(|l| l.rect.h).sum::<f32>().max(1.0);
    let mut y = TOP;
    for i in order {
        let l = &mut layers[i];
        let h = HEIGHT * l.rect.h / total;
        l.rect = Rect { x: 5.0, y, w: 90.0, h };
        l.inner = None;
        l.rotation = None;
        if let Some(b) = l.build_in.as_mut() {
            b.effect = "none".to_string();
            b.delay = 0;
        }
        let mut style = l.style.clone().unwrap_or_default();
        style.font_size = Some(style.font_size.unwrap_or(54.0) * FONT_SCALE);
        style.align = Some("center".to_string());
        style.valign = Some("bottom".to_string());
        l.style = Some(style);
        y += h;
    }
    Slide {
        width: slide.width,
        height: slide.height,
        layers,
        screen: None,
    }
}