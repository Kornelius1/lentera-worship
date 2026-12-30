use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::Duration;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use rosc::{OscMessage, OscPacket, OscType};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{data_dir, jsonfile};

const FILE: &str = "remote.json";
const COMPANION_FILE: &[u8] = include_bytes!("../assets/lentera.companionconfig");

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteConfig {
    osc_in_enabled: bool,
    osc_in_port: u16,
    osc_in_allow: String,
    osc_out_enabled: bool,
    osc_out_host: String,
    osc_out_port: u16,
    midi_in_port: String,
    midi_out_port: String,
    midi_channel: u8,
    midi_out_base: u8,
    note_next: u8,
    note_prev: u8,
    note_clear: u8,
    note_blank: u8,
    note_clearall: u8,
    note_clear_background: u8,
    note_clear_foreground: u8,
    note_clear_props: u8,
    note_clear_message: u8,
    note_slide_goto: u8,
    note_bg_goto: u8,
    note_bg_next: u8,
    note_bg_prev: u8,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            osc_in_enabled: false,
            osc_in_port: 8000,
            osc_in_allow: String::new(),
            osc_out_enabled: false,
            osc_out_host: "127.0.0.1".into(),
            osc_out_port: 7700,
            midi_in_port: String::new(),
            midi_out_port: String::new(),
            midi_channel: 0,
            midi_out_base: 36,
            note_next: 60,
            note_prev: 61,
            note_clear: 62,
            note_blank: 63,
            note_clearall: 64,
            note_clear_background: 65,
            note_clear_foreground: 66,
            note_clear_props: 67,
            note_clear_message: 68,
            note_slide_goto: 69,
            note_bg_goto: 70,
            note_bg_next: 71,
            note_bg_prev: 72,
        }
    }
}

#[derive(Serialize)]
pub struct MidiPorts {
    inputs: Vec<String>,
    outputs: Vec<String>,
}

#[derive(Clone, Serialize)]
struct RemoteAction {
    action: String,
    value: Option<i32>,
}

#[derive(Default)]
pub struct RemoteState {
    config: Mutex<RemoteConfig>,
    osc_out: Mutex<Option<UdpSocket>>,
    midi_out: Mutex<Option<MidiOutputConnection>>,
    midi_in: Mutex<Option<MidiInputConnection<()>>>,
    osc_in: Mutex<Option<(Arc<AtomicBool>, JoinHandle<()>)>>,
}

pub(crate) fn dispatch(app: &AppHandle, action: &str, value: Option<i32>) {
    let _ = app.emit_to(
        "main",
        "remote-action",
        RemoteAction {
            action: action.to_string(),
            value,
        },
    );
}

fn handle_osc(app: &AppHandle, msg: OscMessage) {
    let arg = msg.args.first().and_then(|a| match a {
        OscType::Int(i) => Some(*i),
        OscType::Float(f) => Some(*f as i32),
        _ => None,
    });
    let takes_number = matches!(
        msg.addr.as_str(),
        "/slide/goto" | "/slide/number" | "/background/goto"
    );
    if !takes_number && arg == Some(0) {
        return;
    }
    match msg.addr.as_str() {
        "/slide/next" => dispatch(app, "next", None),
        "/slide/prev" => dispatch(app, "prev", None),
        "/slide/goto" => dispatch(app, "goto", arg),
        "/clear" => dispatch(app, "clear", None),
        "/clear/background" => dispatch(app, "clear-background", None),
        "/clear/foreground" => dispatch(app, "clear-foreground", None),
        "/clear/props" => dispatch(app, "clear-props", None),
        "/clear/message" => dispatch(app, "clear-message", None),
        "/clearall" => dispatch(app, "clearall", None),
        "/blank" => dispatch(app, "blank", None),
        "/slide/number" => dispatch(app, "goto-slide-number", arg),
        "/background/goto" => dispatch(app, "goto-background", arg),
        "/background/next" => dispatch(app, "background-next", None),
        "/background/prev" => dispatch(app, "background-prev", None),
        _ => {}
    }
}

