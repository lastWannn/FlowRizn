use std::fs;
use std::path::{Path, PathBuf};

fn fnv1a_hash(chunks: &[&[u8]]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for chunk in chunks {
        for &b in *chunk {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

fn clear_dist_preserving_gitkeep(dist: &Path) {
    if !dist.exists() {
        fs::create_dir_all(dist).expect("create dist dir");
        return;
    }
    for entry in fs::read_dir(dist).expect("read dist dir").flatten() {
        let p = entry.path();
        if p.file_name().and_then(|s| s.to_str()) == Some(".gitkeep") {
            continue;
        }
        if p.is_dir() {
            fs::remove_dir_all(&p).expect("remove stale dist subdir");
        } else {
            fs::remove_file(&p).expect("remove stale dist file");
        }
    }
}

fn copy_file(src: &Path, dst: &Path) {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).expect("create dst parent");
    }
    fs::copy(src, dst)
        .unwrap_or_else(|e| panic!("failed copying {} -> {}: {e}", src.display(), dst.display()));
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .to_path_buf();
    let static_dir = repo_root.join("docs/static");
    let editor_html = manifest_dir.join("../crates/flowrun-api/src/wasm_editor.html");
    let bridge_js = manifest_dir.join("bridge/desktop-bridge.js");
    let dist_dir = manifest_dir.join("dist");

    println!("cargo:rerun-if-changed={}", editor_html.display());
    println!("cargo:rerun-if-changed={}", static_dir.display());
    println!("cargo:rerun-if-changed={}", bridge_js.display());
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=capabilities/default.json");

    clear_dist_preserving_gitkeep(&dist_dir);

    // 1. Copy root CSS assets referenced by wasm_editor.html
    for css in ["flowrun.css", "main.css"] {
        copy_file(&static_dir.join(css), &dist_dir.join(css));
    }

    // 2. Copy vendor assets (excluding .gz precompressed web files)
    let vendor_src = static_dir.join("vendor");
    let vendor_dst = dist_dir.join("vendor");
    fs::create_dir_all(&vendor_dst).expect("create dist/vendor");
    for entry in fs::read_dir(&vendor_src).expect("read docs/static/vendor") {
        let entry = entry.expect("vendor dir entry");
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.ends_with(".gz") {
            continue;
        }
        copy_file(&p, &vendor_dst.join(&name));
    }

    // 3. Copy WASM runtime + JS glue and compute content hash for __WASM_VER__
    let wasm_js_src = static_dir.join("wasm/flowrun_wasm.js");
    let wasm_bg_src = static_dir.join("wasm/flowrun_wasm_bg.wasm");
    copy_file(&wasm_js_src, &dist_dir.join("wasm/flowrun_wasm.js"));
    copy_file(&wasm_bg_src, &dist_dir.join("wasm/flowrun_wasm_bg.wasm"));

    let wasm_bg_bytes = fs::read(&wasm_bg_src).expect("read flowrun_wasm_bg.wasm");
    let wasm_js_bytes = fs::read(&wasm_js_src).expect("read flowrun_wasm.js");
    let wasm_ver = fnv1a_hash(&[&wasm_bg_bytes, &wasm_js_bytes]);

    // 4. Copy desktop bridge script
    copy_file(&bridge_js, &dist_dir.join("desktop-bridge.js"));

    // 5. Render index.html: replace __WASM_VER__ and inject desktop-bridge.js before <script type="module">
    let html_raw = fs::read_to_string(&editor_html).expect("read wasm_editor.html");
    let module_tag = "<script type=\"module\">";
    let matches = html_raw.matches(module_tag).count();
    assert_eq!(
        matches, 1,
        "expected exactly 1 `{module_tag}` in wasm_editor.html, found {matches}"
    );
    let html_rendered = html_raw.replace("__WASM_VER__", &wasm_ver).replacen(
        module_tag,
        &format!("<script src=\"./desktop-bridge.js\"></script>\n    {module_tag}"),
        1,
    );
    assert!(
        !html_rendered.contains("__WASM_VER__"),
        "unreplaced __WASM_VER__ left in rendered dist/index.html"
    );
    fs::write(dist_dir.join("index.html"), html_rendered).expect("write dist/index.html");

    tauri_build::build();
}
