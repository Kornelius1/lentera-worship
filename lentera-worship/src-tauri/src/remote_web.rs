use std::{
    collections::HashMap,
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Query, State as AxState},
    http::{HeaderMap, StatusCode, header},
    response::{
        Html, IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures_util::StreamExt;
use qrcode::{QrCode, render::svg};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, Emitter};
use tokio::sync::watch;
use tokio_stream::wrappers::WatchStream;

const PAGE: &str = include_str!("../web/remote/remote-web.html");
const CSS: &str = include_str!("../web/remote/remote-web.css");
const JS: &str = include_str!("../web/remote/remote-web.js");
const PREFERRED_PORT: u16 = 8080;
const EMPTY_STATE: &str = r#"{"slides":[],"active":-1,"live":-1,"blanked":false,"clear":false}"#;
const MAX_FAILS: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(30);
const TOKEN_TTL: Duration = Duration::from_secs(12 * 3600);
const TEXT_MAX: usize = 120;
const TEXT_GAP: Duration = Duration::from_secs(10);
const MAX_TOTAL_FAILS: u32 = 20;
const ALL_CLIENTS: IpAddr = IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED);

struct Inner {
    pin: std::sync::Mutex<String>,
    tokens: std::sync::Mutex<HashMap<String, Instant>>,
    fails: std::sync::Mutex<HashMap<IpAddr, (u32, Instant)>>,
    port: u16,
    tx: watch::Sender<String>,
    epoch: watch::Sender<u64>,
    app: AppHandle,
    allow_preset: AtomicBool,
    allow_free: AtomicBool,
    last_text: std::sync::Mutex<HashMap<String, Instant>>,
}

#[derive(Clone)]
pub struct RemoteWeb(Arc<Inner>);

#[derive(Deserialize)]
struct LoginBody {
    pin: String,
}

#[derive(Serialize)]
struct LoginReply {
    token: String,
}

#[derive(Deserialize)]
struct TokenQuery {
    t: String,
}

#[derive(Deserialize)]
struct ActionBody {
    action: String,
    value: Option<i32>,
    text: Option<String>,
}

#[derive(Serialize)]
pub struct WebInfo {
    address: String,
    pin: String,
    qr: String,
}

fn make_pin() -> String {
    format!("{:06}", uuid::Uuid::new_v4().as_u128() % 1_000_000)
}

fn make_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn token_ok(web: &RemoteWeb, token: &str) -> bool {
    let mut tokens = web.0.tokens.lock().unwrap();
    tokens.retain(|_, t| t.elapsed() < TOKEN_TTL);
    tokens.contains_key(token)
}

fn lock_wait(fails: &mut HashMap<IpAddr, (u32, Instant)>, key: IpAddr, max: u32) -> Option<u64> {
    let (count, last) = fails.get(&key).copied()?;
    if count < max {
        return None;
    }
    let left = LOCKOUT.saturating_sub(last.elapsed());
    if left.is_zero() {
        fails.remove(&key);
        return None;
    }
    Some(left.as_secs() + 1)
}

async fn page() -> Html<&'static str> {
    Html(PAGE)
}

async fn css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        CSS,
    )
}

async fn js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        JS,
    )
}

async fn login(
    AxState(web): AxState<RemoteWeb>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<LoginBody>,
) -> Response {
    let ip = addr.ip();
    let mut fails = web.0.fails.lock().unwrap();
    let wait = lock_wait(&mut fails, ip, MAX_FAILS)
        .max(lock_wait(&mut fails, ALL_CLIENTS, MAX_TOTAL_FAILS));
    if let Some(wait) = wait {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, wait.to_string())],
        )
            .into_response();
    }
    if body.pin != *web.0.pin.lock().unwrap() {
        for key in [ip, ALL_CLIENTS] {
            let entry = fails.entry(key).or_insert((0, Instant::now()));
            entry.0 += 1;
            entry.1 = Instant::now();
        }
        return StatusCode::UNAUTHORIZED.into_response();
    }
    fails.remove(&ip);
    let token = make_token();
    web.0
        .tokens
        .lock()
        .unwrap()
        .insert(token.clone(), Instant::now());
    Json(LoginReply { token }).into_response()
}

fn submit_text(web: &RemoteWeb, token: &str, text: Option<String>) -> StatusCode {
    if !web.0.allow_free.load(Ordering::Relaxed) {
        return StatusCode::FORBIDDEN;
    }
    let clean: String = text
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let clean = clean.trim().to_string();
    if clean.is_empty() || clean.chars().count() > TEXT_MAX {
        return StatusCode::BAD_REQUEST;
    }
    {
        let mut last = web.0.last_text.lock().unwrap();
        last.retain(|_, t| t.elapsed() < TEXT_GAP);
        if last.contains_key(token) {
            return StatusCode::TOO_MANY_REQUESTS;
        }
        last.insert(token.to_string(), Instant::now());
    }
    let _ = web.0.app.emit_to(
        "main",
        "remote-message-request",
        serde_json::json!({ "id": uuid::Uuid::new_v4().to_string(), "text": clean }),
    );
    StatusCode::ACCEPTED
}

