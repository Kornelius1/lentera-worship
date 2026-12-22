use std::fs::File;
use std::io::BufWriter;

use video_core::Decoder;

fn alpha_score(buf: &[u8], plane: usize) -> u64 {
    buf[plane * 3..plane * 4]
        .chunks_exact(2)
        .step_by(7)
        .map(|c| u16::from_le_bytes([c[0], c[1]]) as u64)
        .sum()
}

fn word(buf: &[u8], p: usize, plane: usize, i: usize) -> f32 {
    let o = p * plane + i * 2;
    u16::from_le_bytes([buf[o], buf[o + 1]]) as f32
}

enum At {
    Legacy,
    First,
    Auto,
    Second(f64),
}

fn parse_at(s: Option<&str>) -> At {
    match s {
        None => At::Legacy,
        Some("auto") => At::Auto,
        Some("first") => At::First,
        Some(v) => match v.parse::<f64>() {
            Ok(t) if t > 0.0 => At::Second(t.min(60.0)),
            _ => At::Legacy,
        },
        
    }
}

fn pick_legacy(decoder: &Decoder, plane: usize, target: u64) -> Result<Vec<u8>, String> {
    let mut best: Option<(u64, Vec<u8>)> = None;
    for n in 0..240 {
        let Ok(buf) = decoder.frames.recv() else {
            break;
        };
        if n % 8 != 0 {
            decoder.give_back(buf);
            continue;
        }
        let score = alpha_score(&buf, plane);
        let enough = score >= target;
        match best.take() {
            Some((s, old)) if s >= score => {
                decoder.give_back(buf);
                best = Some((s, old));
            }
            Some((_, old)) => {
                decoder.give_back(old);
                best = Some((score, buf));
            }
            None => best = Some((score, buf)),
        }
        if enough {
            break;
        }
    }
    best.map(|(_, b)| b)
        .ok_or_else(|| "klip tidak menghasilkan frame".to_string())
}

fn pick_auto(decoder: &Decoder, plane: usize, fps: f64) -> Result<Vec<u8>, String> {
    let step = ((fps * 0.25).round() as usize).max(1);
    let patience = 12;
    let max_frames = (fps * 40.0) as usize;
    let mut best: Option<(u64, Vec<u8>)> = None;
    let mut idle = 0;
    for n in 0..max_frames {
        let Ok(buf) = decoder.frames.recv() else {
            break;
        };
        if n % step != 0 {
            decoder.give_back(buf);
            continue;
        }
        let score = alpha_score(&buf, plane);
        match best.take() {
            Some((s, old)) if (score as f64) <= s as f64 * 1.05 => {
                decoder.give_back(buf);
                best = Some((s, old));
                idle += 1;
            }
            Some((_, old)) => {
                decoder.give_back(old);
                best = Some((score, buf));
                idle = 0;
            }
            None => best = Some((score, buf)),
        }
        if idle >= patience && best.as_ref().map_or(false, |(s, _)| *s > 0) {
            break;
        }
    }
    best.map(|(_, b)| b)
        .ok_or_else(|| "klip tidak menghasilkan frame".to_string())
}

fn pick_second(decoder: &Decoder, t: f64, fps: f64) -> Result<Vec<u8>, String> {
    let target = (t * fps).round() as usize;
    let mut last: Option<Vec<u8>> = None;
    for n in 0..=target {
        let Ok(buf) = decoder.frames.recv() else {
            break;
        };
        if n == target {
            if let Some(old) = last.take() {
                decoder.give_back(old);
            }
            return Ok(buf);
        }
        if let Some(old) = last.replace(buf) {
            decoder.give_back(old);
        }
    }
    last.ok_or_else(|| "klip tidak menghasilkan frame".to_string())
}

fn run_opaque(
    path: &str,
    info: &video_core::ClipInfo,
    out: &str,
    at: Option<&str>,
) -> Result<(), String> {
    let wanted = match parse_at(at) {
        At::Second(t) => t,
        At::First => 0.0,
        _ => 1.0,
    };
    let start = wanted.min(info.duration / 2.0);
    let decoder = video_core::RgbaDecoder::start_at(path, info, 1, start)?;
    let rgba = decoder.frames.recv().map_err(|e| e.to_string())?;
    let file = File::create(out).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(BufWriter::new(file), info.width, info.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&rgba).map_err(|e| e.to_string())
}

pub fn run(path: &str, out: &str, premultiplied: bool, at: Option<&str>) -> Result<(), String> {
    let info = video_core::probe(path)?;
    if info.pix_fmt != video_core::SUPPORTED_PIX_FMT {
        return run_opaque(path, &info, out, at);
    }
    let decoder = Decoder::start(path, &info, 2)?;
    let plane = info.plane_bytes();
    let fps = if info.fps > 1.0 { info.fps as f64 } else { 25.0 };
    let target = (info.width as u64 * info.height as u64 / 7) * 4095 / 8;
    let buf = match parse_at(at) {
        At::Legacy => pick_legacy(&decoder, plane, target)?,
        At::Auto => pick_auto(&decoder, plane, fps)?,
        At::Second(t) => pick_second(&decoder, t, fps)?,
        At::First => pick_second(&decoder, 0.0, fps)?,
    };
    let n = info.width as usize * info.height as usize;
    let mut rgba = vec![0u8; n * 4];
    for i in 0..n {
        let y = (word(&buf, 0, plane, i) - 256.0) / 3504.0;
        let cb = (word(&buf, 1, plane, i) - 2048.0) / 3584.0;
        let cr = (word(&buf, 2, plane, i) - 2048.0) / 3584.0;
        let a = (word(&buf, 3, plane, i) / 4095.0).clamp(0.0, 1.0);
        let mut c = [
            (y + 1.5748 * cr).clamp(0.0, 1.0),
            (y - 0.1873 * cb - 0.4681 * cr).clamp(0.0, 1.0),
            (y + 1.8556 * cb).clamp(0.0, 1.0),
        ];
        if premultiplied && a > 0.0001 {
            for v in c.iter_mut() {
                *v = (*v / a).clamp(0.0, 1.0);
            }
        }
        rgba[i * 4] = (c[0] * 255.0 + 0.5) as u8;
        rgba[i * 4 + 1] = (c[1] * 255.0 + 0.5) as u8;
        rgba[i * 4 + 2] = (c[2] * 255.0 + 0.5) as u8;
        rgba[i * 4 + 3] = (a * 255.0 + 0.5) as u8;
    }
    let file = File::create(out).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(BufWriter::new(file), info.width, info.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&rgba).map_err(|e| e.to_string())
}
