use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use std::cell::RefCell;

thread_local! {
    static RESIZER: RefCell<Resizer> = RefCell::new(Resizer::new());
}

pub(super) fn encode(w: usize, h: usize, data: &[u8], max_w: usize) -> Option<Vec<u8>> {
    let stride = w * 4;
    if w == 0 || h == 0 || data.len() < stride * h {
        return None;
    }
    let ow = w.min(max_w.max(16));
    let oh = (h * ow / w).max(1);
    let quality = if ow > 1280 {
        80
    } else if ow > 640 {
        75
    } else {
        70
    };

    let mut out = Vec::with_capacity(ow * oh / 6);
    let mut enc = Encoder::new(&mut out, quality);
    enc.set_sampling_factor(SamplingFactor::F_2_2);

    if ow == w {
        enc.encode(&data[..stride * h], w as u16, h as u16, ColorType::Bgra)
            .ok()?;
        return Some(out);
    }

    let src = ImageRef::new(w as u32, h as u32, &data[..stride * h], PixelType::U8x4).ok()?;
    let mut dst = Image::new(ow as u32, oh as u32, PixelType::U8x4);
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    RESIZER
        .with(|r| r.borrow_mut().resize(&src, &mut dst, &opts))
        .ok()?;

    enc.encode(dst.buffer(), ow as u16, oh as u16, ColorType::Bgra)
        .ok()?;
    Some(out)
}