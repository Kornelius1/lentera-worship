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

pub fn run(path: &str, out: &str, premultiplied: bool) -> Result<(), String> {
    let info = video_core::probe(path)?;
    if info.pix_fmt != video_core::SUPPORTED_PIX_FMT {
        return Err(format!("format piksel {} belum didukung", info.pix_fmt));
    }
    let decoder = Decoder::start(path, &info, 2)?;
    let plane = info.plane_bytes();
    let mut best: Option<(u64, Vec<u8>)> = None;
    let target = (info.width as u64 * info.height as u64 / 7) * 4095 / 8;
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
    let (_, buf) = best.ok_or("klip tidak menghasilkan frame")?;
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
