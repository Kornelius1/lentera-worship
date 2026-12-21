use std::collections::HashMap;
use std::time::Instant;

use winit::event_loop::EventLoopProxy;
use winit::window::WindowId;

use crate::assets::Asset;
use crate::ndi_out::NdiOutput;
use crate::renderer::{Gpu, Offscreen};
use crate::scene::Scene;
use crate::spout::{LayerId, SpoutOutput};

const AUDIENCE: &str = "audience";

macro_rules! scene {
    ($s:expr) => {
        $s.scenes.get_mut(AUDIENCE).expect("scene audience")
    };
}

mod backgrounds;
mod commands;
mod handler;
mod outputs;
mod preview_pump;
mod screens;

use backgrounds::BgQueue;
use outputs::SpoutCfg;
use preview_pump::PreviewCfg;
use screens::ScreenWin;

pub enum Command {
    Proto(crate::protocol::Cmd),
    BgReady {
        screen: String,
        seq: u64,
        result: Result<Asset, String>,
    },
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
    offscreen: Option<Offscreen>,
    proxy: EventLoopProxy<Command>,
    bgs: HashMap<String, BgQueue>,
    fps_at: Instant,
    mon_sig: String,
    mon_at: Instant,
    spout: Option<SpoutCfg>,
    spout_out: SpoutOutput,
    spout_offs: HashMap<LayerId, Offscreen>,
    ndi: Option<SpoutCfg>,
    ndi_out: NdiOutput,
    ndi_offs: HashMap<LayerId, Offscreen>,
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
        self.spout.is_some()
            || self.ndi.is_some()
            || self
                .screens
                .iter()
                .any(|(id, s)| s.shown && self.scene_key(id) == AUDIENCE)
    }
}

//hapus
pub fn trace(step: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("core_player_quit.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{} {step}", std::process::id());
    }
}

pub static STAGE: std::sync::Mutex<&str> = std::sync::Mutex::new("-");

pub fn stage(s: &'static str) {
    *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}