fn handle_packet(app: &AppHandle, packet: OscPacket) {
    match packet {
        OscPacket::Message(m) => handle_osc(app, m),
        OscPacket::Bundle(b) => b.content.into_iter().for_each(|p| handle_packet(app, p)),
    }
}

fn start_osc_in(
    app: AppHandle,
    port: u16,
    allow: Vec<IpAddr>,
) -> std::io::Result<(Arc<AtomicBool>, JoinHandle<()>)> {
    let bind = if allow.is_empty() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let sock = UdpSocket::bind((bind, port))?;
    sock.set_read_timeout(Some(Duration::from_millis(200)))?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = std::thread::spawn(move || {
        let mut buf = [0u8; rosc::decoder::MTU];
        while !flag.load(Ordering::Relaxed) {
            if let Ok((n, from)) = sock.recv_from(&mut buf) {
                if !from.ip().is_loopback() && !allow.contains(&from.ip()) {
                    continue;
                }
                if let Ok((_, packet)) = rosc::decoder::decode_udp(&buf[..n]) {
                    handle_packet(&app, packet);
                }
            }
        }
    });
    Ok((stop, handle))
}

fn start_midi_in(app: AppHandle, cfg: &RemoteConfig) -> Option<MidiInputConnection<()>> {
    let mut input = MidiInput::new("lentera-in").ok()?;
    input.ignore(Ignore::None);
    let port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).ok().as_deref() == Some(cfg.midi_in_port.as_str()))?;
    let map: [(u8, &'static str); 13] = [
        (cfg.note_next, "next"),
        (cfg.note_prev, "prev"),
        (cfg.note_clear, "clear"),
        (cfg.note_blank, "blank"),
        (cfg.note_clearall, "clearall"),
        (cfg.note_clear_background, "clear-background"),
        (cfg.note_clear_foreground, "clear-foreground"),
        (cfg.note_clear_props, "clear-props"),
        (cfg.note_clear_message, "clear-message"),
        (cfg.note_slide_goto, "goto-slide-number"),
        (cfg.note_bg_goto, "goto-background"),
        (cfg.note_bg_next, "background-next"),
        (cfg.note_bg_prev, "background-prev"),
    ];
    let note_on = 0x90 | (cfg.midi_channel & 0x0F);
    input
        .connect(
            &port,
            "lentera-in",
            move |_, msg, _| {
                if msg.len() == 3 && msg[0] == note_on && msg[2] > 0 {
                    if let Some((_, a)) = map.iter().find(|(n, _)| *n == msg[1]) {
                        let value = a.starts_with("goto-").then_some(msg[2] as i32);
                        dispatch(&app, a, value);
                    }
                }
            },
            (),
        )
        .ok()
}

fn start_midi_out(name: &str) -> Option<MidiOutputConnection> {
    let out = MidiOutput::new("lentera-out").ok()?;
    let port = out
        .ports()
        .into_iter()
        .find(|p| out.port_name(p).ok().as_deref() == Some(name))?;
    out.connect(&port, "lentera-out").ok()
}

