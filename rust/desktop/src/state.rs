use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

pub const MAX_PROGRAM_BYTES: u64 = 5 * 1024 * 1024;

pub struct AppState {
    pub current_path: Mutex<Option<PathBuf>>,
    pub dirty: Mutex<bool>,
    pub program_name: Mutex<String>,
    pub pending_open: Mutex<Option<PathBuf>>,
    pub allow_close: AtomicBool,
    pub selftest_out: Option<PathBuf>,
}

impl AppState {
    pub fn new(pending_open: Option<PathBuf>, selftest_out: Option<PathBuf>) -> Self {
        Self {
            current_path: Mutex::new(None),
            dirty: Mutex::new(false),
            program_name: Mutex::new("Program Baru".to_string()),
            pending_open: Mutex::new(pending_open),
            allow_close: AtomicBool::new(false),
            selftest_out,
        }
    }

    pub fn is_dirty(&self) -> bool {
        *self.dirty.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_selftest(&self) -> bool {
        self.selftest_out.is_some()
    }
}

pub fn update_window_title(app: &AppHandle, state: &AppState) {
    let path = state
        .current_path
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let name = state
        .program_name
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let dirty = state.is_dirty();

    let display = path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if name.trim().is_empty() {
                "Tanpa Judul".to_string()
            } else {
                name
            }
        });

    let suffix = if dirty { " *" } else { "" };
    let title = format!("{display}{suffix} — FlowRizn");
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_title(&title);
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat folder: {e}"))?;
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let fname = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let tmp_name = format!(".{fname}.tmp.{pid}.{nanos}");
    let tmp_path = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };
    fs::write(&tmp_path, bytes).map_err(|e| format!("Gagal menulis file sementara: {e}"))?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal menyimpan file: {e}"));
    }
    Ok(())
}

pub fn read_program_file(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("File tidak ditemukan: {e}"))?;
    if meta.len() > MAX_PROGRAM_BYTES {
        return Err("Ukuran file melebihi batas 5 MB".to_string());
    }
    let contents = fs::read_to_string(path).map_err(|e| format!("Gagal membaca file: {e}"))?;
    serde_json::from_str::<serde_json::Value>(&contents)
        .map_err(|e| format!("Format JSON .flowrun tidak valid: {e}"))?;
    Ok(contents)
}
