use std::time::Duration;

use video_core::{ClipInfo, RgbaDecoder};

pub enum Asset {
    Image {
        w: u32,
        h: u32,
        rgba: Vec<u8>,
    },
    Clip {
        info: ClipInfo,
        decoder: RgbaDecoder,
        first: Option<Vec<u8>>,
    },
}

pub fn load_image(path: &str) -> Result<Asset, String> {
    let img = image::open(path).map_err(|e| format!("gambar {path}: {e}"))?;
    let img = if img.width() > 3072 || img.height() > 3072 {
        img.resize(3072, 3072, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok(Asset::Image {
        w: rgba.width(),
        h: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

pub fn load_clip(path: &str) -> Result<Asset, String> {
    let info = video_core::probe(path)?;
    let decoder = RgbaDecoder::start(path, &info, 3)?;
    let first = decoder.frames.recv_timeout(Duration::from_millis(1500)).ok();
    Ok(Asset::Clip {
        info,
        decoder,
        first,
    })
}