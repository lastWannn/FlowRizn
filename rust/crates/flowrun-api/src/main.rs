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

use flowrun_codegen::Language;
use flowrun_core::Program;

const SAMPLE: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");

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
    // strip any query string: routes match on the path only
    let path = parts.next()?.split('?').next().unwrap_or("").to_string();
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
