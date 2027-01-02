use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct MonitorSel {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    #[serde(rename = "fontFamily")]
    pub font_family: Option<String>,
    #[serde(rename = "fontSize")]
    pub font_size: Option<f32>,
    pub color: Option<String>,
    pub align: Option<String>,
    pub valign: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Run {
    pub text: String,
    #[serde(default)]
    pub sup: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BuildIn {
    pub effect: String,
    #[serde(default)]
    pub delay: u32,
    #[serde(default)]
    pub click: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Layer {
    pub kind: String,
    pub rect: Rect,
    #[serde(default)]
    pub z: i32,
    pub opacity: Option<f32>,
    pub rotation: Option<f32>,
    pub inner: Option<Rect>,
    pub scale: Option<String>,
    pub color: Option<String>,
    pub path: Option<String>,
    pub status: Option<String>,
    pub looped: Option<bool>,
    pub alpha_mode: Option<u8>,
    pub text: Option<String>,
    pub runs: Option<Vec<Run>>,
    pub style: Option<TextStyle>,
    pub input: Option<serde_json::Value>,
    pub build_in: Option<BuildIn>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Slide {
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub screen: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Background {
    pub kind: String,
    pub src: String,
    #[serde(rename = "loop", default = "yes")]
    pub looped: bool,
    #[serde(default = "full")]
    pub opacity: f32,
    pub scale: Option<String>,
    pub input: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub mode: String,
    pub pos: Option<String>,
    #[serde(default)]
    pub size: f32,
    pub speed: Option<f32>,
    pub color: Option<String>,
    pub bg: Option<String>,
    #[serde(default)]
    pub visible: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Transition {
    pub fg: String,
    pub bg: String,
    #[serde(rename = "msFg")]
    pub ms_fg: u32,
    #[serde(rename = "msBg")]
    pub ms_bg: u32,
    #[serde(default)]
    pub screen: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Output {
    pub w: u32,
    pub h: u32,
    pub fps: Option<u32>,
    #[serde(default)]
    pub screen: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Cmd {
    SetSlide(Slide),
    Blank {
        #[serde(default)]
        screen: Option<String>,
    },
    SetBackground {
        background: Option<Background>,
        #[serde(default)]
        screen: Option<String>,
    },
    BackgroundVisible {
        visible: bool,
        #[serde(default)]
        screen: Option<String>,
    },
    SetMessage {
        message: Option<Message>,
        #[serde(default)]
        screen: Option<String>,
    },
    SetTransition(Transition),
    SetOutput(Output),
    Screen {
        #[serde(default = "audience")]
        screen: String,
        #[serde(default)]
        mode: String,
        #[serde(default)]
        index: usize,
        #[serde(default)]
        monitor: Option<MonitorSel>,
    },
    ListMonitors,
    Spout {
        on: bool,
        layers: Vec<String>,
        fps: u32,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        lower_third: bool,        
    },    
    NdiOut {
        on: bool,
        name: String,
        layers: Vec<String>,
        fps: u32,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        lower_third: bool,
    },
    Quit,
    Show {
        #[serde(default = "audience")]
        screen: String,
        on: bool,
    },
    Preview {
        on: bool,
        w: u32,
        h: u32,
        path: String,
        fps: u32,
    },
    SetProp {
        id: String,
        slide: Option<Slide>,
        #[serde(default)]
        screen: Option<String>,
    },
    ClearProps {
        #[serde(default)]
        screen: Option<String>,
    },
    SceneOwn {
        screen: String,
        on: bool,
    },
    BuildStep {
        #[serde(default)]
        screen: Option<String>,
    },    
    AudienceLook {
        bits: u8,
        instant: bool,
        lower_third: bool,
    },    
}

fn yes() -> bool {
    true
}

fn full() -> f32 {
    1.0
}

fn audience() -> String {
    "audience".to_string()
}
