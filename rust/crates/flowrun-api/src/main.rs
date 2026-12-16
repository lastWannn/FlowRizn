//! Minimal HTTP API for FlowRun: run `.flowrun` programs and generate code.
//!
//! Endpoints (std-only HTTP, no web framework):
//! - `GET /`            — browser playground
//! - `GET /health`      — liveness probe
//! - `POST /api/run`    — `{"program": "<.flowrun JSON>"}` → `{"output": ...}`
//! - `POST /api/codegen`— `{"program": ..., "lang": "python"}` → `{"code": ...}`

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use flowrun_codegen::Language;
use flowrun_core::{Program, Statement};

const SAMPLE: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");
const EX_INPUT_ECHO: &str = include_str!("../../../fixtures/input_echo.flowrun");
const EX_LOOPS: &str = include_str!("../../../fixtures/fx_loops.flowrun");
const EX_FUNCTIONS: &str = include_str!("../../../fixtures/fx_functions.flowrun");
const EX_ARRAYS: &str = include_str!("../../../fixtures/fx_arrays.flowrun");
const EX_INPUT: &str = include_str!("../../../fixtures/fx_input.flowrun");

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

/// The Rust/WASM editor page: same engine, served entirely by this binary
/// (the .wasm and its JS glue live in docs/static/wasm/).
const WASM_EDITOR_HTML: &str = include_str!("wasm_editor.html");

fn main() {
    let addr = std::env::var("FLOWRUN_API_ADDR").unwrap_or_else(|_| "0.0.0.0:8088".into());
    let listener = TcpListener::bind(&addr).expect("bind");
    eprintln!("flowrun-api listening on {addr}");
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = handle(stream);
        });
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    body: String,
    accept_gzip: bool,
}

fn read_request(mut stream: &TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    // Read until end of headers, then the body per Content-Length.
    let header_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_headers_end(&buf) {
            break pos;
        }
        if buf.len() > 1 << 20 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    // split path and optional query string
    let raw_target = parts.next()?;
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.to_string(), String::new()),
    };
    let mut content_length = 0usize;
    let mut accept_gzip = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("content-length") {
            content_length = value.trim().parse().unwrap_or(0);
        }
        if name.trim().eq_ignore_ascii_case("accept-encoding") {
            accept_gzip = value
                .split(',')
                .any(|e| e.trim().eq_ignore_ascii_case("gzip"));
        }
    }
    if content_length > 8 << 20 {
        return None;
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(Request {
        method,
        path,
        query,
        body: String::from_utf8_lossy(&body).into_owned(),
        accept_gzip,
    })
}

fn find_headers_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(())
}

/// 302 with a RELATIVE Location: works both behind the nginx `/flowrun/`
/// prefix and on the direct tailnet URL.
fn redirect(stream: &mut TcpStream, location: &str) -> std::io::Result<()> {
    let body = format!("moved to {location}");
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(())
}

fn json_error(msg: &str) -> String {
    let mut map = BTreeMap::new();
    map.insert("error", msg);
    serde_json::to_string(&map).unwrap_or_default()
}

