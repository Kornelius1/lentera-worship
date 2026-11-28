use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone)]
pub struct ClipInfo {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: String,
    pub pix_fmt: String,
}

impl ClipInfo {
    pub fn frame_bytes(&self, bytes_per_pixel: usize) -> usize {
        self.width as usize * self.height as usize * bytes_per_pixel
    }

    pub fn has_alpha(&self) -> bool {
        [
            "yuva", "rgba", "bgra", "argb", "abgr", "gbrap", "ya8", "ya16",
        ]
        .iter()
        .any(|p| self.pix_fmt.contains(p))
    }

    pub fn is_high_bit_depth(&self) -> bool {
        [
            "10le", "12le", "14le", "16le", "10be", "12be", "14be", "16be", "p010", "p016",
        ]
        .iter()
        .any(|p| self.pix_fmt.contains(p))
    }
}

fn parse_rate(s: &str) -> f64 {
    let mut it = s.split('/');
    let n: f64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let d: f64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    if n > 0.0 && d > 0.0 {
        n / d
    } else {
        30.0
    }
}
    
pub fn probe(path: &str) -> Result<ClipInfo, String> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,r_frame_rate,pix_fmt",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("ffprobe tidak bisa dijalankan: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ffprobe gagal: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut info = ClipInfo {
        width: 0,
        height: 0,
        fps: 30.0,
        codec: String::new(),
        pix_fmt: String::new(),
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "codec_name" => info.codec = v.to_string(),
            "width" => info.width = v.parse().unwrap_or(0),
            "height" => info.height = v.parse().unwrap_or(0),
            "r_frame_rate" => info.fps = parse_rate(v),
            "pix_fmt" => info.pix_fmt = v.to_string(),
            _ => {}
        }
    }
    if info.width == 0 || info.height == 0 {
        return Err("ukuran video tidak terbaca".into());
    }
    Ok(info)
}

pub fn proxy_path(path: &str) -> Option<String> {
    let p = std::path::Path::new(path);
    let stem = p.file_stem()?.to_str()?;
    let ext = p.extension()?.to_str()?;
    let candidate = p.with_file_name(format!("{stem}_hap.{ext}"));
    if candidate.is_file() {
        Some(candidate.to_string_lossy().into_owned())
    } else {
        None
    }
}

pub struct Decoder {
    child: Child,
    pub frames: Receiver<Vec<u8>>,
    recycle: Sender<Vec<u8>>,
}

impl Decoder {
    pub fn start(path: &str, info: &ClipInfo, depth: usize, deep: bool) -> Result<Self, String> {
        let (pix_fmt, bytes_per_pixel) = if deep { ("rgba64le", 8) } else { ("rgba", 4) };
        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-stream_loop", "-1", "-i"])
            .arg(path)
            .args(["-an", "-f", "rawvideo", "-pix_fmt", pix_fmt, "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("ffmpeg cannot be run: {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or("ffmpeg stdout is not available")?;
        let size = info.frame_bytes(bytes_per_pixel);
        let (tx, rx) = sync_channel::<Vec<u8>>(depth);
        let (recycle, reuse) = channel::<Vec<u8>>();
        thread::spawn(move || loop {
            let mut buf = reuse.try_recv().unwrap_or_else(|_| vec![0u8; size]);
            if buf.len() != size {
                buf.resize(size, 0);
            }
            if stdout.read_exact(&mut buf).is_err() {
                break;
            }
            if tx.send(buf).is_err() {
                break;
            }
        });
        Ok(Self {
            child,
            frames: rx,
            recycle,
        })
    }

    pub fn give_back(&self, buf: Vec<u8>) {
        let _ = self.recycle.send(buf);
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
