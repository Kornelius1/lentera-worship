use std::collections::HashMap;
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;

use crate::protocol::Cmd;
use crate::scene::{LayerMask, Scene};
use crate::spout::LayerId;

use super::outputs::SpoutCfg;
use super::preview_pump::PreviewCfg;
use super::screens::{monitors_json, Screen};
use super::lower_third::lower_third;
use super::{App, AUDIENCE, STREAM};

impl App {
    pub(super) fn handle(&mut self, event_loop: &ActiveEventLoop, cmd: Cmd) {
        let touched = match &cmd {
            Cmd::SetSlide(_) | Cmd::Blank { .. } | Cmd::BuildStep { .. } => LayerMask::FOREGROUND,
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
                    if ids.iter().any(|id| id == AUDIENCE) {
                        if let Some(sc) = self.scenes.get_mut(STREAM) {
                            sc.set_slide(gpu, lower_third(&slide));
                        }
                    }                    
                }
            }
            Cmd::Blank { screen } => {
                let mut ids = self.targets(&screen);
                if ids.iter().any(|id| id == AUDIENCE) {
                    ids.push(STREAM.to_string());
                }
                for id in ids {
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
                let mut ids = self.targets(&o.screen);
                if ids.iter().any(|id| id == AUDIENCE) {
                    ids.push(STREAM.to_string());
                }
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
            Cmd::Spout { 
                on, 
                layers, 
                fps, 
                instant, 
                lower_third: stream_theme,
            } => {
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
                        instant,
                        lower_third: stream_theme,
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
                instant,
                lower_third: stream_theme,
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
                        instant,
                        lower_third: stream_theme,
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
                    self.bgs.remove(&screen);
                }
            }
            Cmd::Quit => {
                self.spout_out.close_all();
                self.ndi_out.close_all();
                event_loop.exit();
            }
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
            Cmd::BuildStep { screen } => {
                let mut ids = self.targets(&screen);
                if ids.iter().any(|id| id == AUDIENCE) {
                    ids.push(STREAM.to_string());
                }
                for id in ids {
                    if let Some(sc) = self.scenes.get_mut(&id) {
                        sc.build_step();
                    }
                }
            }
            Cmd::AudienceLook { bits, instant, lower_third } => {
                self.audience_look = (bits, instant, lower_third);
                for sw in self.screens.values() {
                    sw.window.request_redraw();
                }
            }                        
        }
        if let Some(p) = self.preview.as_mut() {
            p.next = Instant::now();
            p.dirty = true;
        }
        self.redraw_all();
    }
}