fn handle(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let Some(req) = read_request(&stream) else {
        return Ok(());
    };
    match (req.method.as_str(), req.path.as_str()) {
        // The Rust/WASM editor is the default entry point.
        ("GET", "/") | ("GET", "/index.html") => redirect(&mut stream, "./wasm/"),
        ("GET", "/wasm") => redirect(&mut stream, "./wasm/"),
        ("GET", "/wasm/") => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            WASM_EDITOR_HTML,
        ),
        // The original Scala.js editor, kept as the codegen reference.
        ("GET", "/legacy") => redirect(&mut stream, "./legacy/"),
        ("GET", "/legacy/") => match demo_html() {
            Some(html) => respond(&mut stream, "200 OK", "text/html; charset=utf-8", &html),
            None => respond(
                &mut stream,
                "500 Internal Server Error",
                "application/json",
                &json_error("editor assets not found; set FLOWRUN_REPO"),
            ),
        },
        ("GET", "/playground") => {
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", page())
        }
        ("GET", "/health") => respond(
            &mut stream,
            "200 OK",
            "application/json",
            "{\"status\":\"ok\"}",
        ),
        ("GET", "/api/sample") => {
            let body = serde_json::json!({ "program": SAMPLE }).to_string();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("GET", "/api/examples") => {
            let body = examples_json();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("GET", "/api/programs") => {
            let body = list_programs_json();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("POST", "/api/programs") => handle_save_program(&mut stream, None, &req.body),
        ("POST", "/api/run") => {
            let parsed: serde_json::Value = match serde_json::from_str(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        &json_error(&e.to_string()),
                    )
                }
            };
            let Some(program_text) = parsed.get("program").and_then(|v| v.as_str()) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("missing 'program'"),
                );
            };
            match Program::from_json(program_text) {
                Ok(program) => match flowrun_core::interpreter::run_program(&program) {
                    Ok((output, _symbols)) => {
                        let body = serde_json::json!({ "output": output }).to_string();
                        respond(&mut stream, "200 OK", "application/json", &body)
                    }
                    Err(e) => {
                        let body = serde_json::json!({ "error": e.to_string() }).to_string();
                        respond(
                            &mut stream,
                            "422 Unprocessable Entity",
                            "application/json",
                            &body,
                        )
                    }
                },
                Err(e) => {
                    let body = serde_json::json!({ "error": e.to_string() }).to_string();
                    respond(&mut stream, "400 Bad Request", "application/json", &body)
                }
            }
        }
        ("POST", "/api/codegen") => {
            let parsed: serde_json::Value = match serde_json::from_str(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        &json_error(&e.to_string()),
                    )
                }
            };
            let Some(program_text) = parsed.get("program").and_then(|v| v.as_str()) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("missing 'program'"),
                );
            };
            let lang = parsed
                .get("lang")
                .and_then(|v| v.as_str())
                .unwrap_or("python");
            let Some(language) = parse_language(lang) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("unknown language"),
                );
            };
            match Program::from_json(program_text) {
                Ok(program) => match flowrun_codegen::generate(&program, language) {
                    Ok(res) => {
                        let body = serde_json::json!({ "code": res.text() }).to_string();
                        respond(&mut stream, "200 OK", "application/json", &body)
                    }
                    Err(e) => {
                        let body = serde_json::json!({ "error": e }).to_string();
                        respond(
                            &mut stream,
                            "422 Unprocessable Entity",
                            "application/json",
                            &body,
                        )
                    }
                },
                Err(e) => {
                    let body = serde_json::json!({ "error": e.to_string() }).to_string();
                    respond(&mut stream, "400 Bad Request", "application/json", &body)
                }
            }
        }
        _ => {
            // Short share links: /p/<id> or /programs/<id> -> ../wasm/?p=<id>[&view=1]
            if req.method == "GET" {
                let share_id = req
                    .path
                    .strip_prefix("/p/")
                    .or_else(|| req.path.strip_prefix("/programs/"))
                    .map(|s| s.trim_end_matches("/view").trim_end_matches('/'));
                if let Some(id) = share_id {
                    if is_valid_id(id) {
                        let view = req.path.ends_with("/view")
                            || req
                                .query
                                .split('&')
                                .any(|kv| kv == "view=1" || kv == "readonly=1");
                        let depth = req.path.matches('/').count().saturating_sub(1);
                        let up = "../".repeat(depth);
                        let loc = if view {
                            format!("{up}wasm/?p={id}&view=1")
                        } else {
                            format!("{up}wasm/?p={id}")
                        };
                        return redirect(&mut stream, &loc);
                    }
                }
            }
            // /api/programs/<id> CRUD
            if let Some(id) = req.path.strip_prefix("/api/programs/") {
                let id = id.trim_end_matches('/');
                if !is_valid_id(id) {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        &json_error("invalid program id"),
                    );
                }
                match req.method.as_str() {
                    "GET" => return handle_get_program(&mut stream, id),
                    "PUT" => return handle_save_program(&mut stream, Some(id), &req.body),
                    "DELETE" => return handle_delete_program(&mut stream, id),
                    _ => {
                        return respond(
                            &mut stream,
                            "405 Method Not Allowed",
                            "application/json",
                            &json_error("method not allowed"),
                        );
                    }
                }
            }
            // static editor assets: /vendor/*, /scripts/*, /flowrun.css, /main.css, /images/*
            if req.method == "GET" {
                // `/legacy/<asset>` serves the same files as `/<asset>`, so the
                // legacy page's relative URLs resolve on every host.
                let asset_path = req
                    .path
                    .strip_prefix("/legacy")
                    .filter(|p| p.starts_with('/'))
                    .unwrap_or(&req.path);
                if let Some((gzipped, resp)) = serve_static(asset_path, req.accept_gzip) {
                    return respond_bytes(&mut stream, resp.0, resp.1, resp.2, gzipped);
                }
            }
            respond(
                &mut stream,
                "404 Not Found",
                "application/json",
                &json_error("not found"),
            )
        }
    }
}

