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

fn main() {
    let addr = std::env::var("FLOWRUN_API_ADDR").unwrap_or_else(|_| "0.0.0.0:8088".into());
    let listener = TcpListener::bind(&addr).expect("bind");
    eprintln!("flowrun-api listening on {addr}");
    for stream in listener.incoming() {
        if let Ok(stream) = stream {
            std::thread::spawn(move || {
                let _ = handle(stream);
            });
        }
    }
}

struct Request {
    method: String,
    path: String,
    body: String,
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
    let path = parts.next()?.to_string();
    let mut content_length = 0usize;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        if name.trim().eq_ignore_ascii_case("content-length") {
            content_length = value.trim().parse().unwrap_or(0);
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
    })
}

fn find_headers_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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
        ("GET", "/") | ("GET", "/index.html") => {
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", page())
        }
        ("GET", "/health") => respond(&mut stream, "200 OK", "application/json", "{\"status\":\"ok\"}"),
        ("GET", "/api/sample") => {
            let body = serde_json::json!({ "program": SAMPLE }).to_string();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("POST", "/api/run") => {
            let parsed: serde_json::Value = match serde_json::from_str(&req.body) {
                Ok(v) => v,
                Err(e) => return respond(&mut stream, "400 Bad Request", "application/json", &json_error(&e.to_string())),
            };
            let Some(program_text) = parsed.get("program").and_then(|v| v.as_str()) else {
                return respond(&mut stream, "400 Bad Request", "application/json", &json_error("missing 'program'"));
            };
            match Program::from_json(program_text) {
                Ok(program) => match flowrun_core::interpreter::run_program(&program) {
                    Ok((output, _symbols)) => {
                        let body = serde_json::json!({ "output": output }).to_string();
                        respond(&mut stream, "200 OK", "application/json", &body)
                    }
                    Err(e) => {
                        let body = serde_json::json!({ "error": e.to_string() }).to_string();
                        respond(&mut stream, "422 Unprocessable Entity", "application/json", &body)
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
                Err(e) => return respond(&mut stream, "400 Bad Request", "application/json", &json_error(&e.to_string())),
            };
            let Some(program_text) = parsed.get("program").and_then(|v| v.as_str()) else {
                return respond(&mut stream, "400 Bad Request", "application/json", &json_error("missing 'program'"));
            };
            let lang = parsed.get("lang").and_then(|v| v.as_str()).unwrap_or("python");
            let Some(language) = parse_language(lang) else {
                return respond(&mut stream, "400 Bad Request", "application/json", &json_error("unknown language"));
            };
            match Program::from_json(program_text) {
                Ok(program) => match flowrun_codegen::generate(&program, language) {
                    Ok(res) => {
                        let body = serde_json::json!({ "code": res.text() }).to_string();
                        respond(&mut stream, "200 OK", "application/json", &body)
                    }
                    Err(e) => {
                        let body = serde_json::json!({ "error": e }).to_string();
                        respond(&mut stream, "422 Unprocessable Entity", "application/json", &body)
                    }
                },
                Err(e) => {
                    let body = serde_json::json!({ "error": e.to_string() }).to_string();
                    respond(&mut stream, "400 Bad Request", "application/json", &body)
                }
            }
        }
        _ => respond(&mut stream, "404 Not Found", "application/json", &json_error("not found")),
    }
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
    "java", "javascript", "python", "scala", "csharp", "c++", "c", "kotlin", "php", "swift", "ruby",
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
