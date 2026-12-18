use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::state::atomic_write;

const MAX_RECENT: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecentEntry {
    path: String,
    name: String,
    opened_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFileItem {
    pub path: String,
    pub name: String,
    pub opened_at: u64,
    pub exists: bool,
}

fn recent_store_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("recent.json"))
}

fn load_entries(app: &AppHandle) -> Vec<RecentEntry> {
    let Some(p) = recent_store_path(app) else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(&p) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<RecentEntry>>(&raw).unwrap_or_default()
}

fn save_entries(app: &AppHandle, entries: &[RecentEntry]) {
    let Some(p) = recent_store_path(app) else {
        return;
    };
    if let Ok(json) = serde_json::to_vec_pretty(entries) {
        let _ = atomic_write(&p, &json);
    }
}

fn paths_match(a: &str, b: &str) -> bool {
    if cfg!(target_os = "windows") {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

pub fn recent_files(app: &AppHandle) -> Vec<RecentFileItem> {
    load_entries(app)
        .into_iter()
        .map(|e| {
            let exists = Path::new(&e.path).is_file();
            RecentFileItem {
                path: e.path,
                name: e.name,
                opened_at: e.opened_at,
                exists,
            }
        })
        .collect()
}

pub fn add_recent(app: &AppHandle, path: &Path, name: &str) {
    let path_str = path.to_string_lossy().to_string();
    if path_str.is_empty() {
        return;
    }
    let clean_name = if name.trim().is_empty() {
        path.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Tanpa Judul".to_string())
    } else {
        name.trim().to_string()
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut entries = load_entries(app);
    entries.retain(|e| !paths_match(&e.path, &path_str));
    entries.insert(
        0,
        RecentEntry {
            path: path_str,
            name: clean_name,
            opened_at: now,
        },
    );
    entries.truncate(MAX_RECENT);
    save_entries(app, &entries);
}

pub fn remove_recent(app: &AppHandle, path: &str) {
    let mut entries = load_entries(app);
    let before = entries.len();
    entries.retain(|e| !paths_match(&e.path, path));
    if entries.len() != before {
        save_entries(app, &entries);
    }
}
