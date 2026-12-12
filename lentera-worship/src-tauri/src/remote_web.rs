use std::{convert::Infallible, sync::Arc};

use axum::{
    Json, Router,
    extract::{Query, State as AxState},
    http::StatusCode,
    response::{
        Html, IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures_util::StreamExt;
use qrcode::{QrCode, render::svg};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::sync::watch;
use tokio_stream::wrappers::WatchStream;

const PAGE: &str = include_str!("remote_web.html");
const PREFERRED_PORT: u16 = 8080;
const EMPTY_STATE: &str = r#"{"slides":[],"active":-1,"live":-1,"blanked":false,"clear":false}"#;

struct Inner {
    pin: std::sync::Mutex<String>,
    port: u16,
    tx: watch::Sender<String>,
    epoch: watch::Sender<u64>,
    app: AppHandle,
}

#[derive(Clone)]
pub struct RemoteWeb(Arc<Inner>);

#[derive(Deserialize)]
struct Auth {
    pin: String,
}

#[derive(Deserialize)]
struct ActionBody {
    action: String,
    value: Option<i32>,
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

async fn page() -> Html<&'static str> {
    Html(PAGE)
}

async fn post_action(
    AxState(web): AxState<RemoteWeb>,
    Query(auth): Query<Auth>,
    Json(body): Json<ActionBody>,
) -> StatusCode {
    if auth.pin != *web.0.pin.lock().unwrap() {
        return StatusCode::UNAUTHORIZED;
    }
    if !matches!(
        body.action.as_str(),
        "next" | "prev" | "goto" | "blank" | "clear" | "clearall"
    ) {
        return StatusCode::BAD_REQUEST;
    }
    crate::remote::dispatch(&web.0.app, &body.action, body.value);
    StatusCode::NO_CONTENT
}

async fn events(AxState(web): AxState<RemoteWeb>, Query(auth): Query<Auth>) -> Response {
    if auth.pin != *web.0.pin.lock().unwrap() {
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
        port,
        tx,
        epoch,
        app: app.clone(),
    }));
    app.manage(web.clone());
    let router = Router::new()
        .route("/", get(page))
        .route("/api/action", post(post_action))
        .route("/api/events", get(events))
        .with_state(web);
    tauri::async_runtime::spawn(async move {
        let l = tokio::net::TcpListener::from_std(listener).unwrap();
        let _ = axum::serve(l, router).await;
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
    web.0.epoch.send_modify(|n| *n += 1);
    remote_web_info(web)
}