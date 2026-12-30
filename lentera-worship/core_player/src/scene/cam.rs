use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::ndi::Frame;

pub(crate) struct CamLive {
    frame: Arc<Mutex<Option<Frame>>>,
    stop: Arc<AtomicBool>,
}

impl CamLive {
    pub(crate) fn open(url: &str) -> Self {
        let frame = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (slot, flag, url) = (frame.clone(), stop.clone(), url.to_string());
        std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                if let Err(e) = read_stream(&url, &slot, &flag) {
                    println!("info: kamera: {e}");
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
        Self { frame, stop }
    }

    pub(crate) fn take(&self) -> Option<Frame> {
        self.frame.lock().ok()?.take()
    }
}

impl Drop for CamLive {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn read_stream(url: &str, slot: &Mutex<Option<Frame>>, stop: &AtomicBool) -> Result<(), String> {
    let rest = url.strip_prefix("http://").ok_or("URL tidak valid")?;
    let (host, path) = rest.split_once('/').ok_or("URL tidak valid")?;
    let mut stream = TcpStream::connect(host).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    write!(stream, "GET /{path} HTTP/1.0\r\nHost: {host}\r\n\r\n").map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut length = 0usize;

    while !stop.load(Ordering::Relaxed) {
        line.clear();
        if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("stream terputus".into());
        }
        let header = line.trim().to_ascii_lowercase();
        if let Some(value) = header.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        } else if header.is_empty() && length > 0 {
            let mut jpeg = vec![0u8; length];
            reader.read_exact(&mut jpeg).map_err(|e| e.to_string())?;
            length = 0;
            let img = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
                .map_err(|e| e.to_string())?
                .to_rgba8();
            let (w, h) = img.dimensions();
            let mut bgra = img.into_raw();
            bgra.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
            if let Ok(mut s) = slot.lock() {
                *s = Some(Frame { w, h, bgra });
            }
        }
    }
    Ok(())
}