type StaticResponse = (&'static str, &'static str, Vec<u8>);

/// Repo layout: `<repo>/docs/static/<file>`; the editor HTML references site-root paths.
fn static_roots() -> (std::path::PathBuf, std::path::PathBuf) {
    let repo = std::env::var("FLOWRUN_REPO")
        .unwrap_or_else(|_| "/home/ubuntu/projects/flowrun-rust".into());
    (
        std::path::Path::new(&repo).join("docs/static"),
        std::path::Path::new(&repo).join("docs/_layouts/demo.html"),
    )
}

fn demo_html() -> Option<String> {
    let (_, demo) = static_roots();
    // demo.html is a Jekyll layout: the single `{{page.content}}` slot receives
    // the page body — here the blank editor instance div.
    let html = std::fs::read_to_string(demo).ok()?;
    Some(
        html.replace("{{page.content}}", "<div class=\"flowrun-instance\"></div>")
            // Relative asset URLs: the page is served at `/legacy/` (direct) and
            // at `/flowrun/legacy/` behind nginx, so absolute `/vendor/...`
            // would escape the proxy prefix and 404 at the domain root.
            .replace("href=\"/", "href=\"")
            .replace("src=\"/", "src=\""),
    )
}

fn content_type_of(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn serve_static(path: &str, accept_gzip: bool) -> Option<(bool, StaticResponse)> {
    if path.contains("..") {
        return None;
    }
    let (static_root, _) = static_roots();
    let rel = path.trim_start_matches('/');
    let full = static_root.join(rel);
    let meta = std::fs::metadata(&full).ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > 32 << 20 {
        return None;
    }
    // Prefer the precompressed sibling (`file.gz`) when the client accepts it:
    // wasm/graphviz assets halve in size, and tailnet transfers dominate load time.
    if accept_gzip {
        if let Ok(gz) = std::fs::read(static_root.join(format!("{rel}.gz"))) {
            return Some((true, (content_type_of(rel), "200 OK", gz)));
        }
    }
    let body = std::fs::read(&full).ok()?;
    Some((false, (content_type_of(rel), "200 OK", body)))
}

fn respond_bytes(
    stream: &mut TcpStream,
    content_type: &str,
    status: &str,
    body: Vec<u8>,
    gzipped: bool,
) -> std::io::Result<()> {
    let encoding = if gzipped {
        "Content-Encoding: gzip\r\n"
    } else {
        ""
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-cache\r\n{encoding}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)?;
    Ok(())
}

fn programs_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("FLOWRUN_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let repo = std::env::var("FLOWRUN_REPO")
        .unwrap_or_else(|_| "/home/ubuntu/projects/flowrun-rust".into());
    PathBuf::from(repo).join("data/programs")
}

fn is_valid_id(id: &str) -> bool {
    (4..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn generate_short_id(dir: &std::path::Path) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    for _ in 0..32 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut x = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        let mut out = String::with_capacity(8);
        for i in 0..8 {
            let idx = ((x >> (i * 5)) & 31) as usize;
            out.push(ALPHABET[idx] as char);
        }
        if !dir.join(format!("{out}.json")).exists() {
            return out;
        }
    }
    format!("p{}", now_secs())
}

fn count_statements(stmts: &[Statement]) -> usize {
    let mut n = 0usize;
    for s in stmts {
        n += 1;
        match s {
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                n += count_statements(&true_block.statements);
                n += count_statements(&false_block.statements);
            }
            Statement::While { body, .. }
            | Statement::DoWhile { body, .. }
            | Statement::ForLoop { body, .. } => {
                n += count_statements(&body.statements);
            }
            Statement::Block { statements, .. } => {
                n += count_statements(statements);
            }
            _ => {}
        }
    }
    n
}

