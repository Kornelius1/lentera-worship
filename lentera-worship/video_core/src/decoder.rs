use ffmpeg_the_third::ffi;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::Arc;
use std::thread;

pub const SUPPORTED_PIX_FMT: &str = "yuva444p12le";

#[derive(Debug, Clone)]
pub struct ClipInfo {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: String,
    pub pix_fmt: String,
    pub duration: f64,
}

impl ClipInfo {
    pub fn plane_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 2
    }

    pub fn frame_bytes(&self) -> usize {
        self.plane_bytes() * 4
    }
}

fn text(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}

struct Ff {
    ctx: *mut ffi::AVFormatContext,
    dec: *mut ffi::AVCodecContext,
    pkt: *mut ffi::AVPacket,
    frame: *mut ffi::AVFrame,
    stream: i32,
}

impl Drop for Ff {
    fn drop(&mut self) {
        unsafe {
            if !self.frame.is_null() {
                ffi::av_frame_free(&mut self.frame);
            }
            if !self.pkt.is_null() {
                ffi::av_packet_free(&mut self.pkt);
            }
            if !self.dec.is_null() {
                ffi::avcodec_free_context(&mut self.dec);
            }
            if !self.ctx.is_null() {
                ffi::avformat_close_input(&mut self.ctx);
            }
        }
    }
}

impl Ff {
    fn open(path: &str) -> Result<Self, String> {
        let mut ff = Ff {
            ctx: std::ptr::null_mut(),
            dec: std::ptr::null_mut(),
            pkt: std::ptr::null_mut(),
            frame: std::ptr::null_mut(),
            stream: -1,
        };
        unsafe {
            let c_path = CString::new(path).map_err(|e| e.to_string())?;
            let r = ffi::avformat_open_input(
                &mut ff.ctx,
                c_path.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
            );
            if r < 0 {
                return Err(format!("avformat_open_input gagal, kode {r}"));
            }
            let r = ffi::avformat_find_stream_info(ff.ctx, std::ptr::null_mut());
            if r < 0 {
                return Err(format!("avformat_find_stream_info gagal, kode {r}"));
            }
            let video_type = std::mem::transmute::<i32, ffi::AVMediaType>(0);
            let idx = ffi::av_find_best_stream(ff.ctx, video_type, -1, -1, std::ptr::null_mut(), 0);
            if idx < 0 {
                return Err("stream video tidak ditemukan".to_string());
            }
            ff.stream = idx;
            let stream = *(*ff.ctx).streams.add(idx as usize);
            let par = (*stream).codecpar;
            let codec = ffi::avcodec_find_decoder((*par).codec_id);
            if codec.is_null() {
                return Err("decoder tidak ada di build FFmpeg ini".to_string());
            }
            ff.dec = ffi::avcodec_alloc_context3(codec);
            if ff.dec.is_null() {
                return Err("avcodec_alloc_context3 gagal".to_string());
            }
            ffi::avcodec_parameters_to_context(ff.dec, par);
            let cores = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2);
            (*ff.dec).thread_count = (cores / 2).max(1) as i32;
            let r = ffi::avcodec_open2(ff.dec, codec, std::ptr::null_mut());
            if r < 0 {
                return Err(format!("avcodec_open2 gagal, kode {r}"));
            }
            ff.pkt = ffi::av_packet_alloc();
            ff.frame = ffi::av_frame_alloc();
            if ff.pkt.is_null() || ff.frame.is_null() {
                return Err("alokasi paket atau frame gagal".to_string());
            }
        }
        Ok(ff)
    }

    unsafe fn run(
        &mut self,
        looping: bool,
        mut on_frame: impl FnMut(*mut ffi::AVFrame) -> bool,
    ) -> Result<(), String> {
        let mut produced = 0u32;
        let mut empty_rounds = 0u32;
        loop {
            let r = ffi::av_read_frame(self.ctx, self.pkt);
            if r < 0 {
                ffi::avcodec_send_packet(self.dec, std::ptr::null());
                while ffi::avcodec_receive_frame(self.dec, self.frame) >= 0 {
                    produced += 1;
                    let keep = on_frame(self.frame);
                    ffi::av_frame_unref(self.frame);
                    if !keep {
                        return Ok(());
                    }
                }
                if !looping {
                    return Ok(());
                }
                if produced == 0 {
                    empty_rounds += 1;
                    if empty_rounds >= 3 {
                        return Err("klip tidak menghasilkan frame".to_string());
                    }
                } else {
                    empty_rounds = 0;
                }
                produced = 0;
                ffi::avcodec_flush_buffers(self.dec);
                let s = ffi::av_seek_frame(self.ctx, self.stream, 0, 1);
                if s < 0 {
                    return Err(format!("seek ke awal gagal, kode {s}"));
                }
                continue;
            }
            if (*self.pkt).stream_index == self.stream {
                if ffi::avcodec_send_packet(self.dec, self.pkt) >= 0 {
                    while ffi::avcodec_receive_frame(self.dec, self.frame) >= 0 {
                        produced += 1;
                        let keep = on_frame(self.frame);
                        ffi::av_frame_unref(self.frame);
                        if !keep {
                            ffi::av_packet_unref(self.pkt);
                            return Ok(());
                        }
                    }
                }
            }
            ffi::av_packet_unref(self.pkt);
        }
    }
}

