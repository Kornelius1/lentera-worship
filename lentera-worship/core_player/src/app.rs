use std::collections::{HashMap, HashSet};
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
use crate::protocol::{Background, Cmd, MonitorSel};
use crate::renderer::{Gpu, Target};
use crate::scene::{LayerMask, Scene};
use crate::spout::{scaled_size, LayerId, SpoutOutput};
use crate::ndi_out::NdiOutput;

const AUDIENCE: &str = "audience";
macro_rules! scene {
    ($s:expr) => {
        $s.scenes.get_mut(AUDIENCE).expect("scene audience")
    };
}
const SPOUT_HEARTBEAT: Duration = Duration::from_secs(1);
const SPOUT_SETTLE: Duration = Duration::from_millis(500);

pub enum Command {
    Proto(Cmd),
    BgReady {
        screen: String,
        seq: u64,
        result: Result<Asset, String>,
    },
}

#[derive(Default)]
struct LayerStat {
    hot_until: Option<Instant>,
    last: Option<Instant>,
    sent: u32,
}

struct SpoutCfg {
    layers: Vec<(LayerId, Option<u32>)>,
    interval: Duration,
    next: Instant,
    since: Instant,
    state: HashMap<LayerId, LayerStat>,
}

struct PreviewCfg {
    w: u32,
    h: u32,
    path: String,
    interval: Duration,
    next: Instant,
    dirty: bool,
}

#[derive(Clone)]
enum Screen {
    Auto,
    Monitor(usize),
    Named(MonitorSel),
    Window,
}

struct ScreenWin {
    window: Arc<Window>,
    target: Target,
    screen: Screen,
    is_full: bool,
    sized: bool,
    shown: bool,
    frames: u32,
}

struct BgQueue {
    seq: u64,
    pending: Option<Background>,
    loading: bool,
    asked: Instant,
}

impl BgQueue {
    fn new() -> Self {
        Self {
            seq: 0,
            pending: None,
            loading: false,
            asked: Instant::now(),
        }
    }
}

pub struct App {
    gpu: Option<Gpu>,
    screens: HashMap<String, ScreenWin>,
    ids: HashMap<WindowId, String>,
    scenes: HashMap<String, Scene>,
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
    bgs: HashMap<String, BgQueue>,
    fps_at: Instant,
    mon_sig: String,
    mon_at: Instant,
    spout: Option<SpoutCfg>,
    spout_out: SpoutOutput,
    spout_offs: HashMap<LayerId, crate::renderer::Offscreen>,
    ndi: Option<SpoutCfg>,
    ndi_out: NdiOutput,
    ndi_offs: HashMap<LayerId, crate::renderer::Offscreen>,
}

