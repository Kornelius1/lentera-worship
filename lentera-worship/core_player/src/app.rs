use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId};

use crate::assets::{self, Asset};
use crate::protocol::{Background, Cmd};
use crate::renderer::Gpu;
use crate::scene::Scene;

pub enum Command {
    Proto(Cmd),
    BgReady {
        seq: u64,
        result: Result<Asset, String>,
    },
}

struct PreviewCfg {
    w: u32,
    h: u32,
    path: String,
    interval: Duration,
    next: Instant,
    dirty: bool,
}

#[derive(Clone, Copy)]
enum Screen {
    Auto,
    Monitor(usize),
    Window,
}

pub struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    scene: Scene,
    screen: Screen,
    is_full: bool,
    sized: bool,
    shown: bool,
    preview: Option<PreviewCfg>,
    encoder: crate::preview::Encoder,
    pv_ms: f32,
    pv_n: u32,
    pv_skip: u32,
    pv_tick: f32,
    pv_render: f32,
    win_n: u32,
    offscreen: Option<crate::renderer::Offscreen>,
    proxy: EventLoopProxy<Command>,
    bg_seq: u64,
    bg_pending: Option<Background>,
    bg_loading: bool,
    bg_asked: Instant,
}

impl App {
    pub fn new(proxy: EventLoopProxy<Command>) -> Self {
        Self {
            window: None,
            gpu: None,
            scene: Scene::new(),
            screen: Screen::Auto,
            is_full: false,
            sized: false,
            shown: false,
            preview: None,
            encoder: crate::preview::Encoder::new(),
            pv_ms: 0.0,
            pv_n: 0,
            pv_skip: 0,
            pv_tick: 0.0,
            pv_render: 0.0,
            win_n: 0,
            offscreen: None,
            proxy,
            bg_seq: 0,
            bg_pending: None,
            bg_loading: false,
            bg_asked: Instant::now(),
        }
    }

    fn resolve(&self, event_loop: &ActiveEventLoop) -> (bool, Option<MonitorHandle>) {
        let monitors: Vec<MonitorHandle> = event_loop.available_monitors().collect();
        match self.screen {
            Screen::Window => (false, None),
            Screen::Monitor(i) => match monitors.get(i) {
                Some(m) => (true, Some(m.clone())),
                None => {
                    println!("info: layar {i} tidak ditemukan, memakai jendela");
                    (false, None)
                }
            },
            Screen::Auto => {
                if monitors.len() > 1 {
                    let primary = event_loop.primary_monitor();
                    match monitors
                        .iter()
                        .find(|m| Some(*m) != primary.as_ref())
                        .cloned()
                    {
                        Some(m) => (true, Some(m)),
                        None => (false, None),
                    }
                } else {
                    (false, None)
                }
            }
        }
    }

    fn apply_screen(&mut self, event_loop: &ActiveEventLoop) {
        let Some(w) = self.window.clone() else {
            return;
        };
        let (full, monitor) = self.resolve(event_loop);
        if full {
            w.set_decorations(false);
            if let Some(m) = &monitor {
                w.set_outer_position(m.position());
            }
            w.set_fullscreen(Some(Fullscreen::Borderless(monitor)));
            w.set_cursor_visible(false);
        } else {
            w.set_fullscreen(None);
            w.set_decorations(true);
            w.set_cursor_visible(true);
            if self.is_full || !self.sized {
                let _ = w.request_inner_size(LogicalSize::new(1280.0, 720.0));
                self.sized = true;
            }
        }
        self.is_full = full;
        println!("info: layar {}", if full { "penuh" } else { "jendela" });
    }

    fn print_monitors(&self, event_loop: &ActiveEventLoop) {
        let primary = event_loop.primary_monitor();
        let list: Vec<serde_json::Value> = event_loop
            .available_monitors()
            .enumerate()
            .map(|(i, m)| {
                let size = m.size();
                let pos = m.position();
                serde_json::json!({
                    "index": i,
                    "name": m.name().unwrap_or_default(),
                    "w": size.width,
                    "h": size.height,
                    "x": pos.x,
                    "y": pos.y,
                    "primary": primary.as_ref() == Some(&m),
                })
            })
            .collect();
        println!("monitors: {}", serde_json::Value::Array(list));
    }

