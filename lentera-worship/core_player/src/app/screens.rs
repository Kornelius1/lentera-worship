use std::sync::Arc;

use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window};

use crate::protocol::MonitorSel;
use crate::renderer::Target;

use super::App;

#[derive(Clone)]
pub(super) enum Screen {
    Auto,
    Monitor(usize),
    Named(MonitorSel),
    Window,
}

pub(super) struct ScreenWin {
    pub(super) window: Arc<Window>,
    pub(super) target: Target,
    pub(super) screen: Screen,
    pub(super) is_full: bool,
    pub(super) sized: bool,
    pub(super) shown: bool,
    pub(super) frames: u32,
}

pub(super) fn sel_of(m: &MonitorHandle) -> MonitorSel {
    let p = m.position();
    let s = m.size();
    MonitorSel {
        name: m.name().unwrap_or_default(),
        x: p.x,
        y: p.y,
        w: s.width,
        h: s.height,
    }
}

fn find_named(monitors: &[MonitorHandle], sel: &MonitorSel) -> Option<MonitorHandle> {
    let exact = monitors.iter().find(|m| {
        let c = sel_of(m);
        c.name == sel.name && c.x == sel.x && c.y == sel.y && c.w == sel.w && c.h == sel.h
    });
    if let Some(m) = exact {
        return Some(m.clone());
    }
    let same: Vec<&MonitorHandle> = monitors
        .iter()
        .filter(|m| {
            let c = sel_of(m);
            c.name == sel.name && c.w == sel.w && c.h == sel.h
        })
        .collect();
    if same.len() == 1 {
        Some(same[0].clone())
    } else {
        None
    }
}

fn resolve(event_loop: &ActiveEventLoop, screen: &Screen) -> (bool, Option<MonitorHandle>) {
    let monitors: Vec<MonitorHandle> = event_loop.available_monitors().collect();
    match screen {
        Screen::Window => (false, None),
        Screen::Named(sel) => match find_named(&monitors, sel) {
            Some(m) => (true, Some(m)),
            None => (false, None),
        },
        Screen::Monitor(i) => match monitors.get(*i) {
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

pub(super) fn monitors_json(event_loop: &ActiveEventLoop) -> serde_json::Value {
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
    serde_json::Value::Array(list)
}

impl App {
    pub(super) fn any_shown(&self) -> bool {
        self.screens.values().any(|s| s.shown)
    }

    pub(super) fn redraw_all(&self) {
        for sw in self.screens.values() {
            sw.window.request_redraw();
        }
    }

    pub(super) fn apply_screen(&mut self, event_loop: &ActiveEventLoop, id: &str) {
        let Some(sw) = self.screens.get_mut(id) else {
            return;
        };
        let w = sw.window.clone();
        let (full, monitor) = resolve(event_loop, &sw.screen);
        if matches!(sw.screen, Screen::Named(_)) && monitor.is_none() {
            w.set_visible(false);
            sw.is_full = false;
            println!("info: layar {id} tidak ditemukan, ditahan");
            return;
        }
        if full {
            w.set_decorations(false);
            if let Some(m) = &monitor {
                w.set_outer_position(m.position());
            }
            w.set_fullscreen(Some(Fullscreen::Borderless(monitor)));
            w.set_cursor_visible(false);
            if sw.shown {
                w.set_visible(true);
            }
        } else {
            w.set_fullscreen(None);
            w.set_decorations(true);
            w.set_cursor_visible(true);
            if sw.is_full || !sw.sized {
                let _ = w.request_inner_size(LogicalSize::new(1280.0, 720.0));
                sw.sized = true;
            }
        }
        sw.is_full = full;
        println!(
            "info: layar {id} {}",
            if full { "penuh" } else { "jendela" }
        );
    }

    pub(super) fn ensure_screen(&mut self, event_loop: &ActiveEventLoop, id: &str) -> bool {
        if self.screens.contains_key(id) {
            return true;
        }
        let Some(gpu) = self.gpu.as_ref() else {
            return false;
        };
        let attrs = Window::default_attributes()
            .with_title(format!("lentera_player - {id}"))
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_decorations(false)
            .with_visible(false);
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                println!("error: jendela {id} gagal dibuat: {e}");
                return false;
            }
        };
        let target = match gpu.create_target(window.clone()) {
            Ok(t) => t,
            Err(e) => {
                println!("error: surface {id} gagal dibuat: {e}");
                return false;
            }
        };
        self.ids.insert(window.id(), id.to_string());
        self.screens.insert(
            id.to_string(),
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
        true
    }
}