fn program_counts(program: &Program) -> (usize, usize) {
    let mut funs = 1 + program.functions.len();
    let mut stmts = count_statements(&program.main.statements);
    for f in &program.functions {
        stmts += count_statements(&f.statements);
    }
    if funs == 0 {
        funs = 1;
    }
    (funs, stmts)
}

fn handle_save_program(
    stream: &mut TcpStream,
    explicit_id: Option<&str>,
    body: &str,
) -> std::io::Result<()> {
    if body.len() > 1 << 20 {
        return respond(
            stream,
            "413 Payload Too Large",
            "application/json",
            &json_error("program exceeds 1 MB limit"),
        );
    }
    let parsed: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };
    let prog_val = match parsed.get("program") {
        Some(serde_json::Value::String(s)) => match serde_json::from_str::<serde_json::Value>(s) {
            Ok(v) => v,
            Err(e) => {
                return respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error(&e.to_string()),
                );
            }
        },
        Some(v @ serde_json::Value::Object(_)) => v.clone(),
        _ => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error("missing 'program'"),
            );
        }
    };
    let prog_str = match serde_json::to_string(&prog_val) {
        Ok(s) => s,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };
    let program = match Program::from_json(&prog_str) {
        Ok(p) => p,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&format!("invalid FlowRun program: {e}")),
            );
        }
    };

    let dir = programs_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error(&format!("storage error: {e}")),
        );
    }

    let req_id = explicit_id.map(str::to_string).or_else(|| {
        parsed
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| is_valid_id(s))
            .map(str::to_string)
    });
    let (id, is_new) = match req_id {
        Some(id) => {
            let exists = dir.join(format!("{id}.json")).exists();
            (id, !exists)
        }
        None => (generate_short_id(&dir), true),
    };

    let path = dir.join(format!("{id}.json"));
    let now = now_secs();
    let created_at = if !is_new {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("createdAt").and_then(|t| t.as_u64()))
            .unwrap_or(now)
    } else {
        now
    };

    let (functions_count, statements_count) = program_counts(&program);
    let name = if program.name.trim().is_empty() {
        "New Program".to_string()
    } else {
        program.name.clone()
    };

    let record = serde_json::json!({
        "id": id,
        "name": name,
        "createdAt": created_at,
        "updatedAt": now,
        "functionsCount": functions_count,
        "statementsCount": statements_count,
        "program": prog_val,
    });
    let serialized = match serde_json::to_string(&record) {
        Ok(s) => s,
        Err(e) => {
            return respond(
                stream,
                "500 Internal Server Error",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };

    let tmp_path = dir.join(format!(
        "{id}.json.tmp.{}",
        ID_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(e) = std::fs::write(&tmp_path, serialized.as_bytes())
        .and_then(|()| std::fs::rename(&tmp_path, &path))
    {
        let _ = std::fs::remove_file(&tmp_path);
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error(&format!("write failed: {e}")),
        );
    }

    let meta = serde_json::json!({
        "id": id,
        "name": name,
        "createdAt": created_at,
        "updatedAt": now,
        "functionsCount": functions_count,
        "statementsCount": statements_count,
    })
    .to_string();
    respond(
        stream,
        if is_new { "201 Created" } else { "200 OK" },
        "application/json",
        &meta,
    )
}

fn handle_get_program(stream: &mut TcpStream, id: &str) -> std::io::Result<()> {
    let path = programs_dir().join(format!("{id}.json"));
    match std::fs::read_to_string(&path) {
        Ok(content) => respond(stream, "200 OK", "application/json", &content),
        Err(_) => respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        ),
    }
}

fn handle_delete_program(stream: &mut TcpStream, id: &str) -> std::io::Result<()> {
    let path = programs_dir().join(format!("{id}.json"));
    match std::fs::remove_file(&path) {
        Ok(()) => respond(stream, "200 OK", "application/json", "{\"deleted\":true}"),
        Err(_) => respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        ),
    }
}

