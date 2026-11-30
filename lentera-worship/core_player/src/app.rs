use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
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

pub struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    scene: Scene,
    fullscreen: bool,
    monitor: usize,
    shown: bool,
    preview: Option<PreviewCfg>,
}

impl App {
    pub fn new() -> Self {
        Self {
            window: None,
            gpu: None,
            scene: Scene::new(),
            fullscreen: false,
            monitor: 0,
            shown: false,
            preview: None,
        }
    }

    fn apply_screen(&self, event_loop: &ActiveEventLoop) {
        let Some(w) = &self.window else {
            return;
        };
        let monitor = event_loop.available_monitors().nth(self.monitor);
        if self.fullscreen {
            w.set_fullscreen(Some(Fullscreen::Borderless(monitor)));
        } else {
            w.set_fullscreen(None);
            if let Some(m) = monitor {
                w.set_outer_position(m.position());
            }
        }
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
            Cmd::Monitor { index } => {
                self.monitor = index;
                self.apply_screen(event_loop);
            }
            Cmd::Fullscreen { on } => {
                self.fullscreen = on;
                self.apply_screen(event_loop);
            }
            Cmd::Show { on } => {
                self.shown = on;
                if let Some(w) = &self.window {
                    if on {
                        let _ = w.request_inner_size(LogicalSize::new(1280.0, 720.0));
                    }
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
