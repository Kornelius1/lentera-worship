use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::renderer::Gpu;
use crate::scene::LayerMask;

use super::outputs::compose;
use super::screens::{force_popup, monitors_json, sel_of, Screen, ScreenWin};
use super::{App, Command, AUDIENCE};

impl ApplicationHandler<Command> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.screens.is_empty() {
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
                let (gpu, target) = Gpu::new(window.clone());
                self.ids.insert(window.id(), AUDIENCE.to_string());
                self.screens.insert(
                    AUDIENCE.to_string(),
                    ScreenWin {
                        window,
                        target,
                        screen: Screen::Auto,
                        is_full: false,
                        sized: false,
                        shown: false,
                        frames: 0,
                    },
                );
                self.gpu = Some(gpu);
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
            Command::BgReady {
                screen,
                seq,
                result,
            } => {
                self.spout_touch(LayerMask::BACKGROUND);
                let Some(q) = self.bgs.get_mut(&screen) else {
                    return;
                };
                q.loading = false;
                if seq != q.seq {
                    self.start_bg_load(&screen);
                    return;
                }
                let Some(b) = q.pending.take() else {
                    return;
                };
                let waited = q.asked.elapsed().as_millis();
                match result {
                    Ok(asset) => {
                        println!("info: latar siap {waited} ms sejak diminta ({screen})");
                        self.apply_background(&screen, Some(b), Some(asset));
                    }
                    Err(e) => println!("error: {e}"),
                }
                if let Some(p) = self.preview.as_mut() {
                    p.next = Instant::now();
                    p.dirty = true;
                }
                self.redraw_all();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(sid) = self.ids.get(&id).cloned() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                if let Some(sw) = self.screens.get_mut(&sid) {
                    sw.shown = false;
                    sw.window.set_visible(false);
                }
            }
            WindowEvent::Resized(size) => {
                if let (Some(gpu), Some(sw)) = (self.gpu.as_ref(), self.screens.get_mut(&sid)) {
                    gpu.resize(&mut sw.target, size.width, size.height);
                    sw.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let key = self.scene_key(&sid);
                let (Some(gpu), Some(sw), Some(scene)) = (
                    self.gpu.as_ref(),
                    self.screens.get_mut(&sid),
                    self.scenes.get_mut(&key),
                ) else {
                    return;
                };
                if !sw.shown {
                    return;
                }
                let size = sw.window.inner_size();
                let (w, h) = (size.width.max(1), size.height.max(1));
                scene.prepare(gpu, w, h);
                let (items, scissor) = if key == AUDIENCE {
                    let (bits, instant, lower) = self.audience_look;
                    compose(&self.scenes, w, h, LayerMask::from_bits(bits), instant, lower)
                } else {
                    let Some(scene) = self.scenes.get(&key) else {
                        return;
                    };
                    scene.build_items(w, h)
                };
                match gpu.render(&sw.target, scissor, &items) {
                    Ok(()) => {
                        self.win_n += 1;
                        sw.frames += 1;
                    }
                    Err(wgpu::SurfaceError::Lost) | Err(wgpu::SurfaceError::Outdated) => {
                        gpu.resize(&mut sw.target, w, h);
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
                    let Some(sw) = self.screens.get(&sid) else {
                        return;
                    };
                    let next = if sw.is_full {
                        Screen::Window
                    } else {
                        match sw.window.current_monitor() {
                            Some(m) => Screen::Named(sel_of(&m)),
                            None => Screen::Window,
                        }
                    };
                    if let Some(sw) = self.screens.get_mut(&sid) {
                        sw.screen = next;
                    }
                    self.apply_screen(event_loop, &sid);
                }
                Key::Named(NamedKey::Escape) => {
                    let full = self.screens.get(&sid).map_or(false, |s| s.is_full);
                    if full {
                        if let Some(sw) = self.screens.get_mut(&sid) {
                            sw.screen = Screen::Window;
                        }
                        self.apply_screen(event_loop, &sid);
                    }
                }
                _ => {}
            },
            WindowEvent::Focused(_) => {
                if let Some(sw) = self.screens.get(&sid) {
                    if sw.is_full {
                        force_popup(&sw.window);
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.mon_at.elapsed() >= Duration::from_secs(2) {
            self.mon_at = Instant::now();
            let sig = monitors_json(event_loop).to_string();
            if sig != self.mon_sig {
                let first = self.mon_sig.is_empty();
                self.mon_sig = sig.clone();
                if !first {
                    println!("monitors_changed: {sig}");
                    let ids: Vec<String> = self
                        .screens
                        .iter()
                        .filter(|(_, s)| s.shown)
                        .map(|(k, _)| k.clone())
                        .collect();
                    for id in ids {
                        self.apply_screen(event_loop, &id);
                    }
                }
            }
        }
        if self.fps_at.elapsed() >= Duration::from_secs(2) {
            let secs = self.fps_at.elapsed().as_secs_f32();
            for (id, sw) in self.screens.iter_mut() {
                if sw.shown && sw.frames > 0 {
                    println!("info: fps {id} {:.1}", sw.frames as f32 / secs);
                }
                sw.frames = 0;
            }
            self.fps_at = Instant::now();
        }
        let shown = self.any_shown();
        let mut keys: HashSet<String> = HashSet::new();
        for (id, s) in &self.screens {
            if s.shown {
                keys.insert(self.scene_key(id));
            }
        }
        if let Some(gpu) = self.gpu.as_ref() {
            for k in &keys {
                if let Some(sc) = self.scenes.get_mut(k) {
                    sc.tick(gpu);
                }
            }
        }
        if self.spout.is_some() || self.ndi.is_some() {
            if !keys.contains(AUDIENCE) {
                if let (Some(gpu), Some(sc)) =
                    (self.gpu.as_ref(), self.scenes.get_mut(AUDIENCE))
                {
                    sc.tick(gpu);
                }
            }
        }
        let active = self
            .scenes
            .get(AUDIENCE)
            .map_or(false, |s| s.has_video() || s.animating());
        let shown_active = keys.iter().any(|k| {
            self.scenes
                .get(k)
                .map_or(false, |s| s.has_video() || s.animating())
        });
        self.pump_preview(active);
        self.pump_spout();
        self.pump_ndi();
        if shown && shown_active {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
            self.redraw_all();
            return;
        }
        let mut wake = self.mon_at + Duration::from_secs(2);
        if self.offscreen.as_ref().map_or(false, |o| o.in_flight) {
            wake = wake.min(Instant::now() + Duration::from_millis(5));
        }
        if let Some(p) = &self.preview {
            if active || p.dirty {
                wake = wake.min(p.next);
            }
        }
        if let Some(c) = self.spout.as_ref() {
            if let Some(w) = self.out_wake(c, &self.spout_offs) {
                wake = wake.min(w);
            }
        }
        if let Some(c) = self.ndi.as_ref() {
            if let Some(w) = self.out_wake(c, &self.ndi_offs) {
                wake = wake.min(w);
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
    }
}