fn list_programs_json() -> String {
    let dir = programs_dir();
    let mut items: Vec<(u64, serde_json::Value)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(txt) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) else {
                continue;
            };
            let updated = v.get("updatedAt").and_then(|t| t.as_u64()).unwrap_or(0);
            let meta = serde_json::json!({
                "id": v.get("id").and_then(|x| x.as_str()).unwrap_or(""),
                "name": v.get("name").and_then(|x| x.as_str()).unwrap_or("Untitled"),
                "createdAt": v.get("createdAt").and_then(|x| x.as_u64()).unwrap_or(0),
                "updatedAt": updated,
                "functionsCount": v.get("functionsCount").and_then(|x| x.as_u64()).unwrap_or(1),
                "statementsCount": v.get("statementsCount").and_then(|x| x.as_u64()).unwrap_or(0),
            });
            items.push((updated, meta));
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.truncate(200);
    let list: Vec<serde_json::Value> = items.into_iter().map(|(_, m)| m).collect();
    serde_json::json!({ "programs": list }).to_string()
}

fn examples_json() -> String {
    let raw_list = [
        (
            "fibonacci",
            "Fibonacci 10",
            "Deret 10 bilangan Fibonacci pertama menggunakan For Loop",
            SAMPLE,
        ),
        (
            "input_echo",
            "Input & Sapaan",
            "Contoh membaca input pengguna lalu mencetak hasil ke Output",
            EX_INPUT_ECHO,
        ),
        (
            "loops",
            "Perulangan (For, While, Do-While)",
            "Contoh lengkap tiga jenis perulangan dan percabangan If",
            EX_LOOPS,
        ),
        (
            "functions",
            "Fungsi & Pemanggilan (Call)",
            "Memecah logika ke fungsi terpisah dengan parameter & return",
            EX_FUNCTIONS,
        ),
        (
            "arrays",
            "Array & Indeks",
            "Deklarasi array, pengisian elemen dalam loop, dan pembacaan",
            EX_ARRAYS,
        ),
        (
            "input_math",
            "Kalkulasi Input",
            "Membaca beberapa input angka lalu memproses hasil hitungan",
            EX_INPUT,
        ),
    ];
    let mut out = Vec::new();
    for (slug, title, desc, raw) in raw_list {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
            out.push(serde_json::json!({
                "slug": slug,
                "title": title,
                "description": desc,
                "program": val,
            }));
        }
    }
    serde_json::json!({ "examples": out }).to_string()
}

fn parse_language(name: &str) -> Option<Language> {
    let lang = match name.to_ascii_lowercase().as_str() {
        "java" => Language::Java,
        "javascript" | "js" => Language::Javascript,
        "python" | "py" => Language::Python,
        "scala" => Language::Scala,
        "csharp" | "c#" => Language::CSharp,
        "cplusplus" | "c++" | "cpp" => Language::CPlusPlus,
        "c" => Language::C,
        "kotlin" => Language::Kotlin,
        "php" => Language::Php,
        "swift" => Language::Swift,
        "ruby" => Language::Ruby,
        "golang" | "go" => Language::Golang,
        "nodejs" | "node" => Language::NodeJs,
        _ => return None,
    };
    Some(lang)
}

const LANGS: &[&str] = &[
    "java",
    "javascript",
    "python",
    "scala",
    "csharp",
    "c++",
    "c",
    "kotlin",
    "php",
    "swift",
    "ruby",
];

