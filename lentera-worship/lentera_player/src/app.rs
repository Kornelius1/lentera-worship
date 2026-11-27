use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::decoder::{self, ClipInfo, Decoder};
use crate::gpu::Gpu;
use crate::stats::Stats;

const MODES: [&str; 4] = ["straight", "premultiplied", "tanpa alpha", "matte alpha"];
const BACKGROUNDS: [&str; 4] = ["kotak-kotak", "hitam", "putih", "hijau"];

struct Running {
    window: Arc<Window>,
    gpu: Gpu,
    decoder: Decoder,
    path: String,
    proxy: Option<String>,
    on_proxy: bool,
    warned: bool,
    info: ClipInfo,
    fps: f64,
    started: Option<Instant>,
    pulled: u64,
    stats: Stats,
    mode: u32,
    bg: u32,
    bad_seconds: u32,
    dither: bool,
}

impl Running {
    fn jump_to_proxy(&mut self) {
        if self.proxy.is_some() && !self.on_proxy {
            self.restart(false, true);
        } else {
            self.step_down();
        }
    }

    fn deep_ok(&self) -> bool {
        self.gpu.supported && self.info.is_high_bit_depth()
    }

    fn advance(&mut self) {
        let due = match self.started {
            Some(t) => (t.elapsed().as_secs_f64() * self.fps) as u64,
            None => 0,
        };
        let mut latest: Option<Vec<u8>> = None;
        while self.pulled <= due {
            match self.decoder.frames.try_recv() {
                Ok(buf) => {
                    self.pulled += 1;
                    if self.started.is_none() {
                        self.started = Some(Instant::now());
                    }
                    if let Some(old) = latest.replace(buf) {
                        self.stats.dropped();
                        self.decoder.give_back(old);
                    }
                }
                Err(TryRecvError::Empty) => {
                    if self.started.is_some() {
                        self.stats.starved();
                    }
                    break;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }
        if let Some(buf) = latest {
            self.gpu.upload(&buf);
            self.stats.video();
            self.decoder.give_back(buf);
        }
    }

    fn level(&self) -> &'static str {
        if self.on_proxy {
            "proxy HAP"
        } else if self.gpu.deep {
            "16-bit"
        } else {
            "8-bit"
        }
    }

    fn describe(&self) -> String {
        format!(
            "{} | alpha: {} | latar: {} | dither: {}",
            self.level(),
            MODES[self.mode as usize],
            BACKGROUNDS[self.bg as usize],
            if self.dither { "ya" } else { "tidak" }
        )
    }

    fn restart(&mut self, deep: bool, proxy: bool) {
        let source = if proxy {
            match &self.proxy {
                Some(p) => p.clone(),
                None => return,
            }
        } else {
            self.path.clone()
        };
        if deep && !self.gpu.supported {
            return;
        }
        match Decoder::start(&source, &self.info, 4, deep) {
            Ok(d) => {
                self.decoder = d;
                if self.gpu.deep != deep {
                    self.gpu.set_deep(deep);
                }
                self.on_proxy = proxy;
                self.started = None;
                self.pulled = 0;
                self.bad_seconds = 0;
                println!("jalur diganti ke {}", self.level());
            }
            Err(e) => eprintln!("{e}"),
        }
    }

    fn cycle(&mut self) {
        if self.on_proxy {
            self.restart(self.deep_ok(), false);
        } else if self.gpu.deep {
            self.restart(false, false);
        } else if self.proxy.is_some() {
            self.restart(false, true);
        } else {
            self.restart(self.deep_ok(), false);
        }
    }

    fn step_down(&mut self) {
        if self.on_proxy {
            return;
        }
        if self.gpu.deep {
            self.restart(false, false);
        } else if self.proxy.is_some() {
            self.restart(false, true);
        } else if !self.warned {
            self.warned = true;
            self.bad_seconds = 0;
            println!("proxy HAP tidak ditemukan, tetap di 8-bit");
        }
    }
}

pub struct App {
    path: String,
    info: ClipInfo,
    allow_deep: bool,
    running: Option<Running>,
}

impl App {
    pub fn new(path: String, info: ClipInfo, allow_deep: bool) -> Self {
        Self {
            path,
            info,
            allow_deep,
            running: None,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("lentera_player")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("window"));
        let gpu = Gpu::new(
            window.clone(),
            (self.info.width, self.info.height),
            self.allow_deep,
        );
        let decoder = match Decoder::start(&self.path, &self.info, 4, gpu.deep) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{e}");
                event_loop.exit();
                return;
            }
        };

        let proxy = decoder::proxy_path(&self.path).filter(|p| {
            matches!(
                decoder::probe(p),
                Ok(i) if i.width == self.info.width && i.height == self.info.height
            )
        });

        match &proxy {
            Some(p) => println!("proxy HAP: {p}"),
            None => println!("proxy HAP: tidak ada"),
        }

        self.running = Some(Running {
            window,
            gpu,
            decoder,
            path: self.path.clone(),
            proxy,
            on_proxy: false,
            warned: false,
            info: self.info.clone(),
            fps: self.info.fps,
            started: None,
            pulled: 0,
            stats: Stats::new(),
            mode: 0,
            bg: 0,
            bad_seconds: 0,
            dither: true,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => run.gpu.resize(size.width, size.height),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match logical_key {
                Key::Named(NamedKey::Escape) => event_loop.exit(),
                Key::Character(c) => {
                    match c.as_str() {
                        "a" | "A" => run.mode = (run.mode + 1) % 4,
                        "b" | "B" => run.bg = (run.bg + 1) % 4,
                        "d" | "D" => run.cycle(),
                        "t" | "T" => run.dither = !run.dither,
                        _ => {}
                    }
                    println!("{}", run.describe());
                }
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                run.advance();
                match run.gpu.render(run.mode, run.bg, run.dither) {
                    Ok(()) => run.stats.present(),
                    Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => {
                        let s = run.window.inner_size();
                        run.gpu.resize(s.width, s.height);
                    }
                    Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                    Err(_) => {}
                }
                if let Some((line, starved)) = run.stats.report() {
                    println!("{line}");
                    run.window
                        .set_title(&format!("{} | {}", run.describe(), line));
                    if starved >= 5 {
                        run.bad_seconds += 1;
                    } else {
                        run.bad_seconds = 0;
                    }
                    if starved >= 30 && run.bad_seconds >= 2 {
                        run.jump_to_proxy();
                    } else if run.bad_seconds >= 3 {
                        run.step_down();
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(run) = &self.running {
            run.window.request_redraw();
        }
    }
}
