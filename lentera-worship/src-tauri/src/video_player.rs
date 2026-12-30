use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager, State};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EXE_NAME: &str = "core_player.exe";
const ENV_EXE: &str = "LENTERA_PLAYER_EXE";
const EVENT_STATUS: &str = "player-status";

static FRAME_LOCK: Mutex<()> = Mutex::new(());
static PLAYER_EXE: OnceLock<PathBuf> = OnceLock::new();

struct Running {
    child: Child,
    stdin: ChildStdin,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "{{\"cmd\":\"quit\"}}");
        let _ = self.stdin.flush();
        for _ in 0..30 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Player {
    inner: Mutex<Option<Running>>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex.lock().map_err(|e| e.to_string())
}

fn dll_dir(app: &AppHandle) -> Option<PathBuf> {
    let mut tries: Vec<PathBuf> = Vec::new();
    #[cfg(debug_assertions)]
    {
        tries.push(PathBuf::from("player"));
        tries.push(PathBuf::from("src-tauri/player"));
    }
    if let Ok(dir) = app.path().resource_dir() {
        tries.push(dir.join("player"));
    }
    tries.into_iter().find(|p| {
        std::fs::read_dir(p).is_ok_and(|rd| {
            rd.flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("avcodec"))
        })
    })
}

fn find_exe(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var(ENV_EXE) {
        let p = PathBuf::from(p);
        if p.exists() {
            return Ok(p);
        }
    }

    let mut tries: Vec<PathBuf> = Vec::new();
    #[cfg(debug_assertions)]
    {
        tries.push(PathBuf::from("../target/release").join(EXE_NAME));
        tries.push(PathBuf::from("../../target/release").join(EXE_NAME));
    }
    if let Ok(dir) = app.path().resource_dir() {
        tries.push(dir.join("player").join(EXE_NAME));
    }

    if let Some(found) = tries.iter().find(|p| p.exists()) {
        return Ok(found.clone());
    }

    let tried: Vec<String> = tries.iter().map(|p| p.display().to_string()).collect();
    Err(format!(
        "{EXE_NAME} tidak ditemukan, atur {ENV_EXE} (dicoba: {})",
        tried.join(", ")
    ))
}

pub fn exe_path(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(p) = PLAYER_EXE.get() {
        return Ok(p.clone());
    }
    let found = find_exe(app)?;
    let _ = PLAYER_EXE.set(found.clone());
    Ok(found)
}

fn player_command(app: &AppHandle, exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(dir) = dll_dir(app).and_then(|d| std::path::absolute(d).ok()) {
        paths.push(dir);
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        paths.push(dir);
    }
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    if let Ok(joined) = std::env::join_paths(paths) {
        cmd.env("PATH", joined);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn forward_lines<R>(app: &AppHandle, reader: R, prefix: &'static str, on_end: Option<&'static str>)
where
    R: Read + Send + 'static,
{
    let app = app.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            let _ = app.emit(EVENT_STATUS, format!("{prefix}{line}"));
        }
        if let Some(msg) = on_end {
            let _ = app.emit(EVENT_STATUS, msg);
        }
    });
}

fn spawn(app: &AppHandle) -> Result<Running, String> {
    let exe = exe_path(app)?;
    let mut cmd = player_command(app, &exe);
    if let Some(dir) = crate::ndi::runtime_dir() {
        cmd.env("LENTERA_NDI_DIR", dir);
    }
    if let Some(dir) = dll_dir(app).and_then(|d| std::path::absolute(d).ok()) {
        let old = std::env::var("PATH").unwrap_or_default();
        cmd.env("PATH", format!("{};{old}", dir.display()));
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gagal menjalankan pemutar: {e}"))?;

    let stdin = child.stdin.take().ok_or("stdin pemutar tidak tersedia")?;
    let stdout = child.stdout.take().ok_or("stdout pemutar tidak tersedia")?;

    if let Some(stderr) = child.stderr.take() {
        forward_lines(app, stderr, "error: ", None);
    }
    forward_lines(app, stdout, "", Some("info: pemutar berhenti"));

    Ok(Running { child, stdin })
}

pub fn send(app: &AppHandle, player: &Player, line: &str) -> Result<bool, String> {
    let mut guard = lock(&player.inner)?;

    let dead = guard
        .as_mut()
        .is_some_and(|r| r.child.try_wait().map(|s| s.is_some()).unwrap_or(true));
    if dead {
        *guard = None;
    }

    let fresh = guard.is_none();
    if fresh {
        *guard = Some(spawn(app)?);
    }

    let running = guard.as_mut().ok_or("pemutar tidak tersedia")?;
    let result = writeln!(running.stdin, "{line}").and_then(|_| running.stdin.flush());
    if let Err(e) = result {
        *guard = None;
        return Err(format!("gagal mengirim ke pemutar: {e}"));
    }
    Ok(fresh)
}

#[tauri::command]
pub fn native_send(
    app: AppHandle,
    player: State<'_, Player>,
    line: String,
) -> Result<bool, String> {
    send(&app, &player, &line)
}

#[tauri::command]
pub fn native_quit(player: State<'_, Player>) -> Result<(), String> {
    *lock(&player.inner)? = None;
    Ok(())
}

fn frame_cache_name(path: &str, at: &str) -> String {
    let stamp = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut hasher = DefaultHasher::new();
    (path, stamp, at).hash(&mut hasher);
    format!("{:016x}.png", hasher.finish())
}

#[tauri::command]
pub async fn video_frame_preview(
    app: AppHandle,
    path: String,
    at: Option<String>,
) -> Result<String, String> {
    let at = at.unwrap_or_else(|| "0".to_string());
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("frames");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let out = dir.join(frame_cache_name(&path, &at));
    let out_str = out.to_string_lossy().into_owned();
    if out.exists() {
        return Ok(out_str);
    }

    let exe = exe_path(&app)?;
    let dst = out.clone();
    let app2 = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = FRAME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        player_command(&app2, &exe)
            .arg("--frame")
            .arg(&path)
            .arg(&dst)
            .arg("--at")
            .arg(&at)
            .output()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    Ok(out_str)
}
