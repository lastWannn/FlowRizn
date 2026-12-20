use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::recent::{self, RecentFileItem};
use crate::state::{atomic_write, read_program_file, update_window_title, AppState};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedFile {
    pub path: String,
    pub contents: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    pub path: String,
    pub file_name: String,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn ensure_flowrun_ext(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("flowrun");
    }
    path
}

fn extract_program_name(contents: &str, fallback_path: &Path) -> String {
    serde_json::from_str::<serde_json::Value>(contents)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            fallback_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Tanpa Judul".to_string())
        })
}

#[tauri::command]
pub async fn examples_json() -> Result<String, String> {
    Ok(flowrun_examples::examples_json())
}

#[tauri::command]
pub async fn recent_files(app: AppHandle) -> Result<Vec<RecentFileItem>, String> {
    Ok(recent::recent_files(&app))
}

#[tauri::command]
pub async fn remove_recent(app: AppHandle, path: String) -> Result<(), String> {
    recent::remove_recent(&app, &path);
    crate::menu::refresh_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn open_program_dialog(app: AppHandle) -> Result<Option<OpenedFile>, String> {
    let app_clone = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .add_filter("FlowRizn (.flowrun)", &["flowrun", "json"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| format!("Dialog gagal: {e}"))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp
        .into_path()
        .map_err(|e| format!("Path file tidak valid: {e}"))?;
    let contents = read_program_file(&path)?;
    Ok(Some(OpenedFile {
        path: path.to_string_lossy().to_string(),
        contents,
    }))
}

#[tauri::command]
pub async fn open_path(path: String) -> Result<OpenedFile, String> {
    let p = PathBuf::from(&path);
    let contents = read_program_file(&p)?;
    Ok(OpenedFile { path, contents })
}

#[tauri::command]
pub async fn save_program(
    app: AppHandle,
    state: State<'_, AppState>,
    contents: String,
    save_as: bool,
    suggested_name: String,
) -> Result<Option<SavedFile>, String> {
    serde_json::from_str::<serde_json::Value>(&contents)
        .map_err(|e| format!("Format JSON tidak valid: {e}"))?;

    let existing_path = state
        .current_path
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();

    let target_path = if !save_as {
        existing_path.clone()
    } else {
        None
    };

    let path = match target_path {
        Some(p) => p,
        None => {
            let default_name = {
                let base = suggested_name.trim();
                let clean = if base.is_empty() {
                    "flowrun-program"
                } else {
                    base
                };
                if clean.to_ascii_lowercase().ends_with(".flowrun") {
                    clean.to_string()
                } else {
                    format!("{clean}.flowrun")
                }
            };
            let start_dir = existing_path
                .as_ref()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .or_else(|| app.path().document_dir().ok());

            let app_clone = app.clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let mut builder = app_clone
                    .dialog()
                    .file()
                    .add_filter("FlowRizn (.flowrun)", &["flowrun"])
                    .set_file_name(&default_name);
                if let Some(dir) = start_dir {
                    builder = builder.set_directory(dir);
                }
                builder.blocking_save_file()
            })
            .await
            .map_err(|e| format!("Dialog simpan gagal: {e}"))?;

            let Some(fp) = picked else {
                return Ok(None);
            };
            let raw_path = fp
                .into_path()
                .map_err(|e| format!("Path simpan tidak valid: {e}"))?;
            ensure_flowrun_ext(raw_path)
        }
    };

    atomic_write(&path, contents.as_bytes())?;

    let prog_name = extract_program_name(&contents, &path);
    *state.current_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
    *state.dirty.lock().unwrap_or_else(|e| e.into_inner()) = false;
    *state.program_name.lock().unwrap_or_else(|e| e.into_inner()) = prog_name.clone();
    recent::add_recent(&app, &path, &prog_name);
    crate::menu::refresh_menu(&app);
    update_window_title(&app, &state);

    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "program.flowrun".to_string());
    Ok(Some(SavedFile {
        path: path.to_string_lossy().to_string(),
        file_name,
    }))
}

#[tauri::command]
pub async fn save_export(app: AppHandle, request: Request<'_>) -> Result<Option<String>, String> {
    let raw_header = request
        .headers()
        .get("x-filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("export.bin");
    let decoded = percent_decode(raw_header);
    let filename = Path::new(&decoded)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "export.bin".to_string());

    let bytes = match request.body() {
        InvokeBody::Raw(data) => data.clone(),
        InvokeBody::Json(val) => val.to_string().into_bytes(),
    };

    let ext = Path::new(&filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let start_dir = app.path().document_dir().ok();
    let app_clone = app.clone();
    let fname_clone = filename.clone();

    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app_clone.dialog().file().set_file_name(&fname_clone);
        if let Some(ref e) = ext {
            let label = e.to_ascii_uppercase();
            builder = builder.add_filter(label, &[e.as_str()]);
        }
        if let Some(dir) = start_dir {
            builder = builder.set_directory(dir);
        }
        builder.blocking_save_file()
    })
    .await
    .map_err(|e| format!("Dialog ekspor gagal: {e}"))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp
        .into_path()
        .map_err(|e| format!("Path ekspor tidak valid: {e}"))?;
    atomic_write(&path, &bytes)?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn document_replaced(
    app: AppHandle,
    state: State<'_, AppState>,
    path: Option<String>,
    name: String,
) -> Result<(), String> {
    let pb = path.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    if let Some(ref p) = pb {
        recent::add_recent(&app, p, &name);
        crate::menu::refresh_menu(&app);
    }
    *state.current_path.lock().unwrap_or_else(|e| e.into_inner()) = pb;
    *state.dirty.lock().unwrap_or_else(|e| e.into_inner()) = false;
    *state.program_name.lock().unwrap_or_else(|e| e.into_inner()) = name;
    update_window_title(&app, &state);
    Ok(())
}

#[tauri::command]
pub async fn document_state(
    app: AppHandle,
    state: State<'_, AppState>,
    dirty: bool,
    name: String,
) -> Result<(), String> {
    *state.dirty.lock().unwrap_or_else(|e| e.into_inner()) = dirty;
    *state.program_name.lock().unwrap_or_else(|e| e.into_inner()) = name;
    update_window_title(&app, &state);
    Ok(())
}

#[tauri::command]
pub async fn take_pending_open(state: State<'_, AppState>) -> Result<Option<OpenedFile>, String> {
    let pending = state
        .pending_open
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(path) = pending else {
        return Ok(None);
    };
    let contents = read_program_file(&path)?;
    Ok(Some(OpenedFile {
        path: path.to_string_lossy().to_string(),
        contents,
    }))
}

#[tauri::command]
pub async fn close_now(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.allow_close.store(true, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.destroy();
    } else {
        app.exit(0);
    }
    Ok(())
}

#[tauri::command]
pub async fn selftest_io(contents: String) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!("flowrun-selftest-{}.flowrun", std::process::id()));
    atomic_write(&tmp, contents.as_bytes())?;
    let read_back = std::fs::read_to_string(&tmp)
        .map_err(|e| format!("Gagal membaca kembali file selftest: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(read_back)
}

#[tauri::command]
pub async fn selftest_report(
    app: AppHandle,
    state: State<'_, AppState>,
    report: serde_json::Value,
) -> Result<(), String> {
    if let Some(ref out_path) = state.selftest_out {
        let pretty = serde_json::to_vec_pretty(&report)
            .map_err(|e| format!("Gagal serialisasi laporan selftest: {e}"))?;
        atomic_write(out_path, &pretty)?;
    }
    let ok = report.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    state.allow_close.store(true, Ordering::SeqCst);
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}