fn page() -> &'static str {
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>FlowRun API</title>
<style>
:root {{ color-scheme: dark; }}
* {{ box-sizing: border-box; }}
body {{ margin:0; font:14px/1.5 system-ui,sans-serif; background:#0f172a; color:#e2e8f0; }}
header {{ padding:16px 24px; border-bottom:1px solid #1e293b; display:flex; align-items:center; gap:12px; }}
header h1 {{ font-size:18px; margin:0; }}
header span {{ color:#64748b; font-size:12px; }}
main {{ display:grid; grid-template-columns:1fr 1fr; gap:16px; padding:16px 24px; height:calc(100vh - 60px); }}
.panel {{ display:flex; flex-direction:column; min-height:0; background:#1e293b; border:1px solid #334155; border-radius:8px; }}
.panel h2 {{ margin:0; padding:10px 14px; font-size:13px; text-transform:uppercase; letter-spacing:.05em; color:#94a3b8; border-bottom:1px solid #334155; }}
textarea {{ flex:1; resize:none; border:0; background:transparent; color:#e2e8f0; font:13px/1.5 ui-monospace,monospace; padding:12px 14px; outline:none; }}
pre {{ flex:1; margin:0; padding:12px 14px; overflow:auto; font:13px/1.5 ui-monospace,monospace; white-space:pre-wrap; }}
.toolbar {{ padding:10px 14px; border-top:1px solid #334155; display:flex; gap:8px; align-items:center; flex-wrap:wrap; }}
button {{ background:#2563eb; color:#fff; border:0; border-radius:6px; padding:8px 14px; font-size:13px; cursor:pointer; }}
button:hover {{ background:#3b82f6; }}
button.ghost {{ background:transparent; border:1px solid #475569; color:#94a3b8; }}
select {{ background:#0f172a; color:#e2e8f0; border:1px solid #475569; border-radius:6px; padding:7px 10px; font-size:13px; }}
#status {{ font-size:12px; color:#64748b; }}
</style></head>
<body>
<header><h1>FlowRun</h1><span>REST API · rust port</span></header>
<main>
<section class="panel">
  <h2>Program (.flowrun JSON)</h2>
  <textarea id="prog" spellcheck="false"></textarea>
  <div class="toolbar">
    <button onclick="run()">▶ Run</button>
    <button class="ghost" onclick="gen()">Generate code</button>
    <select id="lang">{}</select>
    <button class="ghost" onclick="loadSample()">Load sample</button>
    <span id="status"></span>
  </div>
</section>
<section class="panel">
  <h2>Output</h2>
  <pre id="out">// hasil run / codegen muncul di sini</pre>
</section>
</main>
<script>
const $ = s => document.querySelector(s);
async function post(url, payload) {{
  const res = await fetch(url, {{ method:'POST', headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(payload) }});
  return {{ status: res.status, data: await res.json() }};
}}
async function run() {{
  $('#status').textContent = 'running…';
  try {{
    const {{ data }} = await post('/api/run', {{ program: $('#prog').value }});
    $('#out').textContent = data.output ?? ('error: ' + data.error);
    $('#status').textContent = 'done';
  }} catch (e) {{ $('#out').textContent = 'request failed: ' + e; $('#status').textContent = 'failed'; }}
}}
async function gen() {{
  $('#status').textContent = 'generating…';
  try {{
    const {{ data }} = await post('/api/codegen', {{ program: $('#prog').value, lang: $('#lang').value }});
    $('#out').textContent = data.code ?? ('error: ' + data.error);
    $('#status').textContent = 'done';
  }} catch (e) {{ $('#out').textContent = 'request failed: ' + e; $('#status').textContent = 'failed'; }}
}}
async function loadSample() {{
  const res = await fetch('/api/sample');
  const {{ program }} = await res.json();
  $('#prog').value = JSON.stringify(program, null, 2);
}}
loadSample();
</script>
</body></html>
"#,
        LANGS.iter().map(|l| format!("<option>{l}</option>")).collect::<String>()
    ).leak()
}
