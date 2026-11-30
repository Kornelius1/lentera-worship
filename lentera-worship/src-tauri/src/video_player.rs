use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::hash::{Hash, Hasher};
use tauri::Manager;

use tauri::{AppHandle, Emitter, State};

static FRAME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Running {
    child: Child,
    stdin: ChildStdin,
}

impl Drop for Running {
    fn drop(&mut self) {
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

pub fn exe_path() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("LENTERA_PLAYER_EXE") {
        return Ok(PathBuf::from(p));
    }
    let mut tries = vec![
        PathBuf::from("../core_player/target/release/core_player.exe"),
        PathBuf::from("../../core_player/target/release/core_player.exe"),
    ];
    if let Ok(me) = std::env::current_exe() {
        if let Some(dir) = me.parent() {
            tries.push(dir.join("core_player.exe"));
            tries.push(dir.join("resources").join("player").join("core_player.exe"));
        }
    }
    tries
        .into_iter()
        .find(|p| p.exists())
        .ok_or_else(|| "core_player.exe tidak ditemukan, atur LENTERA_PLAYER_EXE".to_string())
}

fn spawn(app: &AppHandle) -> Result<Running, String> {
    let mut cmd = Command::new(exe_path()?);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("gagal menjalankan pemutar: {e}"))?;
    let stdin = child.stdin.take().ok_or("stdin pemutar tidak tersedia")?;
    let stdout = child.stdout.take().ok_or("stdout pemutar tidak tersedia")?;
    if let Some(stderr) = child.stderr.take() {
        let h = app.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else {
                    break;
                };
                let _ = h.emit("player-status", format!("error: {line}"));
            }
        });
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else {
                break;
            };
            let _ = handle.emit("player-status", line);
        }
        let _ = handle.emit("player-status", "info: pemutar berhenti");
    });
    Ok(Running { child, stdin })
}

pub fn send(app: &AppHandle, player: &Player, line: &str) -> Result<bool, String> {
    let mut guard = player.inner.lock().map_err(|e| e.to_string())?;
    let dead = match guard.as_mut() {
        Some(r) => r.child.try_wait().map(|s| s.is_some()).unwrap_or(true),
        None => false,
    };
    if dead {
        *guard = None;
    }
    let mut fresh = false;
    if guard.is_none() {
        *guard = Some(spawn(app)?);
        fresh = true;
    }
    let result = {
        let r = guard.as_mut().unwrap();
        writeln!(r.stdin, "{line}").and_then(|_| r.stdin.flush())
    };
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
    let mut guard = player.inner.lock().map_err(|e| e.to_string())?;
    *guard = None;
    Ok(())
}

#[tauri::command]
pub async fn video_frame_preview(app: AppHandle, path: String) -> Result<String, String> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("frames");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&path, stamp).hash(&mut h);
    let out = dir.join(format!("{:016x}.png", h.finish()));
    if out.exists() {
        return Ok(out.to_string_lossy().into_owned());
    }
    let exe = exe_path()?;
    let (src, dst) = (path.clone(), out.clone());
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _guard = FRAME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = Command::new(exe);
        cmd.arg("--frame").arg(&src).arg(&dst);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.output()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    Ok(out.to_string_lossy().into_owned())
}