use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use video_core::{Decoder, RgbaDecoder};

use crate::message;
use crate::ndi::Live;
use crate::renderer::{Gpu, ImageTex, VideoTex};

use super::clock::Clock;
use super::{PULLED, STARVED};
use super::cam::CamLive;

const MAX_CATCHUP_PER_TICK: u64 = 2;

pub(crate) fn ndi_name(input: &Option<serde_json::Value>) -> Option<String> {
    let input = input.as_ref()?;
    let get = |key: &str| {
        input
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    get("ndi")
        .map(str::to_string)
        .or_else(|| get("url").map(|u| format!("cam:{u}")))
}

enum Source {
    Ndi(Live),
    Cam(CamLive),
}

pub(crate) fn is_gif(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".gif")
}

pub(crate) struct LiveTex {
    source: Source,
    pub(crate) tex: Option<ImageTex>,
}

impl LiveTex {
    pub(crate) fn new(name: &str) -> Self {
        let source = match name.strip_prefix("cam:") {
            Some(url) => Source::Cam(CamLive::open(url)),
            None => Source::Ndi(Live::open(name)),
        };
        Self { source, tex: None }
    }

    pub(crate) fn tick(&mut self, gpu: &Gpu) {
        let frame = match &self.source {
            Source::Ndi(live) => live.take(),
            Source::Cam(cam) => cam.take(),
        };
        let Some(f) = frame else {
            return;
        };
        let stale = match &self.tex {
            Some(t) => t.size != (f.w as f32, f.h as f32),
            None => true,
        };
        if stale {
            self.tex = Some(gpu.new_live_tex(f.w, f.h));
        }
        if let Some(t) = &self.tex {
            gpu.upload_image(t, &f.bgra);
        }
        if let Source::Ndi(live) = &self.source {
            live.give_back(f.bgra);
        }
    }
}

fn drain_frames<F>(
    clock: &mut Clock,
    rx: &Receiver<Vec<u8>>,
    now: Instant,
    mut give_back: F,
) -> Option<Vec<u8>>
where
    F: FnMut(Vec<u8>),
{
    let due = clock.due(now, MAX_CATCHUP_PER_TICK);
    let mut latest: Option<Vec<u8>> = None;

    while clock.pulled <= due {
        match rx.try_recv() {
            Ok(buf) => {
                PULLED.fetch_add(1, AtomicOrdering::Relaxed);
                clock.pulled += 1;
                clock.mark_started(now);
                if let Some(old) = latest.replace(buf) {
                    give_back(old);
                }
            }
            Err(TryRecvError::Empty) => {
                if clock.started {
                    STARVED.fetch_add(1, AtomicOrdering::Relaxed);
                }
                break;
            }
            Err(TryRecvError::Disconnected) => break,
        }
    }

    latest
}

pub(crate) struct VideoLayer {
    pub(crate) tex: VideoTex,
    decoder: Decoder,
    pub(crate) clock: Clock,
    pub(crate) size: (f32, f32),
}

impl VideoLayer {
    pub(crate) fn open(gpu: &Gpu, path: &str) -> Result<Self, String> {
        let info = video_core::probe(path)?;
        println!(
            "info: klip {}x{} @ {:.2} fps, {}, {}",
            info.width, info.height, info.fps, info.codec, info.pix_fmt
        );
        if info.pix_fmt != video_core::SUPPORTED_PIX_FMT {
            return Err(format!(
                "format piksel {} belum didukung, butuh {}",
                info.pix_fmt,
                video_core::SUPPORTED_PIX_FMT
            ));
        }
        let decoder = Decoder::start(path, &info, 4)?;
        Ok(Self {
            tex: gpu.new_video_tex(info.width, info.height),
            decoder,
            clock: Clock::new(info.fps, info.duration),
            size: (info.width as f32, info.height as f32),
        })
    }

    pub(crate) fn from_parts(
        gpu: &Gpu,
        info: &video_core::ClipInfo,
        decoder: Decoder,
        first: Option<Vec<u8>>,
    ) -> Self {
        let tex = gpu.new_video_tex(info.width, info.height);
        let got = if let Some(f) = first {
            gpu.upload(&tex, &f);
            decoder.give_back(f);
            true
        } else {
            false
        };
        let mut clock = Clock::new(info.fps, info.duration);
        if got {
            clock.started = true;
            clock.pulled = 1;
            clock.last = Instant::now();
        }
        Self {
            tex,
            decoder,
            clock,
            size: (info.width as f32, info.height as f32),
        }
    }

    pub(crate) fn advance(&mut self, gpu: &Gpu, now: Instant) {
        let decoder = &self.decoder;
        if let Some(buf) = drain_frames(&mut self.clock, &decoder.frames, now, |old| {
            decoder.give_back(old);
        }) {
            gpu.upload(&self.tex, &buf);
            self.decoder.give_back(buf);
        }
    }
}

pub(crate) struct RgbaLayer {
    pub(crate) tex: ImageTex,
    decoder: RgbaDecoder,
    pub(crate) clock: Clock,
    pub(crate) size: (f32, f32),
}

impl RgbaLayer {
    pub(crate) fn open(gpu: &Gpu, path: &str) -> Result<Self, String> {
        let info = video_core::probe(path)?;
        let decoder = RgbaDecoder::start(path, &info, 3)?;
        let blank = vec![0u8; info.rgba_bytes()];
        Ok(Self {
            tex: gpu.new_image_tex(info.width, info.height, &blank),
            decoder,
            clock: Clock::new(info.fps, info.duration),
            size: (info.width as f32, info.height as f32),
        })
    }

    pub(crate) fn advance(&mut self, gpu: &Gpu, now: Instant) {
        let decoder = &self.decoder;
        if let Some(buf) = drain_frames(&mut self.clock, &decoder.frames, now, |old| {
            decoder.give_back(old);
        }) {
            gpu.upload_image(&self.tex, &buf);
            self.decoder.give_back(buf);
        }
    }

    pub(crate) fn from_parts(
        gpu: &Gpu,
        info: &video_core::ClipInfo,
        decoder: RgbaDecoder,
        first: Option<Vec<u8>>,
    ) -> Self {
        let tex = match &first {
            Some(f) => gpu.new_image_tex(info.width, info.height, f),
            None => gpu.new_image_tex(info.width, info.height, &vec![0u8; info.rgba_bytes()]),
        };
        let got = first.is_some();
        if let Some(f) = first {
            decoder.give_back(f);
        }
        let mut clock = Clock::new(info.fps, info.duration);
        if got {
            clock.started = true;
            clock.pulled = 1;
            clock.last = Instant::now();
        }
        Self {
            tex,
            decoder,
            clock,
            size: (info.width as f32, info.height as f32),
        }
    }
}

pub(crate) struct TextTex {
    pub(crate) tex: ImageTex,
    pub(crate) y_off: f32,
    pub(crate) h: f32,
}

pub(crate) struct MsgPart {
    pub(crate) part: message::Part,
    pub(crate) tex: Option<ImageTex>,
}