pub fn probe(path: &str) -> Result<ClipInfo, String> {
    unsafe {
        ffi::av_log_set_level(ffi::AV_LOG_ERROR as i32);
    }
    let mut ff = Ff::open(path)?;
    let (codec, fps) = unsafe {
        let stream = *(*ff.ctx).streams.add(ff.stream as usize);
        let par = (*stream).codecpar;
        let rate = (*stream).avg_frame_rate;
        let fps = if rate.num > 0 && rate.den > 0 {
            rate.num as f64 / rate.den as f64
        } else {
            25.0
        };
        (text(ffi::avcodec_get_name((*par).codec_id)), fps)
    };
    let mut width = 0u32;
    let mut height = 0u32;
    let mut pix_fmt = String::new();
    unsafe {
        ff.run(false, |frame| {
            width = (*frame).width as u32;
            height = (*frame).height as u32;
            let pix = std::mem::transmute::<i32, ffi::AVPixelFormat>((*frame).format);
            pix_fmt = text(ffi::av_get_pix_fmt_name(pix));
            false
        })?;
    }
    if width == 0 || height == 0 {
        return Err("frame pertama tidak terbaca".to_string());
    }
    let duration = unsafe {
        let d = (*ff.ctx).duration;
        if d > 0 {
            d as f64 / 1_000_000.0
        } else {
            0.0
        }
    };
    Ok(ClipInfo {
        width,
        height,
        fps,
        codec,
        pix_fmt,
        duration,
    })
}

unsafe fn deliver(
    frame: *mut ffi::AVFrame,
    info: &ClipInfo,
    tx: &SyncSender<Vec<u8>>,
    reuse: &Receiver<Vec<u8>>,
    stop: &AtomicBool,
) -> bool {
    if stop.load(Ordering::Relaxed) {
        return false;
    }
    let w = info.width as usize;
    let h = info.height as usize;
    if (*frame).width as usize != w || (*frame).height as usize != h {
        return false;
    }
    let plane = info.plane_bytes();
    let size = info.frame_bytes();
    let mut buf = reuse.try_recv().unwrap_or_else(|_| vec![0u8; size]);
    if buf.len() != size {
        buf.resize(size, 0);
    }
    for p in 0..4 {
        let src = (*frame).data[p];
        let stride = (*frame).linesize[p];
        if src.is_null() || stride <= 0 {
            return false;
        }
        for row in 0..h {
            std::ptr::copy_nonoverlapping(
                src.add(row * stride as usize),
                buf.as_mut_ptr().add(p * plane + row * w * 2),
                w * 2,
            );
        }
    }
    tx.send(buf).is_ok()
}

pub struct Decoder {
    pub frames: Receiver<Vec<u8>>,
    recycle: Sender<Vec<u8>>,
    stop: Arc<AtomicBool>,
}

impl Decoder {
    pub fn start(path: &str, info: &ClipInfo, depth: usize) -> Result<Self, String> {
        Self::start_at(path, info, depth, 0.0)
    }

