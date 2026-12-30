use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, Instant};

use video_core::{ClipInfo, Decoder, RgbaDecoder};

fn log_clip_debug(line: &str) {
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::temp_dir().join("lentera-clip-debug.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

pub enum Asset {
    Image {
        w: u32,
        h: u32,
        rgba: Vec<u8>,
    },
    Video {
        info: ClipInfo,
        decoder: Decoder,
        first: Option<Vec<u8>>,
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
    let t_probe = Instant::now();
    let info = video_core::probe(path)?;
    let probe_ms = t_probe.elapsed().as_millis();

    let t_start = Instant::now();
    if info.pix_fmt == video_core::SUPPORTED_PIX_FMT {
        let decoder = Decoder::start(path, &info, 4)?;
        let start_ms = t_start.elapsed().as_millis();

        let t_first = Instant::now();
        let first = decoder.frames.recv_timeout(Duration::from_millis(200)).ok();
        let first_ms = t_first.elapsed().as_millis();

        log_clip_debug(&format!(
            "clip={path} probe={probe_ms}ms start={start_ms}ms first={first_ms}ms got_first={}",
            first.is_some()
        ));
        return Ok(Asset::Video {
            info,
            decoder,
            first,
        });
    }

    let decoder = RgbaDecoder::start(path, &info, 3)?;
    let start_ms = t_start.elapsed().as_millis();

    let t_first = Instant::now();
    let first = decoder.frames.recv_timeout(Duration::from_millis(200)).ok();
    let first_ms = t_first.elapsed().as_millis();

    log_clip_debug(&format!(
        "rgba_clip={path} probe={probe_ms}ms start={start_ms}ms first={first_ms}ms got_first={}",
        first.is_some()
    ));
    Ok(Asset::Clip {
        info,
        decoder,
        first,
    })
}
