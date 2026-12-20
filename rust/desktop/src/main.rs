#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod menu;
mod recent;
mod state;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::state::{atomic_write, AppState};

fn is_flowrun_path(arg: &str) -> bool {
    let low = arg.to_ascii_lowercase();
    low.ends_with(".flowrun") || low.ends_with(".json")
}

fn find_flowrun_arg(args: &[String]) -> Option<PathBuf> {
    let mut skip_next = false;
    for arg in args.iter().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--selftest" {
            skip_next = true;
            continue;
        }
        if !arg.starts_with('-') && is_flowrun_path(arg) {
            return Some(PathBuf::from(arg));
        }
    }
    None
}

fn parse_cli_args() -> (Option<PathBuf>, Option<PathBuf>) {
    let args: Vec<String> = std::env::args().collect();
    let mut selftest_out: Option<PathBuf> = None;
    let mut pending_open: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if a == "--selftest" {
            if let Some(out) = args.get(i + 1) {
                selftest_out = Some(PathBuf::from(out));
                i += 2;
                continue;
            }
        } else if pending_open.is_none() && !a.starts_with('-') && is_flowrun_path(a) {
            pending_open = Some(PathBuf::from(a));
        }
        i += 1;
    }

    (pending_open, selftest_out)
}

#[cfg(not(debug_assertions))]
fn spawn_updater_check(handle: tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    use tauri_plugin_updater::UpdaterExt;

    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(|| {
            std::thread::sleep(Duration::from_secs(5));
        })
        .await;
        let Ok(updater) = handle.updater() else {
            return;
        };
        let Ok(Some(update)) = updater.check().await else {
            return;
        };
        let version = update.version.clone();
        let prompt_handle = handle.clone();
        let confirmed = tauri::async_runtime::spawn_blocking(move || {
            prompt_handle
                .dialog()
                .message(format!("Versi {version} tersedia. Perbarui sekarang?"))
                .title("Pembaruan FlowRizn")
                .kind(MessageDialogKind::Info)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    "Perbarui".to_string(),
                    "Nanti".to_string(),
                ))
                .blocking_show()
        })
        .await
        .unwrap_or(false);

        if confirmed && update.download_and_install(|_, _| {}, || {}).await.is_ok() {
            handle.restart();
        }
    });
}

pub fn spawn_manual_updater_check(handle: tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    use tauri_plugin_updater::UpdaterExt;

    tauri::async_runtime::spawn(async move {
        let Ok(updater) = handle.updater() else {
            let h = handle.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                h.dialog()
                    .message("Layanan pembaruan belum tersedia pada build ini.")
                    .title("Pembaruan FlowRizn")
                    .kind(MessageDialogKind::Info)
                    .blocking_show();
            })
            .await;
            return;
        };
        match updater.check().await {
            Ok(Some(update)) => {
                let version = update.version.clone();
                let prompt_handle = handle.clone();
                let confirmed = tauri::async_runtime::spawn_blocking(move || {
                    prompt_handle
                        .dialog()
                        .message(format!("Versi {version} tersedia. Perbarui sekarang?"))
                        .title("Pembaruan FlowRizn")
                        .kind(MessageDialogKind::Info)
                        .buttons(MessageDialogButtons::OkCancelCustom(
                            "Perbarui".to_string(),
                            "Nanti".to_string(),
                        ))
                        .blocking_show()
                })
                .await
                .unwrap_or(false);

                if confirmed && update.download_and_install(|_, _| {}, || {}).await.is_ok() {
                    handle.restart();
                }
            }
            Ok(None) => {
                let ver = handle.package_info().version.to_string();
                let h = handle.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    h.dialog()
                        .message(format!("Anda sudah menggunakan versi terbaru (v{ver})."))
                        .title("Pembaruan FlowRizn")
                        .kind(MessageDialogKind::Info)
                        .blocking_show();
                })
                .await;
            }
            Err(e) => {
                let h = handle.clone();
                let msg = format!("Gagal memeriksa pembaruan: {e}");
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    h.dialog()
                        .message(msg)
                        .title("Pembaruan FlowRizn")
                        .kind(MessageDialogKind::Error)
                        .blocking_show();
                })
                .await;
            }
        }
    });
}

fn main() {
    let (pending_open, selftest_out) = parse_cli_args();
    let is_selftest = selftest_out.is_some();

    if let Some(ref out_path) = selftest_out {
        let watchdog_path = out_path.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(150));
            let _ = atomic_write(&watchdog_path, br#"{"ok": false, "error": "timeout"}"#);
            std::process::exit(2);
        });
    }

    let mut builder = tauri::Builder::default()
        // single-instance MUST be registered first per Tauri 2 docs
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
            if let Some(path) = find_flowrun_arg(&argv) {
                let _ = app.emit("flowrun://open-path", path.to_string_lossy().to_string());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    if !is_selftest {
        builder = builder.plugin(tauri_plugin_window_state::Builder::default().build());
    }

    builder
        .manage(AppState::new(pending_open, selftest_out))
        .on_menu_event(menu::handle_menu_event)
        .invoke_handler(tauri::generate_handler![
            commands::examples_json,
            commands::recent_files,
            commands::remove_recent,
            commands::open_program_dialog,
            commands::open_path,
            commands::save_program,
            commands::save_export,
            commands::document_replaced,
            commands::document_state,
            commands::take_pending_open,
            commands::close_now,
            commands::selftest_io,
            commands::selftest_report,
        ])
        .setup(move |app| {
            let app_menu = menu::build_menu(app.handle())?;
            app.set_menu(app_menu)?;

            let mut win_builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("FlowRizn")
                    .inner_size(1440.0, 900.0)
                    .min_inner_size(1000.0, 640.0)
                    .disable_drag_drop_handler();

            #[cfg(target_os = "windows")]
            {
                win_builder = win_builder.browser_accelerator_keys(false);
            }

            if is_selftest {
                win_builder =
                    win_builder.initialization_script("window.__FLOWRUN_SELFTEST__ = true;");
            }

            let _win = win_builder.build()?;

            #[cfg(not(debug_assertions))]
            if !is_selftest {
                spawn_updater_check(app.handle().clone());
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if !state.is_selftest()
                    && state.is_dirty()
                    && !state.allow_close.load(Ordering::SeqCst)
                {
                    api.prevent_close();
                    let _ = window.emit("flowrun://close-requested", ());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running FlowRizn desktop application");
}
