use crate::groups::{self, Group, Item, Store};
use crate::store_ops::Outcome;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
};
use tauri::{Manager, State};

const FILE: &str = "library.json";

pub struct LibState(pub Mutex<Store>);

impl LibState {
    pub fn load(dir: &Path) -> Self {
        Self(Mutex::new(groups::load(dir, FILE).unwrap_or_default()))
    }
}

#[derive(Serialize)]
pub struct Reply<T: Serialize> {
    result: T,
    store: Store,
}

#[derive(Deserialize)]
pub struct TagArg {
    name: String,
    color: String,
}

fn frame_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn hash_path(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn extract_rgba_frame(path: &str) -> Result<String, String> {
    let info = lentera_player::decoder::probe(path)?;
    let size = info.frame_bytes(4);

    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", "0.1", "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-an",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg gagal dijalankan: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or("ffmpeg stdout tidak tersedia")?;
    let mut buf = vec![0u8; size];
    stdout
        .read_exact(&mut buf)
        .map_err(|e| format!("gagal baca frame rgba: {e}"))?;

    let status = child
        .wait()
        .map_err(|e| format!("gagal tunggu ffmpeg: {e}"))?;
    if !status.success() {
        return Err("ffmpeg keluar dengan status error".into());
    }

    let dir = std::env::temp_dir().join("lentera_worship_frames");
    fs::create_dir_all(&dir).map_err(|e| format!("gagal buat folder temp: {e}"))?;

    let out_file = dir.join(format!(
        "{}_{}x{}.rgba",
        hash_path(path),
        info.width,
        info.height
    ));
    fs::write(&out_file, &buf).map_err(|e| format!("gagal tulis frame: {e}"))?;

    Ok(out_file.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn video_frame_preview(path: String) -> Result<String, String> {
    if path.trim().is_empty() {
        return Err("path kosong".into());
    }
    if let Ok(cache) = frame_cache().lock() {
        if let Some(cached) = cache.get(&path) {
            if PathBuf::from(cached).is_file() {
                return Ok(cached.clone());
            }
        }
    }

    let target = path.clone();
    let file_path = tauri::async_runtime::spawn_blocking(move || extract_rgba_frame(&target))
        .await
        .map_err(|e| e.to_string())??;

    if let Ok(mut cache) = frame_cache().lock() {
        cache.insert(path, file_path.clone());
    }

    Ok(file_path)
}

fn mutate<T: Serialize>(
    app: &tauri::AppHandle,
    st: &State<'_, LibState>,
    f: impl FnOnce(&mut Store) -> T,
) -> Result<Reply<T>, String> {
    let mut s = st.0.lock().map_err(|e| e.to_string())?;
    let result = f(&mut s);
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    groups::save(&dir, FILE, &s)?;
    Ok(Reply {
        result,
        store: s.clone(),
    })
}

#[tauri::command]
pub fn library_get(st: State<'_, LibState>) -> Result<Store, String> {
    Ok(st.0.lock().map_err(|e| e.to_string())?.clone())
}

#[tauri::command]
pub fn library_create_group(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    name: String,
) -> Result<Reply<Group>, String> {
    mutate(&app, &st, |s| s.create_group(&name))
}

#[tauri::command]
pub fn library_rename_group(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    id: String,
    name: String,
) -> Result<Reply<bool>, String> {
    mutate(&app, &st, |s| s.rename_group(&id, &name))
}

#[tauri::command]
pub fn library_delete_group(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    id: String,
) -> Result<Reply<bool>, String> {
    mutate(&app, &st, |s| s.delete_group(&id))
}

#[tauri::command]
pub fn library_ensure_group(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    name: String,
) -> Result<Reply<String>, String> {
    mutate(&app, &st, |s| s.ensure_group(&name).0)
}

#[tauri::command]
pub fn library_add_files(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    paths: Vec<String>,
) -> Result<Reply<usize>, String> {
    mutate(&app, &st, |s| s.add_files(&gid, &paths, true))
}

#[tauri::command]
pub fn library_add_input(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    cfg: Value,
) -> Result<Reply<Option<Item>>, String> {
    mutate(&app, &st, |s| s.add_input(&gid, cfg))
}

#[tauri::command]
pub fn library_add_blank(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    name: String,
) -> Result<Reply<Option<Item>>, String> {
    mutate(&app, &st, |s| s.add_blank(&gid, &name))
}

#[tauri::command]
pub fn library_replace_slides(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    origin: String,
    slides: Vec<Map<String, Value>>,
) -> Result<Reply<usize>, String> {
    mutate(&app, &st, |s| s.replace_slides(&gid, &origin, slides))
}

#[tauri::command]
pub fn library_set_tag(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    iid: String,
    tag: Option<TagArg>,
) -> Result<Reply<bool>, String> {
    mutate(&app, &st, |s| {
        s.set_tag(&gid, &iid, tag.map(|t| (t.name, t.color)))
    })
}

#[tauri::command]
pub fn library_copy_in_many(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    items: Vec<Map<String, Value>>,
) -> Result<Reply<Value>, String> {
    mutate(&app, &st, |s| {
        let (mut ok, mut dup) = (0, 0);
        for it in &items {
            match s.copy_in(&gid, it).0 {
                Outcome::Ok => ok += 1,
                Outcome::Dup => dup += 1,
                Outcome::NotFound => {}
            }
        }
        json!({ "ok": ok, "dup": dup })
    })
}

#[tauri::command]
pub fn library_remove_item(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    iid: String,
) -> Result<Reply<bool>, String> {
    mutate(&app, &st, |s| s.remove_item(&gid, &iid))
}

#[tauri::command]
pub fn library_move_item(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    from: String,
    iid: String,
    to: String,
) -> Result<Reply<Outcome>, String> {
    mutate(&app, &st, |s| s.move_item(&from, &iid, &to))
}

#[tauri::command]
pub fn library_sort_group(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    by: String,
    dir: String,
) -> Result<Reply<bool>, String> {
    mutate(&app, &st, |s| s.sort_group(&gid, &by, dir == "desc"))
}

#[tauri::command]
pub fn library_update_item(
    app: tauri::AppHandle,
    st: State<'_, LibState>,
    gid: String,
    iid: String,
    patch: Map<String, Value>,
) -> Result<Option<Item>, String> {
    let mut s = st.0.lock().map_err(|e| e.to_string())?;
    if !s.update_item(&gid, &iid, &patch) {
        return Ok(None);
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    groups::save(&dir, FILE, &s)?;
    Ok(s.groups
        .iter()
        .find(|g| g.id == gid)
        .and_then(|g| g.items.iter().find(|x| x.id == iid))
        .cloned())
}