async fn post_action(
    AxState(web): AxState<RemoteWeb>,
    headers: HeaderMap,
    Json(body): Json<ActionBody>,
) -> StatusCode {
    let token = headers
        .get("x-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !token_ok(&web, &token) {
        return StatusCode::UNAUTHORIZED;
    }
    match body.action.as_str() {
        "next" | "prev" | "blank" | "clear" | "clearall" | "prop_clear" | "msg_hide" => {}
        "goto" | "bg" | "prop" => {
            if body.value.map_or(true, |v| v < 0) {
                return StatusCode::BAD_REQUEST;
            }
        }
        "msg_preset" => {
            if !web.0.allow_preset.load(Ordering::Relaxed) {
                return StatusCode::FORBIDDEN;
            }
            if body.value.map_or(true, |v| v < 0) {
                return StatusCode::BAD_REQUEST;
            }
        }
        "msg_text" => return submit_text(&web, &token, body.text),
        _ => return StatusCode::BAD_REQUEST,
    }
    crate::remote::dispatch(&web.0.app, &body.action, body.value);
    StatusCode::NO_CONTENT
}

async fn events(AxState(web): AxState<RemoteWeb>, Query(q): Query<TokenQuery>) -> Response {
    if !token_ok(&web, &q.t) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut changed = web.0.epoch.subscribe();
    let stream = WatchStream::new(web.0.tx.subscribe())
        .map(|json| Ok::<_, Infallible>(Event::default().data(json)))
        .take_until(async move {
            let _ = changed.changed().await;
        });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

pub fn start(app: &AppHandle) -> std::io::Result<()> {
    let listener = std::net::TcpListener::bind(("0.0.0.0", PREFERRED_PORT))
        .or_else(|_| std::net::TcpListener::bind(("0.0.0.0", 0)))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let (tx, _rx) = watch::channel(EMPTY_STATE.to_string());
    let (epoch, _er) = watch::channel(0u64);
    let web = RemoteWeb(Arc::new(Inner {
        pin: std::sync::Mutex::new(make_pin()),
        tokens: std::sync::Mutex::new(HashMap::new()),
        fails: std::sync::Mutex::new(HashMap::new()),
        port,
        tx,
        epoch,
        app: app.clone(),
        allow_preset: AtomicBool::new(true),
        allow_free: AtomicBool::new(false),
        last_text: std::sync::Mutex::new(HashMap::new()),
    }));
    app.manage(web.clone());
    let router = Router::new()
        .route("/", get(page))
        .route("/remote.css", get(css))
        .route("/remote.js", get(js))
        .route("/api/login", post(login))
        .route("/api/action", post(post_action))
        .route("/api/events", get(events))
        .with_state(web);
    tauri::async_runtime::spawn(async move {
        let l = tokio::net::TcpListener::from_std(listener).unwrap();
        let _ = axum::serve(
            l,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    Ok(())
}

#[tauri::command]
pub fn remote_web_state(web: State<RemoteWeb>, json: String) {
    web.0.tx.send_replace(json);
}

#[tauri::command]
pub fn remote_web_info(web: State<RemoteWeb>) -> Result<WebInfo, String> {
    let pin = web.0.pin.lock().unwrap().clone();
    let ip = local_ip_address::local_ip()
        .map(|i| i.to_string())
        .unwrap_or_else(|_| "127.0.0.1".into());
    let address = format!("http://{ip}:{}", web.0.port);
    let url = format!("{address}/?pin={pin}");
    let qr = QrCode::new(url.as_bytes())
        .map_err(|e| e.to_string())?
        .render::<svg::Color>()
        .min_dimensions(220, 220)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(WebInfo { address, pin, qr })
}

#[tauri::command]
pub fn remote_web_reset(web: State<RemoteWeb>) -> Result<WebInfo, String> {
    *web.0.pin.lock().unwrap() = make_pin();
    web.0.tokens.lock().unwrap().clear(); 
    web.0.last_text.lock().unwrap().clear();
    web.0.fails.lock().unwrap().clear();
    web.0.epoch.send_modify(|n| *n += 1);
    remote_web_info(web)
}

#[tauri::command]
pub fn remote_web_messages(web: State<RemoteWeb>, preset: bool, free: bool) {
    web.0.allow_preset.store(preset, Ordering::Relaxed);
    web.0.allow_free.store(free, Ordering::Relaxed);
}