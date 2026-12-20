use tauri::menu::{Menu, MenuBuilder, MenuEvent, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

use crate::recent;

pub fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    // Berkas
    let m_new = MenuItemBuilder::with_id("new", "Baru")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;
    let m_open = MenuItemBuilder::with_id("open", "Buka…")
        .accelerator("CmdOrCtrl+O")
        .build(app)?;
    let m_save = MenuItemBuilder::with_id("save", "Simpan")
        .accelerator("CmdOrCtrl+S")
        .build(app)?;
    let m_save_as = MenuItemBuilder::with_id("save_as", "Simpan Sebagai…")
        .accelerator("CmdOrCtrl+Shift+S")
        .build(app)?;
    let m_export = MenuItemBuilder::with_id("export", "Ekspor…")
        .accelerator("CmdOrCtrl+E")
        .build(app)?;
    let m_quit = MenuItemBuilder::with_id("quit", "Keluar").build(app)?;

    let mut recent_builder = SubmenuBuilder::new(app, "Berkas Terakhir");
    let recents = recent::recent_files(app);
    if recents.is_empty() {
        let empty = MenuItemBuilder::with_id("recent_empty", "(Belum ada berkas terakhir)")
            .enabled(false)
            .build(app)?;
        recent_builder = recent_builder.item(&empty);
    } else {
        for (idx, item) in recents.iter().take(10).enumerate() {
            let label = if item.exists {
                format!("{} — {}", item.name, item.path)
            } else {
                format!("{} (hilang) — {}", item.name, item.path)
            };
            let entry = MenuItemBuilder::with_id(format!("recent_open:{idx}"), label)
                .enabled(item.exists)
                .build(app)?;
            recent_builder = recent_builder.item(&entry);
        }
    }
    let m_recent_manage =
        MenuItemBuilder::with_id("recent_dialog", "Kelola Berkas Terakhir…").build(app)?;
    let recent_menu = recent_builder.separator().item(&m_recent_manage).build()?;

    let berkas = SubmenuBuilder::new(app, "Berkas")
        .item(&m_new)
        .item(&m_open)
        .item(&recent_menu)
        .separator()
        .item(&m_save)
        .item(&m_save_as)
        .separator()
        .item(&m_export)
        .separator()
        .item(&m_quit)
        .build()?;

    // Edit — intentionally NO accelerators for undo/redo (or clipboard) so WebView/editor handles them cleanly
    let m_undo = MenuItemBuilder::with_id("undo", "Urungkan").build(app)?;
    let m_redo = MenuItemBuilder::with_id("redo", "Ulangi").build(app)?;
    let m_stdlib = MenuItemBuilder::with_id("stdlib", "Pustaka Fungsi").build(app)?;

    let edit = SubmenuBuilder::new(app, "Edit")
        .item(&m_undo)
        .item(&m_redo)
        .separator()
        .item(&m_stdlib)
        .build()?;

    // Jalankan
    let m_run = MenuItemBuilder::with_id("run", "Jalankan")
        .accelerator("F5")
        .build(app)?;
    let m_step = MenuItemBuilder::with_id("step", "Langkah")
        .accelerator("F10")
        .build(app)?;
    let m_stop = MenuItemBuilder::with_id("stop", "Hentikan")
        .accelerator("Shift+F5")
        .build(app)?;

    let jalankan = SubmenuBuilder::new(app, "Jalankan")
        .item(&m_run)
        .item(&m_step)
        .item(&m_stop)
        .build()?;

    // Tampilan
    let m_zoom_fit = MenuItemBuilder::with_id("zoom_fit", "Pas Semua")
        .accelerator("CmdOrCtrl+0")
        .build(app)?;
    let m_theme = MenuItemBuilder::with_id("theme", "Ganti Tema").build(app)?;

    let tampilan = SubmenuBuilder::new(app, "Tampilan")
        .item(&m_zoom_fit)
        .item(&m_theme)
        .build()?;

    // Bantuan
    let m_check_update =
        MenuItemBuilder::with_id("check_update", "Periksa Pembaruan…").build(app)?;
    let m_site = MenuItemBuilder::with_id("site", "Situs FlowRizn").build(app)?;
    let m_repo = MenuItemBuilder::with_id("repo", "Repositori GitHub").build(app)?;
    let m_about = MenuItemBuilder::with_id("about", "Tentang FlowRizn").build(app)?;

    let bantuan = SubmenuBuilder::new(app, "Bantuan")
        .item(&m_check_update)
        .separator()
        .item(&m_site)
        .item(&m_repo)
        .separator()
        .item(&m_about)
        .build()?;

    MenuBuilder::new(app)
        .item(&berkas)
        .item(&edit)
        .item(&jalankan)
        .item(&tampilan)
        .item(&bantuan)
        .build()
}

pub fn refresh_menu(app: &AppHandle) {
    if let Ok(menu) = build_menu(app) {
        let _ = app.set_menu(menu);
    }
}

pub fn handle_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    if let Some(idx_str) = id.strip_prefix("recent_open:") {
        if let Ok(idx) = idx_str.parse::<usize>() {
            let recents = recent::recent_files(app);
            if let Some(entry) = recents.get(idx) {
                let _ = app.emit("flowrun://open-path", entry.path.clone());
            }
        }
        return;
    }
    match id {
        "quit" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.close();
            } else {
                app.exit(0);
            }
        }
        "check_update" => {
            crate::spawn_manual_updater_check(app.clone());
        }
        "site" => {
            let _ = app
                .opener()
                .open_url("https://sltwn.sbs/flowrun/", None::<&str>);
        }
        "repo" => {
            let _ = app
                .opener()
                .open_url("https://github.com/lastWannn/FlowRizn", None::<&str>);
        }
        "about" => {
            let ver = app.package_info().version.to_string();
            let msg = format!(
                "FlowRizn Desktop v{ver}\n\nEditor & interpreter flowchart interaktif offline berbasis Rust + WebAssembly + Tauri 2.\n\nBerbasis FlowRun karya SaCode (Sakib Hadžiavdić), dilisensikan Apache License 2.0.\n\nhttps://sltwn.sbs/flowrun/"
            );
            app.dialog()
                .message(msg)
                .title("Tentang FlowRizn")
                .kind(MessageDialogKind::Info)
                .show(|_| {});
        }
        other => {
            let _ = app.emit("flowrun://menu", other.to_string());
        }
    }
}