    pub fn start_at(path: &str, info: &ClipInfo, depth: usize, start: f64) -> Result<Self, String> {
        if info.pix_fmt != SUPPORTED_PIX_FMT {
            return Err(format!(
                "format piksel {} belum didukung, butuh {}",
                info.pix_fmt, SUPPORTED_PIX_FMT
            ));
        }
        let (tx, frames) = sync_channel::<Vec<u8>>(depth);
        let (recycle, reuse) = channel::<Vec<u8>>();
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let path = path.to_string();
        let info = info.clone();
        thread::spawn(move || {
            let mut ff = match Ff::open(&path) {
                Ok(f) => {
                    let _ = ready_tx.send(Ok(()));
                    f
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            ff.seek_secs(start);
            let tb = ff.time_base();
            let mut skipping = start > 0.0;
            let result = unsafe {
                ff.run(true, |frame| {
                    if skipping {
                        let pts = (*frame).best_effort_timestamp;
                        if pts != i64::MIN && tb > 0.0 && (pts as f64) * tb < start - 0.001 {
                            return !stop_thread.load(Ordering::Relaxed);
                        }
                        skipping = false;
                    }
                    deliver(frame, &info, &tx, &reuse, &stop_thread)
                })
            };
            if let Err(e) = result {
                eprintln!("decoder berhenti: {e}");
            }
        });
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                frames,
                recycle,
                stop,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("thread decoder berhenti sebelum siap".to_string()),
        }
    }

    pub fn give_back(&self, buf: Vec<u8>) {
        let _ = self.recycle.send(buf);
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl ClipInfo {
    pub fn rgba_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

struct Sws(*mut ffi::SwsContext);

impl Drop for Sws {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                ffi::sws_freeContext(self.0);
            }
        }
    }
}

unsafe fn deliver_rgba(
    frame: *mut ffi::AVFrame,
    info: &ClipInfo,
    sws: &mut Sws,
    tx: &SyncSender<Vec<u8>>,
    reuse: &Receiver<Vec<u8>>,
    stop: &AtomicBool,
) -> bool {
    if stop.load(Ordering::Relaxed) {
        return false;
    }
    let size = info.rgba_bytes();
    let mut buf = reuse.try_recv().unwrap_or_else(|_| vec![0u8; size]);
    if buf.len() != size {
        buf.resize(size, 0);
    }
    let fmt = std::mem::transmute::<i32, ffi::AVPixelFormat>((*frame).format);
    sws.0 = ffi::sws_getCachedContext(
        sws.0,
        (*frame).width,
        (*frame).height,
        fmt,
        info.width as i32,
        info.height as i32,
        ffi::AVPixelFormat::RGBA,
        1,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null(),
    );
    if sws.0.is_null() {
        return false;
    }
    let dst: [*mut u8; 4] = [
        buf.as_mut_ptr(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    ];
    let dst_stride: [i32; 4] = [info.width as i32 * 4, 0, 0, 0];
    let src = (*frame).data.as_ptr() as *const *const u8;
    let rows = ffi::sws_scale(
        sws.0,
        src,
        (*frame).linesize.as_ptr(),
        0,
        (*frame).height,
        dst.as_ptr(),
        dst_stride.as_ptr(),
    );
    if rows <= 0 {
        return false;
    }
    tx.send(buf).is_ok()
}

pub struct RgbaDecoder {
    pub frames: Receiver<Vec<u8>>,
    recycle: Sender<Vec<u8>>,
    stop: Arc<AtomicBool>,
}

impl RgbaDecoder {
    pub fn start(path: &str, info: &ClipInfo, depth: usize) -> Result<Self, String> {
        Self::start_at(path, info, depth, 0.0)
    }

    pub fn start_at(path: &str, info: &ClipInfo, depth: usize, start: f64) -> Result<Self, String> {
        let (tx, frames) = sync_channel::<Vec<u8>>(depth);
        let (recycle, reuse) = channel::<Vec<u8>>();
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let path = path.to_string();
        let info = info.clone();
        thread::spawn(move || {
            let mut ff = match Ff::open(&path) {
                Ok(f) => {
                    let _ = ready_tx.send(Ok(()));
                    f
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let mut sws = Sws(std::ptr::null_mut());
            ff.seek_secs(start);
            let tb = ff.time_base();
            let mut skipping = start > 0.0;
            let result = unsafe {
                ff.run(true, |frame| {
                    if skipping {
                        let pts = (*frame).best_effort_timestamp;
                        if pts != i64::MIN && tb > 0.0 && (pts as f64) * tb < start - 0.001 {
                            return !stop_thread.load(Ordering::Relaxed);
                        }
                        skipping = false;
                    }
                    deliver_rgba(frame, &info, &mut sws, &tx, &reuse, &stop_thread)
                })
            };
            if let Err(e) = result {
                eprintln!("decoder berhenti: {e}");
            }
        });
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                frames,
                recycle,
                stop,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("thread decoder berhenti sebelum siap".to_string()),
        }
    }

    pub fn give_back(&self, buf: Vec<u8>) {
        let _ = self.recycle.send(buf);
    }
}

impl Drop for RgbaDecoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Ff {
    fn seek_secs(&mut self, secs: f64) {
        if secs <= 0.0 {
            return;
        }
        unsafe {
            let ts = (secs * 1_000_000.0) as i64;
            if ffi::av_seek_frame(self.ctx, -1, ts, 1) >= 0 {
                ffi::avcodec_flush_buffers(self.dec);
            }
        }
    }

    fn time_base(&self) -> f64 {
        unsafe {
            let stream = *(*self.ctx).streams.add(self.stream as usize);
            let tb = (*stream).time_base;
            if tb.den > 0 {
                tb.num as f64 / tb.den as f64
            } else {
                0.0
            }
        }
    }
}