fn apply(app: &AppHandle) -> Vec<String> {
    let state = app.state::<RemoteState>();
    let cfg = state.config.lock().unwrap().clone();
    let mut errors = Vec::new();

    if let Some((stop, handle)) = state.osc_in.lock().unwrap().take() {
        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
    }
    if cfg.osc_in_enabled {
        let mut allow = Vec::new();
        for item in cfg.osc_in_allow.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match item.parse::<IpAddr>() {
                Ok(ip) => allow.push(ip),
                Err(_) => errors.push(format!("Invalid allowed IP: {item}")),
            }
        }
        match start_osc_in(app.clone(), cfg.osc_in_port, allow) {
            Ok(v) => *state.osc_in.lock().unwrap() = Some(v),
            Err(e) => errors.push(format!("OSC input port {}: {e}", cfg.osc_in_port)),
        }
    }

    *state.osc_out.lock().unwrap() = if cfg.osc_out_enabled {
        UdpSocket::bind("0.0.0.0:0").ok()
    } else {
        None
    };

    *state.midi_in.lock().unwrap() = None;
    if !cfg.midi_in_port.is_empty() {
        match start_midi_in(app.clone(), &cfg) {
            Some(c) => *state.midi_in.lock().unwrap() = Some(c),
            None => errors.push(format!("MIDI input not found: {}", cfg.midi_in_port)),
        }
    }

    *state.midi_out.lock().unwrap() = None;
    if !cfg.midi_out_port.is_empty() {
        match start_midi_out(&cfg.midi_out_port) {
            Some(c) => *state.midi_out.lock().unwrap() = Some(c),
            None => errors.push(format!("MIDI output not found: {}", cfg.midi_out_port)),
        }
    }

    if !cfg.midi_in_port.is_empty() && cfg.midi_in_port == cfg.midi_out_port {
        errors.push("Input and output MIDI use the same port".into());
    }
    errors
}

pub fn start(app: &AppHandle) {
    let cfg = data_dir::data_dir(app)
        .ok()
        .and_then(|d| jsonfile::load::<RemoteConfig>(&d, FILE))
        .unwrap_or_default();
    app.manage(RemoteState {
        config: Mutex::new(cfg),
        ..Default::default()
    });
    let _ = apply(app);
}

#[tauri::command]
pub fn remote_config_get(state: State<RemoteState>) -> RemoteConfig {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
pub fn remote_config_set(
    app: AppHandle,
    state: State<RemoteState>,
    mut config: RemoteConfig,
) -> Result<Vec<String>, String> {
    config.midi_channel = config.midi_channel.min(15);
    config.midi_out_base = config.midi_out_base.min(127);
    let dir = data_dir::data_dir(&app)?;
    jsonfile::save(&dir, FILE, &config)?;
    *state.config.lock().unwrap() = config;
    Ok(apply(&app))
}

#[tauri::command]
pub fn remote_midi_ports() -> MidiPorts {
    let inputs = MidiInput::new("lentera-list")
        .map(|m| {
            m.ports()
                .iter()
                .filter_map(|p| m.port_name(p).ok())
                .collect()
        })
        .unwrap_or_default();
    let outputs = MidiOutput::new("lentera-list")
        .map(|m| {
            m.ports()
                .iter()
                .filter_map(|p| m.port_name(p).ok())
                .collect()
        })
        .unwrap_or_default();
    MidiPorts { inputs, outputs }
}

#[tauri::command]
pub fn remote_slide_changed(app: AppHandle, index: u32) {
    let state = app.state::<RemoteState>();
    let cfg = state.config.lock().unwrap().clone();

    if let Some(sock) = state.osc_out.lock().unwrap().as_ref() {
        let msg = OscPacket::Message(OscMessage {
            addr: "/slide/changed".into(),
            args: vec![OscType::Int(index as i32)],
        });
        if let Ok(bytes) = rosc::encoder::encode(&msg) {
            let _ = sock.send_to(&bytes, (cfg.osc_out_host.as_str(), cfg.osc_out_port));
        }
    }

    let note = (cfg.midi_out_base as u32 + index).min(127) as u8;
    let ch = cfg.midi_channel & 0x0F;
    if let Some(conn) = state.midi_out.lock().unwrap().as_mut() {
        let _ = conn.send(&[0x90 | ch, note, 127]);
    } else {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        let state = handle.state::<RemoteState>();
        if let Some(conn) = state.midi_out.lock().unwrap().as_mut() {
            let _ = conn.send(&[0x80 | ch, note, 0]);
        };
    });
}

#[tauri::command]
pub fn remote_companion_export(app: AppHandle) -> Result<String, String> {
    let path = app
        .path()
        .download_dir()
        .map_err(|e| e.to_string())?
        .join("lentera.companionconfig");
    std::fs::write(&path, COMPANION_FILE).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}