fn sel_of(m: &MonitorHandle) -> MonitorSel {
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

fn monitors_json(event_loop: &ActiveEventLoop) -> serde_json::Value {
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
    pub fn new(proxy: EventLoopProxy<Command>) -> Self {
        Self {
            gpu: None,
            screens: HashMap::new(),
            ids: HashMap::new(),
            scenes: HashMap::from([(AUDIENCE.to_string(), Scene::new())]),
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
            bgs: HashMap::new(),
            fps_at: Instant::now(),
            mon_sig: String::new(),
            mon_at: Instant::now(),
            spout: None,
            spout_out: SpoutOutput::new(),
            spout_offs: HashMap::new(),
            ndi: None,
            ndi_out: NdiOutput::new(),
            ndi_offs: HashMap::new(),
        }
    }

    fn any_shown(&self) -> bool {
        self.screens.values().any(|s| s.shown)
    }

    fn redraw_all(&self) {
        for sw in self.screens.values() {
            sw.window.request_redraw();
        }
    }

    fn apply_screen(&mut self, event_loop: &ActiveEventLoop, id: &str) {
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

    fn handle(&mut self, event_loop: &ActiveEventLoop, cmd: Cmd) {
        let touched = match &cmd {
            Cmd::SetSlide(_) | Cmd::Blank { .. } => LayerMask::FOREGROUND,
            Cmd::SetBackground { .. } | Cmd::BackgroundVisible { .. } => LayerMask::BACKGROUND,
            Cmd::SetMessage { .. } => LayerMask::MESSAGE,
            Cmd::SetProp { .. } | Cmd::ClearProps { .. } => LayerMask::PROPS,
            Cmd::SetOutput(_) => LayerMask::ALL,
            _ => LayerMask::NONE,
        };
        self.spout_touch(touched);
        match cmd {
            Cmd::SetSlide(slide) => {
                let ids = self.targets(&slide.screen);
                if let Some(gpu) = &self.gpu {
                    for id in &ids {
                        if let Some(sc) = self.scenes.get_mut(id) {
                            sc.set_slide(gpu, slide.clone());
                        }
                    }
                }
            }
            Cmd::Blank { screen } => {
                for id in self.targets(&screen) {
                    if let Some(sc) = self.scenes.get_mut(&id) {
                        sc.clear_slide();
                    }
                }
            }
            Cmd::SetBackground { background, screen } => {
                for id in self.targets(&screen) {
                    self.request_background(&id, background.clone());
                }
            }
            Cmd::BackgroundVisible { visible, screen } => {
                for id in self.targets(&screen) {
                    if let Some(sc) = self.scenes.get_mut(&id) {
                        sc.set_background_visible(visible);
                    }
                }
            }
            Cmd::SetMessage { message, screen } => {
                for id in self.targets(&screen) {
                    if let Some(sc) = self.scenes.get_mut(&id) {
                        sc.set_message(message.clone());
                    }
                }
            }
            Cmd::SetProp { id, slide, screen } => {
                let ids = self.targets(&screen);
                if let Some(gpu) = &self.gpu {
                    for sid in &ids {
                        if let Some(sc) = self.scenes.get_mut(sid) {
                            sc.set_prop(gpu, id.clone(), slide.clone());
                        }
                    }
                }
            }
            Cmd::ClearProps { screen } => {
                for id in self.targets(&screen) {
                    if let Some(sc) = self.scenes.get_mut(&id) {
                        sc.clear_props();
                    }
                }
            }
            Cmd::SetTransition(t) => {
                for id in self.targets(&t.screen) {
                    if let Some(sc) = self.scenes.get_mut(&id) {
                        sc.set_transition(t.clone());
                    }
                }
            }
            Cmd::SetOutput(o) => {
                let ids = self.targets(&o.screen);
                for id in &ids {
                    if let Some(sc) = self.scenes.get_mut(id) {
                        sc.set_output(o.w, o.h);
                        if let Some(gpu) = &self.gpu {
                            sc.rebuild_text(gpu);
                        }
                    }
                }
                if let Some(f) = o.fps {
                    crate::ndi::FPS.store(f, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Cmd::Screen {
                screen,
                mode,
                index,
                monitor,
            } => {
                if !self.ensure_screen(event_loop, &screen) {
                    return;
                }
                let mut shown = false;
                if let Some(sw) = self.screens.get_mut(&screen) {
                    sw.screen = match (mode.as_str(), monitor) {
                        ("monitor", Some(sel)) => Screen::Named(sel),
                        ("monitor", None) => Screen::Monitor(index),
                        ("window", _) => Screen::Window,
                        _ => Screen::Auto,
                    };
                    shown = sw.shown;
                }
                if shown {
                    self.apply_screen(event_loop, &screen);
                }
            }
            Cmd::ListMonitors => println!("monitors: {}", monitors_json(event_loop)),
            Cmd::Show { screen, on } => {
                if on && !self.ensure_screen(event_loop, &screen) {
                    return;
                }
                if let Some(sw) = self.screens.get_mut(&screen) {
                    sw.shown = on;
                    sw.window.set_visible(on);
                }
                if on {
                    self.apply_screen(event_loop, &screen);
                }
            }
            Cmd::Spout { on, layers, fps } => {
                self.spout_offs.clear();
                self.spout_out.close_all();
                let specs: Vec<(LayerId, Option<u32>)> =
                    layers.iter().filter_map(|s| LayerId::parse_spec(s)).collect();
                self.spout = if on && !specs.is_empty() {
                    Some(SpoutCfg {
                        layers: specs,
                        interval: Duration::from_micros(1_000_000 / fps.clamp(1, 1000) as u64),
                        next: Instant::now(),
                        since: Instant::now(),
                        state: HashMap::new(),
                    })
                } else {
                    None
                };
            }
            Cmd::NdiOut {
                on,
                name,
                layers,
                fps,
            } => {
                self.ndi_offs.clear();
                self.ndi_out.close_all();
                self.ndi_out.configure(name, fps);
                let specs: Vec<(LayerId, Option<u32>)> =
                    layers.iter().filter_map(|s| LayerId::parse_spec(s)).collect();
                self.ndi = if on && !specs.is_empty() {
                    Some(SpoutCfg {
                        layers: specs,
                        interval: Duration::from_micros(1_000_000 / fps.clamp(1, 60) as u64),
                        next: Instant::now(),
                        since: Instant::now(),
                        state: HashMap::new(),
                    })
                } else {
                    None
                };
            }
            Cmd::SceneOwn { screen, on } => {
                if on {
                    self.scenes.entry(screen).or_insert_with(Scene::new);
                } else if screen != AUDIENCE {
                    self.scenes.remove(&screen);
                } else if screen != AUDIENCE {
                    self.scenes.remove(&screen);
                    self.bgs.remove(&screen);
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
        self.redraw_all();
    }

    fn pump_preview(&mut self, active: bool) {
        let shown = self.audience_ticked();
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
        if !shown {
            scene!(self).tick(gpu);
        }
        let t1 = Instant::now();
        scene!(self).prepare(gpu, p.w, p.h);
        let stale = self
            .offscreen
            .as_ref()
            .map_or(true, |o| o.w != p.w || o.h != p.h);
        if stale {
            self.offscreen = Some(gpu.new_offscreen(p.w, p.h));
        }
        if let Some(off) = self.offscreen.as_mut() {
            let (items, scissor) = scene!(self).build_items(p.w, p.h);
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

    fn apply_background(&mut self, id: &str, bg: Option<Background>, asset: Option<Asset>) {
        if let (Some(gpu), Some(sc)) = (self.gpu.as_ref(), self.scenes.get_mut(id)) {
            sc.set_background(gpu, bg, asset);
        }
    }

    fn request_background(&mut self, id: &str, bg: Option<Background>) {
        if !self.scenes.contains_key(id) {
            return;
        }
        let q = self.bgs.entry(id.to_string()).or_insert_with(BgQueue::new);
        let Some(b) = bg else {
            q.seq += 1;
            q.pending = None;
            self.apply_background(id, None, None);
            return;
        };
        if let Some(p) = &q.pending {
            if p.kind == b.kind && p.src == b.src {
                q.pending = Some(b);
                return;
            }
        }
        q.seq += 1;
        let same = self.scenes.get(id).map_or(false, |s| s.same_background(&b));
        if same || b.kind == "color" {
            q.pending = None;
            self.apply_background(id, Some(b), None);
            return;
        }
        match b.kind.as_str() {
            "video" | "image" => {
                q.asked = Instant::now();
                q.pending = Some(b);
                if !q.loading {
                    self.start_bg_load(id);
                }
            }
            "input" => {
                q.pending = None;
                self.apply_background(id, Some(b), None);
            }
            other => {
                q.pending = None;
                println!("info: latar {other} belum didukung");
            }
        }
    }

    fn start_bg_load(&mut self, id: &str) {
        let Some(q) = self.bgs.get_mut(id) else {
            return;
        };
        let Some(b) = q.pending.as_ref() else {
            return;
        };
        let as_clip = b.kind == "video" || b.src.to_ascii_lowercase().ends_with(".gif");
        let path = b.src.clone();
        let seq = q.seq;
        q.loading = true;
        let screen = id.to_string();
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
            let _ = proxy.send_event(Command::BgReady { screen, seq, result });
        });
    }

    fn ensure_screen(&mut self, event_loop: &ActiveEventLoop, id: &str) -> bool {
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

    fn pump_spout(&mut self) {
        let shown = self.any_shown();
        let has_preview = self.preview.is_some();
        let (Some(gpu), Some(cfg)) = (self.gpu.as_ref(), self.spout.as_mut()) else {
            return;
        };
        gpu.offscreen_poll();
        for (id, off) in self.spout_offs.iter_mut() {
            if off.in_flight {
                if let Some(rb) = gpu.offscreen_take(off) {
                    self.spout_out.send(*id, &rb);
                    if let Some(st) = cfg.state.get_mut(id) {
                        st.sent += 1;
                    }
                }
            }
        }
        if cfg.since.elapsed() >= Duration::from_secs(2) {
            let secs = cfg.since.elapsed().as_secs_f32();
            let top = cfg.state.values().map(|s| s.sent).max().unwrap_or(0);
            if top > 0 {
                println!("info: spout fps tertinggi {:.1}", top as f32 / secs);
            }
            for s in cfg.state.values_mut() {
                s.sent = 0;
            }
            cfg.since = Instant::now();
        }
        let now = Instant::now();
        if now < cfg.next {
            return;
        }
        if !shown && !has_preview {
            scene!(self).tick(gpu);
        }
        let out = scene!(self).output();
        for i in 0..cfg.layers.len() {
            let (id, height) = cfg.layers[i];
            let (w, h) = scaled_size(out, height);
            if self.spout_offs.get(&id).map_or(false, |o| o.in_flight) {
                continue;
            }
            let stale = self
                .spout_offs
                .get(&id)
                .map_or(true, |o| o.w != w || o.h != h);
            let mask = id.mask();
            let st = cfg.state.entry(id).or_default();
            let due = stale
                || st.hot_until.map_or(false, |t| now < t)
                || st.last.map_or(true, |t| now.duration_since(t) >= SPOUT_HEARTBEAT)
                || scene!(self).layer_active(mask);
            if !due {
                continue;
            }
            if stale {
                let mut off = gpu.new_offscreen(w, h);
                off.transparent = !matches!(id, LayerId::Background | LayerId::Combined);
                self.spout_offs.insert(id, off);
            }
            if mask.has(LayerMask::MESSAGE) {
                scene!(self).prepare(gpu, w, h);
            }
            if let Some(off) = self.spout_offs.get_mut(&id) {
                let (items, scissor) = scene!(self).build_items_masked(w, h, mask);
                gpu.offscreen_submit(off, scissor, &items);
                st.last = Some(now);
            }
        }
        cfg.next = (cfg.next + cfg.interval).max(now);
    }

    fn pump_ndi(&mut self) {
        let shown = self.any_shown();
        let has_preview = self.preview.is_some();
        let spout_on = self.spout.is_some();
        let (Some(gpu), Some(cfg)) = (self.gpu.as_ref(), self.ndi.as_mut()) else {
            return;
        };
        gpu.offscreen_poll();
        for (id, off) in self.ndi_offs.iter_mut() {
            if off.in_flight {
                if let Some(rb) = gpu.offscreen_take(off) {
                    self.ndi_out.send(*id, &rb);
                    if let Some(st) = cfg.state.get_mut(id) {
                        st.sent += 1;
                    }
                }
            }
        }
        let now = Instant::now();
        if now < cfg.next {
            return;
        }
        if !shown && !has_preview && !spout_on {
            scene!(self).tick(gpu);
        }
        let out = scene!(self).output();
        for i in 0..cfg.layers.len() {
            let (id, height) = cfg.layers[i];
            let (w, h) = scaled_size(out, height);
            if self.ndi_offs.get(&id).map_or(false, |o| o.in_flight) {
                continue;
            }
            let stale = self
                .ndi_offs
                .get(&id)
                .map_or(true, |o| o.w != w || o.h != h);
            let mask = id.mask();
            let st = cfg.state.entry(id).or_default();
            let due = stale
                || st.hot_until.map_or(false, |t| now < t)
                || st.last.map_or(true, |t| now.duration_since(t) >= SPOUT_HEARTBEAT)
                || scene!(self).layer_active(mask);
            if !due {
                continue;
            }
            if stale {
                let mut off = gpu.new_offscreen(w, h);
                off.transparent = !matches!(id, LayerId::Background | LayerId::Combined);
                self.ndi_offs.insert(id, off);
            }
            if mask.has(LayerMask::MESSAGE) {
                scene!(self).prepare(gpu, w, h);
            }
            if let Some(off) = self.ndi_offs.get_mut(&id) {
                let (items, scissor) = scene!(self).build_items_masked(w, h, mask);
                gpu.offscreen_submit(off, scissor, &items);
                st.last = Some(now);
            }
        }
        cfg.next = (cfg.next + cfg.interval).max(now);
    }

    fn spout_touch(&mut self, m: LayerMask) {
        let until = Instant::now() + SPOUT_SETTLE;
        for cfg in [self.spout.as_mut(), self.ndi.as_mut()].into_iter().flatten() {
            for (id, _) in &cfg.layers {
                if id.mask().has(m) {
                    cfg.state.entry(*id).or_default().hot_until = Some(until);
                }
            }
        }
    }

    fn out_wake(
        &self,
        cfg: &SpoutCfg,
        offs: &HashMap<LayerId, crate::renderer::Offscreen>,
    ) -> Option<Instant> {
        let now = Instant::now();
        if offs.values().any(|o| o.in_flight) {
            return Some(now + Duration::from_millis(5));
        }
        let audience = self.scenes.get(AUDIENCE);
        let mut earliest: Option<Instant> = None;
        for (id, _) in &cfg.layers {
            let st = cfg.state.get(id);
            let hot = st.and_then(|s| s.hot_until).map_or(false, |t| now < t);
            let active = audience.map_or(false, |s| s.layer_active(id.mask()));
            let t = if hot || active {
                cfg.next
            } else {
                st.and_then(|s| s.last)
                    .map_or(cfg.next, |l| l + SPOUT_HEARTBEAT)
            };
            earliest = Some(earliest.map_or(t, |e| e.min(t)));
        }
        earliest.map(|t| t.max(cfg.next))
    }

    fn targets(&self, screen: &Option<String>) -> Vec<String> {
        match screen {
            Some(id) => vec![id.clone()],
            None => vec![AUDIENCE.to_string()],
        }
    }

    fn scene_key(&self, id: &str) -> String {
        if self.scenes.contains_key(id) {
            id.to_string()
        } else {
            AUDIENCE.to_string()
        }
    }

    fn audience_ticked(&self) -> bool {
        self.screens
            .iter()
            .any(|(id, s)| s.shown && self.scene_key(id) == AUDIENCE)
    }
}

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
                let (items, scissor) = scene.build_items(w, h);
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