    fn handle(&mut self, event_loop: &ActiveEventLoop, cmd: Cmd) {
        match cmd {
            Cmd::SetSlide(slide) => {
                if let Some(gpu) = &self.gpu {
                    self.scene.set_slide(gpu, slide);
                }
            }
            Cmd::Blank => self.scene.clear_slide(),
            Cmd::SetBackground { background } => self.request_background(background),
            Cmd::BackgroundVisible { visible } => self.scene.set_background_visible(visible),
            Cmd::SetMessage { message } => self.scene.set_message(message),
            Cmd::SetTransition(t) => self.scene.set_transition(t),
            Cmd::SetOutput(o) => {
                self.scene.set_output(o.w, o.h);
                if let Some(gpu) = &self.gpu {
                    self.scene.rebuild_text(gpu);
                }
                if let Some(f) = o.fps {
                    crate::ndi::FPS.store(f, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Cmd::Screen { mode, index } => {
                self.screen = match mode.as_str() {
                    "monitor" => Screen::Monitor(index),
                    "window" => Screen::Window,
                    _ => Screen::Auto,
                };
                if self.shown {
                    self.apply_screen(event_loop);
                }
            }
            Cmd::ListMonitors => self.print_monitors(event_loop),
            Cmd::Show { on } => {
                self.shown = on;
                if on {
                    self.apply_screen(event_loop);
                }
                if let Some(w) = &self.window {
                    w.set_visible(on);
                }
            }
            Cmd::Quit => event_loop.exit(),
            Cmd::Preview {
                on,
                w,
                h,
                path,
                fps,
            } => {
                self.offscreen = None;
                self.preview = if on && w > 0 && h > 0 {
                    Some(PreviewCfg {
                        w,
                        h,
                        path,
                        interval: Duration::from_millis(1000 / fps.clamp(1, 30) as u64),
                        next: Instant::now(),
                        dirty: true,
                    })
                } else {
                    None
                };
            }
        }
        if let Some(p) = self.preview.as_mut() {
            p.next = Instant::now();
            p.dirty = true;
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn pump_preview(&mut self, active: bool) {
        let (Some(gpu), Some(p)) = (self.gpu.as_ref(), self.preview.as_mut()) else {
            return;
        };
        if let Some(off) = self.offscreen.as_mut() {
            if off.in_flight {
                gpu.offscreen_poll();
                if let Some(rb) = gpu.offscreen_take(off) {
                    let sent = self.encoder.submit(crate::preview::Job {
                        w: rb.w,
                        h: rb.h,
                        rgba: rb.rgba,
                        bgr: rb.bgr,
                        path: p.path.clone(),
                    });
                    if !sent {
                        self.pv_skip += 1;
                    }
                }
            }
        }
        let busy = self.offscreen.as_ref().map_or(false, |o| o.in_flight);
        if busy || Instant::now() < p.next || !(p.dirty || active) {
            return;
        }
        let t0 = Instant::now();
        if !self.shown {
            self.scene.tick(gpu);
        }
        let t1 = Instant::now();
        self.scene.prepare(gpu, p.w, p.h);
        let stale = self
            .offscreen
            .as_ref()
            .map_or(true, |o| o.w != p.w || o.h != p.h);
        if stale {
            self.offscreen = Some(gpu.new_offscreen(p.w, p.h));
        }
        if let Some(off) = self.offscreen.as_mut() {
            let (items, scissor) = self.scene.build_items(p.w, p.h);
            gpu.offscreen_submit(off, scissor, &items);
        }
        let t2 = Instant::now();
        p.next = t2 + p.interval;
        p.dirty = active;
        self.pv_tick += (t1 - t0).as_secs_f32() * 1000.0;
        self.pv_render += (t2 - t1).as_secs_f32() * 1000.0;
        self.pv_ms += (t2 - t0).as_secs_f32() * 1000.0;
        self.pv_n += 1;
    }

    fn apply_background(&mut self, bg: Option<Background>, asset: Option<Asset>) {
        if let Some(gpu) = self.gpu.as_ref() {
            self.scene.set_background(gpu, bg, asset);
        }
    }

    fn request_background(&mut self, bg: Option<Background>) {
        let Some(b) = bg else {
            self.bg_seq += 1;
            self.bg_pending = None;
            self.apply_background(None, None);
            return;
        };
        if let Some(p) = &self.bg_pending {
            if p.kind == b.kind && p.src == b.src {
                self.bg_pending = Some(b);
                return;
            }
        }
        self.bg_seq += 1;
        if self.scene.same_background(&b) || b.kind == "color" {
            self.bg_pending = None;
            self.apply_background(Some(b), None);
            return;
        }
        match b.kind.as_str() {
            "video" | "image" => {
                self.bg_asked = Instant::now();
                self.bg_pending = Some(b);
                if !self.bg_loading {
                    self.start_bg_load();
                }
            }
            "input" => {
                self.bg_pending = None;
                self.apply_background(Some(b), None);
            }
            other => {
                self.bg_pending = None;
                println!("info: latar {other} belum didukung");
            }
        }
    }

    fn start_bg_load(&mut self) {
        let Some(b) = self.bg_pending.as_ref() else {
            return;
        };
        let as_clip = b.kind == "video" || b.src.to_ascii_lowercase().ends_with(".gif");
        let seq = self.bg_seq;
        let path = b.src.clone();
        self.bg_loading = true;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let result = if as_clip {
                assets::load_clip(&path)
            } else {
                assets::load_image(&path)
            };
            println!(
                "info: latar dimuat {} ms ({})",
                t0.elapsed().as_millis(),
                path
            );
            let _ = proxy.send_event(Command::BgReady { seq, result });
        });
    }
}

impl ApplicationHandler<Command> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("lentera_player")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_decorations(false)
            .with_visible(false);
        match event_loop.create_window(attrs) {
            Ok(w) => {
                let window = Arc::new(w);
                self.gpu = Some(Gpu::new(window.clone()));
                self.window = Some(window);
            }
            Err(e) => {
                println!("error: jendela gagal dibuat: {e}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, cmd: Command) {
        match cmd {
            Command::Proto(c) => self.handle(event_loop, c),
            Command::BgReady { seq, result } => {
                self.bg_loading = false;
                if seq != self.bg_seq {
                    self.start_bg_load();
                    return;
                }
                let Some(b) = self.bg_pending.take() else {
                    return;
                };
                match result {
                    Ok(asset) => {
                        println!(
                            "info: latar siap {} ms sejak diminta",
                            self.bg_asked.elapsed().as_millis()
                        );
                        self.apply_background(Some(b), Some(asset));
                    }
                    Err(e) => println!("error: {e}"),
                }
                if let Some(p) = self.preview.as_mut() {
                    p.next = Instant::now();
                    p.dirty = true;
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.shown = false;
                if let Some(w) = &self.window {
                    w.set_visible(false);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if !self.shown {
                    return;
                }
                let (Some(gpu), Some(window)) = (self.gpu.as_mut(), self.window.as_ref()) else {
                    return;
                };
                let size = window.inner_size();
                let (w, h) = (size.width.max(1), size.height.max(1));
                self.scene.tick(gpu);
                self.scene.prepare(gpu, w, h);
                let (items, scissor) = self.scene.build_items(w, h);
                match gpu.render(scissor, &items) {
                    Ok(()) => self.win_n += 1,
                    Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => {
                        gpu.resize(w, h);
                    }
                    Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                    Err(_) => {}
                }
            }

            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match logical_key {
                Key::Named(NamedKey::F11) => {
                    if self.is_full {
                        self.screen = Screen::Window;
                    } else {
                        let current = self.window.as_ref().and_then(|w| w.current_monitor());
                        let idx = current
                            .and_then(|c| event_loop.available_monitors().position(|m| m == c))
                            .unwrap_or(0);
                        self.screen = Screen::Monitor(idx);
                    }
                    self.apply_screen(event_loop);
                }
                Key::Named(NamedKey::Escape) if self.is_full => {
                    self.screen = Screen::Window;
                    self.apply_screen(event_loop);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let active = self.scene.has_video() || self.scene.animating();
        self.pump_preview(active);
        let busy = self.offscreen.as_ref().map_or(false, |o| o.in_flight);
        if self.shown && active {
            event_loop.set_control_flow(ControlFlow::Poll);
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        } else if busy {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(5),
            ));
        } else if let Some(p) = &self.preview {
            if active || p.dirty {
                event_loop.set_control_flow(ControlFlow::WaitUntil(p.next));
            } else {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}
