use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId};

use crate::protocol::Cmd;
use crate::renderer::Gpu;
use crate::scene::Scene;

pub enum Command {
    Proto(Cmd),
}

struct PreviewCfg {
    w: u32,
    h: u32,
    path: String,
    interval: Duration,
    next: Instant,
    seq: u64,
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
    last_report: Instant,
    last_pos: String,
}

impl App {
    pub fn new() -> Self {
        Self {
            window: None,
            gpu: None,
            scene: Scene::new(),
            screen: Screen::Auto,
            is_full: false,
            sized: false,
            shown: false,
            preview: None,
            last_report: Instant::now(),
            last_pos: String::new(),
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
            Cmd::SetBackground { background } => {
                if let Some(gpu) = &self.gpu {
                    self.scene.set_background(gpu, background);
                }
            }
            Cmd::BackgroundVisible { visible } => self.scene.set_background_visible(visible),
            Cmd::SetMessage { message } => self.scene.set_message(message),
            Cmd::SetTransition(t) => self.scene.set_transition(t),
            Cmd::SetOutput(o) => {
                self.scene.set_output(o.w, o.h);
                if let Some(gpu) = &self.gpu {
                    self.scene.rebuild_text(gpu);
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
                self.preview = if on && w > 0 && h > 0 {
                    Some(PreviewCfg {
                        w,
                        h,
                        path,
                        interval: Duration::from_millis(1000 / fps.clamp(1, 30) as u64),
                        next: Instant::now(),
                        seq: 0,
                    })
                } else {
                    None
                };
            }
            Cmd::Transport { action, value } => self.scene.transport(&action, value),
        }
        if let Some(p) = self.preview.as_mut() {
            p.next = Instant::now();
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn render_preview(&mut self) {
        let (Some(gpu), Some(p)) = (self.gpu.as_ref(), self.preview.as_mut()) else {
            return;
        };
        self.scene.tick(gpu);
        self.scene.prepare(gpu, p.w, p.h);
        let (items, scissor) = self.scene.build_items(p.w, p.h);
        match gpu.render_offscreen(p.w, p.h, scissor, &items, &p.path) {
            Ok(()) => {
                p.seq += 1;
                println!("frame: {}", p.seq);
            }
            Err(e) => println!("error: {e}"),
        }
        p.next = Instant::now() + p.interval;
    }

    fn report(&mut self) {
        if self.preview.is_none() || self.last_report.elapsed() < Duration::from_millis(200) {
            return;
        }
        self.last_report = Instant::now();
        let line = match self.scene.transport_status() {
            Some(s) => serde_json::json!({
                "n": s.n,
                "t": s.t,
                "d": s.d,
                "playing": s.playing,
                "loop": s.looping,
                "rate": s.rate
            })
            .to_string(),
            None => "null".to_string(),
        };
        if line != self.last_pos {
            println!("pos: {line}");
            self.last_pos = line;
        }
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
                    Ok(()) => {}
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
                    self.screen = if self.is_full {
                        Screen::Window
                    } else {
                        Screen::Auto
                    };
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
        let due = self.preview.as_ref().map(|p| p.next);
        if let Some(t) = due {
            if Instant::now() >= t {
                self.render_preview();
            }
        }
        self.report();
        if self.shown && (self.scene.has_video() || self.scene.animating()) {
            event_loop.set_control_flow(ControlFlow::Poll);
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        } else if let Some(p) = &self.preview {
            event_loop.set_control_flow(ControlFlow::WaitUntil(p.next));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}
