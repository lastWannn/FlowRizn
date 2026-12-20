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
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub mod admin_cli;
pub mod auth_db;
pub mod auth_http;
pub mod email;

use flowrun_codegen::Language;
use flowrun_core::{Program, Statement};
use flowrun_examples::{examples_json, SAMPLE};

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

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

fn file_sig(p: &Path) -> (u64, u128) {
    let Ok(m) = std::fs::metadata(p) else {
        return (0, 0);
    };
    let mt = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    (m.len(), mt)
}

/// Content-addressed version tag for the WASM bundle (`flowrun_wasm_bg.wasm` + `flowrun_wasm.js`).
/// Recomputes automatically whenever either file changes on disk so Cloudflare/browsers
/// never pair a stale cached JS glue file with a newly built `.wasm`.
type WasmSig = (u64, u128, u64, u128);
type WasmCacheEntry = Option<(WasmSig, String)>;

fn wasm_version_tag() -> String {
    static CACHE: OnceLock<Mutex<WasmCacheEntry>> = OnceLock::new();
    let (static_root, _) = static_roots();
    let wasm_path = static_root.join("wasm/flowrun_wasm_bg.wasm");
    let js_path = static_root.join("wasm/flowrun_wasm.js");
    let (wl, wm) = file_sig(&wasm_path);
    let (jl, jm) = file_sig(&js_path);
    let sig = (wl, wm, jl, jm);
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some((cached_sig, tag)) = guard.as_ref() {
            if *cached_sig == sig {
                return tag.clone();
            }
        }
    }
    let wb = std::fs::read(&wasm_path).unwrap_or_default();
    let jb = std::fs::read(&js_path).unwrap_or_default();
    let tag = if wb.is_empty() && jb.is_empty() {
        "dev".to_string()
    } else {
        fnv1a_hash(&[&wb, &jb])
    };
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((sig, tag.clone()));
    }
    tag
}

fn rendered_editor_html() -> String {
    WASM_EDITOR_HTML.replace("__WASM_VER__", &wasm_version_tag())
}

/// The Rust/WASM editor page: same engine, served entirely by this binary
/// (the .wasm and its JS glue live in docs/static/wasm/).
const WASM_EDITOR_HTML: &str = include_str!("wasm_editor.html");

const MAX_CONCURRENT_CONNS: usize = 128;
static ACTIVE_CONNS: AtomicUsize = AtomicUsize::new(0);

struct ConnGuard;

impl Drop for ConnGuard {
    fn drop(&mut self) {
        ACTIVE_CONNS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_conn() -> Option<ConnGuard> {
    let mut cur = ACTIVE_CONNS.load(Ordering::Acquire);
    loop {
        if cur >= MAX_CONCURRENT_CONNS {
            return None;
        }
        match ACTIVE_CONNS.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => return Some(ConnGuard),
            Err(next) => cur = next,
        }
    }
}

pub struct AuthContext {
    pub(crate) db: auth_db::AuthDb,
    pub(crate) data_root: PathBuf,
    pub(crate) email_sender: Option<Arc<dyn email::EmailSender>>,
    pub(crate) admin_google_emails: Vec<String>,
    pub(crate) super_admin_google_emails: Vec<String>,
    pub(crate) invite_code: Option<String>,
    pub(crate) rate_limits: auth_db::RateLimitConfig,
    pub(crate) last_cleanup: AtomicU64,
}

impl AuthContext {
    pub fn from_env(data_root: PathBuf) -> Result<Self, String> {
        let email_sender: Option<Arc<dyn email::EmailSender>> =
            email::EmailConfig::from_env().map(|c| Arc::new(email::CurlEmailSender::new(c)) as _);
        let admin_google_emails = std::env::var("FLOWRUN_ADMIN_EMAILS")
            .unwrap_or_default()
            .split(',')
            .map(|x| x.trim().to_ascii_lowercase())
            .filter(|x| !x.is_empty())
            .collect();
        let invite_code = std::env::var("FLOWRUN_INVITE_CODE")
            .ok()
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty());
        let super_admin_google_emails = std::env::var("FLOWRUN_SUPER_ADMIN_EMAILS")
            .unwrap_or_default()
            .split(',')
            .map(|x| x.trim().to_ascii_lowercase())
            .filter(|x| !x.is_empty())
            .collect();
        Self::new_custom(
            data_root,
            email_sender,
            admin_google_emails,
            super_admin_google_emails,
            invite_code,
        )
    }

    pub fn new_custom(
        data_root: PathBuf,
        email_sender: Option<Arc<dyn email::EmailSender>>,
        admin_google_emails: Vec<String>,
        super_admin_google_emails: Vec<String>,
        invite_code: Option<String>,
    ) -> Result<Self, String> {
        let db = auth_db::AuthDb::open(&data_root)?;
        let _ = db.migrate_legacy_json(&data_root)?;
        let rate_limits = auth_db::RateLimitConfig::from_env();
        Ok(Self {
            db,
            data_root,
            email_sender,
            admin_google_emails,
            super_admin_google_emails,
            invite_code: invite_code
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            rate_limits,
            last_cleanup: AtomicU64::new(0),
        })
    }
}

pub fn run_admin_cli(args: &[String], data_root: &Path) -> Option<Result<String, String>> {
    admin_cli::try_run(args, data_root)
}

pub fn serve_on(listener: TcpListener, ctx: Arc<AuthContext>) -> std::io::Result<()> {
    for mut stream in listener.incoming().flatten() {
        let Some(guard) = try_acquire_conn() else {
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
            let _ = respond(
                &mut stream,
                "503 Service Unavailable",
                "application/json",
                &json_error("server busy"),
            );
            continue;
        };
        let ctx_c = Arc::clone(&ctx);
        std::thread::spawn(move || {
            let _guard = guard;
            let _ = handle(stream, &ctx_c);
        });
    }
    Ok(())
}

pub fn run_main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(res) = admin_cli::try_run(&args, &data_root()) {
        match res {
            Ok(msg) => {
                println!("{msg}");
                return;
            }
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
    }
    let root = data_root();
    let ctx = Arc::new(AuthContext::from_env(root).expect("init auth context"));
    let addr = std::env::var("FLOWRUN_API_ADDR").unwrap_or_else(|_| "0.0.0.0:8088".into());
    let listener = TcpListener::bind(&addr).expect("bind");
    eprintln!("flowrun-api listening on {addr}");
    let _ = serve_on(listener, ctx);
}

struct Request {
    method: String,
    path: String,
    query: String,
    cookie: String,
    body: String,
    accept_gzip: bool,
    is_https: bool,
    user_agent: String,
    client_ip: String,
}

fn trusted_proxy_ip(peer_ip: &str) -> bool {
    let Ok(addr) = peer_ip.parse::<std::net::IpAddr>() else {
        return false;
    };
    if addr.is_loopback() {
        return true;
    }
    std::env::var("FLOWRUN_TRUSTED_PROXIES")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|p| p == peer_ip)
}

fn validate_ip_str(raw: &str) -> Option<String> {
    raw.trim()
        .parse::<std::net::IpAddr>()
        .ok()
        .map(|ip| ip.to_string())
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
    let mut forwarded_https = false;
    let mut cookie = String::new();
    let mut user_agent = String::new();
    let mut cf_ip = String::new();
    let mut xff_ip = String::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let n = name.trim();
        let v = value.trim();
        if n.eq_ignore_ascii_case("content-length") {
            content_length = v.parse().unwrap_or(0);
        }
        if n.eq_ignore_ascii_case("accept-encoding") {
            accept_gzip = v.split(',').any(|e| e.trim().eq_ignore_ascii_case("gzip"));
        }
        if n.eq_ignore_ascii_case("x-forwarded-proto")
            && v.split(',')
                .next()
                .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
        {
            forwarded_https = true;
        }
        if n.eq_ignore_ascii_case("cf-visitor")
            && serde_json::from_str::<serde_json::Value>(v)
                .ok()
                .and_then(|j| {
                    j.get("scheme")
                        .and_then(|s| s.as_str())
                        .map(|s| s.eq_ignore_ascii_case("https"))
                })
                .unwrap_or(false)
        {
            forwarded_https = true;
        }
        if n.eq_ignore_ascii_case("cookie") {
            if !cookie.is_empty() {
                cookie.push_str("; ");
            }
            cookie.push_str(v);
        }
        if n.eq_ignore_ascii_case("user-agent") {
            user_agent = v.to_string();
        }
        if n.eq_ignore_ascii_case("cf-connecting-ip") && !v.is_empty() {
            cf_ip = v.to_string();
        }
        if n.eq_ignore_ascii_case("x-forwarded-for") && xff_ip.is_empty() {
            if let Some(first) = v.split(',').next().map(str::trim).filter(|x| !x.is_empty()) {
                xff_ip = first.to_string();
            }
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
    let peer_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();
    let from_proxy = trusted_proxy_ip(&peer_ip);
    let is_https = from_proxy && forwarded_https;
    let client_ip = if from_proxy {
        validate_ip_str(&cf_ip)
            .or_else(|| validate_ip_str(&xff_ip))
            .unwrap_or(peer_ip)
    } else {
        peer_ip
    };
    Some(Request {
        method,
        path,
        query,
        cookie,
        body: String::from_utf8_lossy(&body).into_owned(),
        accept_gzip,
        is_https,
        user_agent,
        client_ip,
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
    respond_extra(stream, status, content_type, "", body)
}

std::thread_local! {
    static CURRENT_REQ_HTTPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CURRENT_REQ_EMBED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const EDITOR_CSP_BASE: &str = "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval' https://accounts.google.com; style-src 'self' 'unsafe-inline' https://accounts.google.com https://fonts.googleapis.com; img-src 'self' data: blob: https:; font-src 'self' data: https://fonts.gstatic.com; connect-src 'self' https://accounts.google.com; frame-src https://accounts.google.com; object-src 'none'; base-uri 'self'; form-action 'self'";

fn security_headers(content_type: &str, is_https: bool) -> String {
    let is_embed = CURRENT_REQ_EMBED.with(|c| c.get());
    security_headers_for(content_type, is_https, is_embed)
}

fn security_headers_for(content_type: &str, is_https: bool, is_embed: bool) -> String {
    let mut h = String::new();
    h.push_str("X-Content-Type-Options: nosniff\r\n");
    h.push_str("Referrer-Policy: strict-origin-when-cross-origin\r\n");
    h.push_str("Permissions-Policy: camera=(), microphone=(), geolocation=()\r\n");
    if is_https {
        h.push_str("Strict-Transport-Security: max-age=31536000; includeSubDomains\r\n");
    }
    if content_type.starts_with("text/html") {
        if is_embed {
            h.push_str(&format!("Content-Security-Policy: {EDITOR_CSP_BASE}\r\n"));
        } else {
            h.push_str(&format!(
                "Content-Security-Policy: {EDITOR_CSP_BASE}; frame-ancestors 'self'\r\n"
            ));
            h.push_str("X-Frame-Options: SAMEORIGIN\r\n");
        }
    } else if content_type.starts_with("application/json") {
        h.push_str("X-Frame-Options: DENY\r\n");
    }
    h
}

fn respond_extra_opts(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &str,
    body: &str,
    is_https: bool,
    _is_html: bool,
) -> std::io::Result<()> {
    let sec = security_headers(content_type, is_https);
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store, private\r\n{sec}{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(())
}

fn respond_extra(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &str,
    body: &str,
) -> std::io::Result<()> {
    let is_https = CURRENT_REQ_HTTPS.with(|c| c.get());
    respond_extra_opts(
        stream,
        status,
        content_type,
        extra_headers,
        body,
        is_https,
        content_type.starts_with("text/html"),
    )
}

/// 302 with a RELATIVE Location: works both behind the nginx `/flowrun/`
/// prefix and on the direct tailnet URL.
fn redirect(stream: &mut TcpStream, location: &str) -> std::io::Result<()> {
    redirect_extra(stream, location, "")
}

fn redirect_extra(
    stream: &mut TcpStream,
    location: &str,
    extra_headers: &str,
) -> std::io::Result<()> {
    let body = format!("moved to {location}");
    let is_https = CURRENT_REQ_HTTPS.with(|c| c.get());
    let sec = security_headers("text/plain; charset=utf-8", is_https);
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nCache-Control: no-store\r\n{sec}{extra_headers}Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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

fn respond_head_only(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    content_len: usize,
) -> std::io::Result<()> {
    let is_https = CURRENT_REQ_HTTPS.with(|c| c.get());
    let sec = security_headers(content_type, is_https);
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store, private\r\n{sec}Content-Length: {content_len}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())
}

fn redirect_head_only(stream: &mut TcpStream, location: &str) -> std::io::Result<()> {
    let is_https = CURRENT_REQ_HTTPS.with(|c| c.get());
    let sec = security_headers("text/plain; charset=utf-8", is_https);
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nCache-Control: no-store\r\n{sec}Content-Type: text/plain; charset=utf-8\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())
}

fn handle(mut stream: TcpStream, ctx: &AuthContext) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(10)))?;
    let Some(req) = read_request(&stream) else {
        return Ok(());
    };
    CURRENT_REQ_HTTPS.with(|c| c.set(req.is_https));
    let is_embed = req
        .query
        .split('&')
        .any(|kv| kv == "view=1" || kv == "readonly=1")
        && (req.path == "/" || req.path == "/index.html");
    CURRENT_REQ_EMBED.with(|c| c.set(is_embed));
    let is_head = req.method == "HEAD";
    let method = if is_head { "GET" } else { req.method.as_str() };
    if let Some(res) = auth_http::handle_auth_route(&mut stream, &req, ctx) {
        return res;
    }
    if let Some(res) = auth_http::handle_admin_route(&mut stream, &req, ctx) {
        return res;
    }
    match (method, req.path.as_str()) {
        // The Rust/WASM editor is served directly at the base URL (no /wasm/ prefix needed).
        ("GET", "/") | ("GET", "/index.html") => {
            let html = rendered_editor_html();
            if is_head {
                respond_head_only(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    html.len(),
                )
            } else {
                respond(&mut stream, "200 OK", "text/html; charset=utf-8", &html)
            }
        }
        // Backwards-compatible redirect from legacy /wasm or /wasm/ links to root, preserving query string.
        ("GET", "/wasm") => {
            let loc = if req.query.is_empty() {
                "./".to_string()
            } else {
                format!("./?{}", req.query)
            };
            if is_head {
                redirect_head_only(&mut stream, &loc)
            } else {
                redirect(&mut stream, &loc)
            }
        }
        ("GET", "/wasm/") => {
            let loc = if req.query.is_empty() {
                "../".to_string()
            } else {
                format!("../?{}", req.query)
            };
            if is_head {
                redirect_head_only(&mut stream, &loc)
            } else {
                redirect(&mut stream, &loc)
            }
        }
        // The original Scala.js editor, kept as the codegen reference.
        ("GET", "/legacy") => {
            if is_head {
                redirect_head_only(&mut stream, "./legacy/")
            } else {
                redirect(&mut stream, "./legacy/")
            }
        }
        ("GET", "/legacy/") => match demo_html() {
            Some(html) => {
                if is_head {
                    respond_head_only(
                        &mut stream,
                        "200 OK",
                        "text/html; charset=utf-8",
                        html.len(),
                    )
                } else {
                    respond(&mut stream, "200 OK", "text/html; charset=utf-8", &html)
                }
            }
            None => respond(
                &mut stream,
                "500 Internal Server Error",
                "application/json",
                &json_error("editor assets not found; set FLOWRUN_REPO"),
            ),
        },
        ("GET", "/playground") => {
            let p = page();
            if is_head {
                respond_head_only(&mut stream, "200 OK", "text/html; charset=utf-8", p.len())
            } else {
                respond(&mut stream, "200 OK", "text/html; charset=utf-8", p)
            }
        }
        ("GET", "/health") => {
            let body = "{\"status\":\"ok\"}";
            if is_head {
                respond_head_only(&mut stream, "200 OK", "application/json", body.len())
            } else {
                respond(&mut stream, "200 OK", "application/json", body)
            }
        }
        ("GET", "/api/sample") => {
            let body = serde_json::json!({ "program": SAMPLE }).to_string();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("GET", "/api/examples") => {
            let body = examples_json();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("GET", "/api/programs") => match auth_http::resolve_request_session(&req, ctx) {
            auth_db::SessionLookup::Revoked { reason } => {
                auth_http::respond_revoked(&mut stream, &reason, req.is_https)
            }
            auth_db::SessionLookup::Active(user) => {
                let body = list_programs_json(ctx, Some(&user));
                respond(&mut stream, "200 OK", "application/json", &body)
            }
            auth_db::SessionLookup::None => {
                let body = list_programs_json(ctx, None);
                respond(&mut stream, "200 OK", "application/json", &body)
            }
        },
        ("POST", "/api/programs") => {
            let user = match auth_http::resolve_request_session(&req, ctx) {
                auth_db::SessionLookup::Revoked { reason } => {
                    return auth_http::respond_revoked(&mut stream, &reason, req.is_https);
                }
                auth_db::SessionLookup::Active(u) => {
                    if u.must_change_password {
                        return respond_pw_change_required(&mut stream);
                    }
                    Some(u)
                }
                auth_db::SessionLookup::None => None,
            };
            handle_save_program(&mut stream, ctx, None, &req.body, user.as_ref())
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
            // Short share links: /p/<id> or /programs/<id> -> ../?p=<id>[&view=1]
            if method == "GET" {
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
                            format!("{up}?p={id}&view=1")
                        } else {
                            format!("{up}?p={id}")
                        };
                        return if is_head {
                            redirect_head_only(&mut stream, &loc)
                        } else {
                            redirect(&mut stream, &loc)
                        };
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
                let session = auth_http::resolve_request_session(&req, ctx);
                let user = match (&session, req.method.as_str()) {
                    (auth_db::SessionLookup::Revoked { reason }, "PUT" | "PATCH" | "DELETE") => {
                        return auth_http::respond_revoked(&mut stream, reason, req.is_https);
                    }
                    (auth_db::SessionLookup::Active(u), "PUT" | "PATCH" | "DELETE")
                        if u.must_change_password =>
                    {
                        return respond_pw_change_required(&mut stream);
                    }
                    (auth_db::SessionLookup::Active(u), _) => Some(u.clone()),
                    _ => None,
                };
                match req.method.as_str() {
                    "GET" => return handle_get_program(&mut stream, ctx, id, user.as_ref()),
                    "PUT" => {
                        return handle_save_program(
                            &mut stream,
                            ctx,
                            Some(id),
                            &req.body,
                            user.as_ref(),
                        );
                    }
                    "PATCH" => {
                        return handle_patch_program(
                            &mut stream,
                            ctx,
                            id,
                            &req.body,
                            user.as_ref(),
                        );
                    }
                    "DELETE" => return handle_delete_program(&mut stream, ctx, id, user.as_ref()),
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
            if method == "GET" {
                // `/legacy/<asset>` serves the same files as `/<asset>`, so the
                // legacy page's relative URLs resolve on every host.
                let asset_path = req
                    .path
                    .strip_prefix("/legacy")
                    .filter(|p| p.starts_with('/'))
                    .unwrap_or(&req.path);
                if let Some((gzipped, resp)) = serve_static(asset_path, req.accept_gzip) {
                    let has_ver = query_param(&req.query, "v").is_some_and(|v| !v.is_empty());
                    return respond_bytes(
                        &mut stream,
                        resp.0,
                        resp.1,
                        resp.2,
                        gzipped,
                        is_head,
                        has_ver,
                    );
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
    // Prefer the precompressed sibling (`file.gz`) when the client accepts it AND
    // the `.gz` file is at least as new as the uncompressed source file.
    if accept_gzip {
        let gz_path = static_root.join(format!("{rel}.gz"));
        let gz_fresh = std::fs::metadata(&gz_path)
            .ok()
            .and_then(|gm| Some((gm.modified().ok()?, meta.modified().ok()?)))
            .is_some_and(|(gm, sm)| gm >= sm);
        if gz_fresh {
            if let Ok(gz) = std::fs::read(&gz_path) {
                return Some((true, (content_type_of(rel), "200 OK", gz)));
            }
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
    head_only: bool,
    immutable: bool,
) -> std::io::Result<()> {
    let encoding = if gzipped {
        "Content-Encoding: gzip\r\n"
    } else {
        ""
    };
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache, no-store, must-revalidate"
    };
    let is_https = CURRENT_REQ_HTTPS.with(|c| c.get());
    let sec = security_headers(content_type, is_https);
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: {cache}\r\nVary: Accept-Encoding\r\n{sec}{encoding}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(&body)?;
    }
    Ok(())
}

fn data_root() -> PathBuf {
    if let Ok(dir) = std::env::var("FLOWRUN_DATA_DIR") {
        let p = PathBuf::from(dir);
        if p.file_name().and_then(|s| s.to_str()) == Some("programs") {
            return p.parent().unwrap_or(&p).to_path_buf();
        }
        return p;
    }
    let repo = std::env::var("FLOWRUN_REPO")
        .unwrap_or_else(|_| "/home/ubuntu/projects/flowrun-rust".into());
    PathBuf::from(repo).join("data")
}

#[derive(Clone, Debug)]
struct OAuthConfig {
    google_client_id: Option<String>,
    google_client_secret: Option<String>,
    public_base_url: String,
}

impl OAuthConfig {
    fn google_enabled(&self) -> bool {
        self.google_client_id
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    }

    fn oauth_redirect_enabled(&self) -> bool {
        self.google_enabled()
            && self
                .google_client_secret
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }
}

fn load_oauth_config(root: &Path) -> OAuthConfig {
    let mut client_id = std::env::var("GOOGLE_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut client_secret = std::env::var("GOOGLE_CLIENT_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut public_base = std::env::var("FLOWRUN_PUBLIC_BASE")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://api.sltwn.sbs/flowrun".to_string());

    let cfg_path = root.join("oauth.json");
    if let Ok(raw) = std::fs::read_to_string(&cfg_path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if client_id.is_none() {
                client_id = v
                    .get("googleClientId")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if client_secret.is_none() {
                client_secret = v
                    .get("googleClientSecret")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(b) = v
                .get("publicBaseUrl")
                .and_then(|x| x.as_str())
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
            {
                public_base = b;
            }
        }
    }

    OAuthConfig {
        google_client_id: client_id,
        google_client_secret: client_secret,
        public_base_url: public_base,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GoogleUser {
    pub sub: String,
    pub email: String,
    pub name: String,
    pub picture: String,
}

pub(crate) fn extract_cookie<'a>(cookie_header: &'a str, name: &str) -> Option<&'a str> {
    for part in cookie_header.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == name {
                let val = v.trim().trim_matches('"');
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

pub(crate) fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(val) = u8::from_str_radix(hex, 16) {
                        out.push(val);
                        i += 3;
                        continue;
                    }
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn atomic_write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", ID_SEQ.fetch_add(1, Ordering::Relaxed)));
    if let Err(e) = std::fs::write(&tmp, content).and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub(crate) fn set_cookie_header(name: &str, token: &str, max_age: u64, is_https: bool) -> String {
    let sec = if is_https { "; Secure" } else { "" };
    format!(
        "Set-Cookie: {name}={token}; Path=/; HttpOnly; SameSite=Lax{sec}; Max-Age={max_age}\r\n"
    )
}

pub(crate) fn clear_cookie_header(name: &str, is_https: bool) -> String {
    let sec = if is_https { "; Secure" } else { "" };
    format!("Set-Cookie: {name}=; Path=/; HttpOnly; SameSite=Lax{sec}; Max-Age=0\r\n")
}

fn respond_pw_change_required(stream: &mut TcpStream) -> std::io::Result<()> {
    respond(
        stream,
        "403 Forbidden",
        "application/json",
        "{\"error\":\"password_change_required\",\"message\":\"Ganti password sementara Anda terlebih dahulu.\"}",
    )
}

pub(crate) fn verify_google_id_token(
    id_token: &str,
    expected_client_id: &str,
) -> Result<GoogleUser, String> {
    let tok = id_token.trim();
    if !(64..=8192).contains(&tok.len())
        || !tok
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("format token Google tidak valid".into());
    }
    let url = format!("https://oauth2.googleapis.com/tokeninfo?id_token={tok}");
    let out = Command::new("/usr/bin/curl")
        .args(["-sS", "--max-time", "10", &url])
        .output()
        .map_err(|e| format!("gagal menghubungi Google: {e}"))?;
    if !out.status.success() {
        return Err("gagal verifikasi token ke Google".into());
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|_| "respons Google tidak valid".to_string())?;
    if let Some(err) = v.get("error_description").or_else(|| v.get("error")) {
        return Err(format!(
            "token Google ditolak: {}",
            err.as_str().unwrap_or("invalid")
        ));
    }
    let aud = v.get("aud").and_then(|x| x.as_str()).unwrap_or("");
    if aud != expected_client_id {
        return Err("Client ID token Google tidak cocok".into());
    }
    let iss = v.get("iss").and_then(|x| x.as_str()).unwrap_or("");
    if iss != "https://accounts.google.com" && iss != "accounts.google.com" {
        return Err("issuer token Google tidak valid".into());
    }
    let exp = v
        .get("exp")
        .and_then(|x| {
            x.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| x.as_u64())
        })
        .unwrap_or(0);
    if exp <= now_secs() {
        return Err("token Google sudah kedaluwarsa".into());
    }
    let email_verified = match v.get("email_verified") {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "true",
        _ => false,
    };
    if !email_verified {
        return Err("email Google belum terverifikasi".into());
    }
    let sub = v
        .get("sub")
        .and_then(|x| x.as_str())
        .filter(|s| auth_db::is_valid_sub(s))
        .ok_or_else(|| "ID pengguna Google tidak valid".to_string())?
        .to_string();
    let email = v
        .get("email")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "email Google tidak ditemukan".to_string())?
        .to_string();
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&email)
        .to_string();
    let picture = v
        .get("picture")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    Ok(GoogleUser {
        sub,
        email,
        name,
        picture,
    })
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
    ctx: &AuthContext,
    explicit_id: Option<&str>,
    body: &str,
    user: Option<&auth_db::UserRecord>,
) -> std::io::Result<()> {
    if user.is_none() {
        return respond(
            stream,
            "401 Unauthorized",
            "application/json",
            "{\"error\":\"login_required\",\"message\":\"Masuk terlebih dahulu untuk menyimpan proyek.\"}",
        );
    }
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

    let dir = ctx.data_root.join("programs");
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
    let existing = if !is_new {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    } else {
        None
    };

    if let Some(ref ex) = existing {
        if let Some(owner) = ex
            .get("ownerSub")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            let req_sub = user.map(|u| u.sub.as_str());
            if req_sub != Some(owner) {
                return respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    "{\"error\":\"forbidden\",\"message\":\"Proyek ini milik akun lain. Buat salinan untuk mengeditnya.\"}",
                );
            }
        }
    }

    let now = now_secs();
    let created_at = existing
        .as_ref()
        .and_then(|v| v.get("createdAt").and_then(|t| t.as_u64()))
        .unwrap_or(now);

    let visibility = parsed
        .get("visibility")
        .and_then(|v| v.as_str())
        .filter(|s| *s == "public" || *s == "private")
        .or_else(|| {
            existing
                .as_ref()
                .and_then(|v| v.get("visibility").and_then(|x| x.as_str()))
        })
        .unwrap_or("public");

    let (functions_count, statements_count) = program_counts(&program);
    let name = if program.name.trim().is_empty() {
        "New Program".to_string()
    } else {
        program.name.clone()
    };

    let owner_sub = user.map(|u| u.sub.as_str());
    let owner_name = user.map(|u| u.name.as_str());
    let owner_picture = user.map(|u| u.picture.as_str());

    let record = serde_json::json!({
        "id": id,
        "name": name,
        "createdAt": created_at,
        "updatedAt": now,
        "functionsCount": functions_count,
        "statementsCount": statements_count,
        "visibility": visibility,
        "ownerSub": owner_sub,
        "ownerName": owner_name,
        "ownerPicture": owner_picture,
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

    if let Err(e) = atomic_write(&path, serialized.as_bytes()) {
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
        "visibility": visibility,
        "ownerName": owner_name,
        "ownerPicture": owner_picture,
        "isOwner": true,
    })
    .to_string();
    respond(
        stream,
        if is_new { "201 Created" } else { "200 OK" },
        "application/json",
        &meta,
    )
}

fn handle_patch_program(
    stream: &mut TcpStream,
    ctx: &AuthContext,
    id: &str,
    body: &str,
    user: Option<&auth_db::UserRecord>,
) -> std::io::Result<()> {
    if user.is_none() {
        return respond(
            stream,
            "401 Unauthorized",
            "application/json",
            "{\"error\":\"login_required\"}",
        );
    }
    let path = ctx.data_root.join("programs").join(format!("{id}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        );
    };
    let Ok(mut record) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error("corrupt program record"),
        );
    };
    if let Some(owner) = record
        .get("ownerSub")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        if user.map(|u| u.sub.as_str()) != Some(owner) {
            return respond(
                stream,
                "403 Forbidden",
                "application/json",
                &json_error("forbidden"),
            );
        }
    }
    let Ok(patch) = serde_json::from_str::<serde_json::Value>(body) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("invalid json"),
        );
    };
    if let Some(vis) = patch
        .get("visibility")
        .and_then(|x| x.as_str())
        .filter(|s| *s == "public" || *s == "private")
    {
        record["visibility"] = serde_json::Value::String(vis.to_string());
    }
    record["updatedAt"] = serde_json::json!(now_secs());
    if let Err(e) = atomic_write(&path, record.to_string().as_bytes()) {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error(&format!("write failed: {e}")),
        );
    }
    let resp = serde_json::json!({
        "id": id,
        "visibility": record.get("visibility").and_then(|x| x.as_str()).unwrap_or("public"),
    })
    .to_string();
    respond(stream, "200 OK", "application/json", &resp)
}

fn handle_get_program(
    stream: &mut TcpStream,
    ctx: &AuthContext,
    id: &str,
    user: Option<&auth_db::UserRecord>,
) -> std::io::Result<()> {
    let path = ctx.data_root.join("programs").join(format!("{id}.json"));
    let Ok(content) = std::fs::read_to_string(&path) else {
        return respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        );
    };
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&content) else {
        return respond(stream, "200 OK", "application/json", &content);
    };
    let owner = v
        .get("ownerSub")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty());
    let is_owner = match owner {
        Some(o) => user.map(|u| u.sub.as_str()) == Some(o),
        None => true,
    };
    let visibility = v
        .get("visibility")
        .and_then(|x| x.as_str())
        .unwrap_or("public");
    if visibility == "private" && !is_owner {
        return respond(
            stream,
            "403 Forbidden",
            "application/json",
            "{\"error\":\"private\",\"message\":\"Proyek ini bersifat privat.\"}",
        );
    }
    // Strip internal ownerSub before returning to client, attach isOwner flag
    if let Some(obj) = v.as_object_mut() {
        obj.remove("ownerSub");
        obj.insert("isOwner".into(), serde_json::Value::Bool(is_owner));
        obj.entry("visibility".to_string())
            .or_insert_with(|| serde_json::Value::String("public".into()));
    }
    respond(stream, "200 OK", "application/json", &v.to_string())
}

fn handle_delete_program(
    stream: &mut TcpStream,
    ctx: &AuthContext,
    id: &str,
    user: Option<&auth_db::UserRecord>,
) -> std::io::Result<()> {
    if user.is_none() {
        return respond(
            stream,
            "401 Unauthorized",
            "application/json",
            "{\"error\":\"login_required\"}",
        );
    }
    let path = ctx.data_root.join("programs").join(format!("{id}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        );
    };
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
        if let Some(owner) = v
            .get("ownerSub")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            if user.map(|u| u.sub.as_str()) != Some(owner) {
                return respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    &json_error("hanya pemilik yang dapat menghapus program ini"),
                );
            }
        }
    }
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

fn list_programs_json(ctx: &AuthContext, user: Option<&auth_db::UserRecord>) -> String {
    if user.is_none() {
        return serde_json::json!({
            "programs": [],
            "loginRequired": true,
        })
        .to_string();
    }
    let dir = ctx.data_root.join("programs");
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
            if let Some(u) = user {
                let owner = v.get("ownerSub").and_then(|x| x.as_str());
                if owner != Some(u.sub.as_str()) {
                    continue;
                }
            } else if v
                .get("ownerSub")
                .and_then(|x| x.as_str())
                .is_some_and(|s| !s.is_empty())
            {
                continue;
            }
            let updated = v.get("updatedAt").and_then(|t| t.as_u64()).unwrap_or(0);
            let meta = serde_json::json!({
                "id": v.get("id").and_then(|x| x.as_str()).unwrap_or(""),
                "name": v.get("name").and_then(|x| x.as_str()).unwrap_or("Untitled"),
                "createdAt": v.get("createdAt").and_then(|x| x.as_u64()).unwrap_or(0),
                "updatedAt": updated,
                "functionsCount": v.get("functionsCount").and_then(|x| x.as_u64()).unwrap_or(1),
                "statementsCount": v.get("statementsCount").and_then(|x| x.as_u64()).unwrap_or(0),
                "visibility": v.get("visibility").and_then(|x| x.as_str()).unwrap_or("public"),
            });
            items.push((updated, meta));
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.truncate(200);
    let list: Vec<serde_json::Value> = items.into_iter().map(|(_, m)| m).collect();
    serde_json::json!({
        "programs": list,
        "loginRequired": false,
    })
    .to_string()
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
<title>FlowRizn API</title>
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
<header><h1>FlowRizn</h1><span>REST API · rust port</span></header>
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_and_query_parsing() {
        assert_eq!(
            extract_cookie(
                "a=1; flowrun_session=deadbeef; b=2",
                auth_http::SESSION_COOKIE_NAME
            ),
            Some("deadbeef")
        );
        assert_eq!(
            extract_cookie("other=123", auth_http::SESSION_COOKIE_NAME),
            None
        );
        assert_eq!(
            query_param("code=abc%2F123&state=xyz+99", "code").as_deref(),
            Some("abc/123")
        );
        assert_eq!(
            query_param("code=abc%2F123&state=xyz+99", "state").as_deref(),
            Some("xyz 99")
        );
        let enc = url_encode("https://api.sltwn.sbs/flowrun/auth/google/callback");
        assert_eq!(
            url_decode(&enc),
            "https://api.sltwn.sbs/flowrun/auth/google/callback"
        );
    }

    #[test]
    fn session_cookie_respects_https_flag() {
        let h_https = set_cookie_header(
            auth_http::SESSION_COOKIE_NAME,
            "abc",
            auth_db::SESSION_TTL_SECS,
            true,
        );
        assert!(h_https.contains("HttpOnly"));
        assert!(h_https.contains("; Secure;"));
        let h_http = set_cookie_header(
            auth_http::SESSION_COOKIE_NAME,
            "abc",
            auth_db::SESSION_TTL_SECS,
            false,
        );
        assert!(!h_http.contains("Secure"));
        assert!(clear_cookie_header(auth_http::SESSION_COOKIE_NAME, true).contains("; Secure;"));
    }

    #[test]
    fn conn_guard_releases_slot_on_drop() {
        let before = ACTIVE_CONNS.load(Ordering::Acquire);
        {
            let guard = try_acquire_conn().expect("acquire slot");
            assert_eq!(ACTIVE_CONNS.load(Ordering::Acquire), before + 1);
            drop(guard);
        }
        assert_eq!(ACTIVE_CONNS.load(Ordering::Acquire), before);
    }

    #[test]
    fn respond_bytes_omits_body_on_head_only() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let handle = std::thread::spawn(move || {
            let (mut server, _) = listener.accept().expect("accept");
            respond_bytes(
                &mut server,
                "application/wasm",
                "200 OK",
                b"0123456789".to_vec(),
                true,
                true,
                true,
            )
            .expect("write head");
        });
        let mut client = TcpStream::connect(addr).expect("connect");
        let mut raw = String::new();
        client.read_to_string(&mut raw).expect("read");
        handle.join().expect("join");

        let (head, body) = raw.split_once("\r\n\r\n").expect("header boundary");
        assert!(head.starts_with("HTTP/1.1 200 OK"));
        assert!(head.contains("Content-Type: application/wasm"));
        assert!(head.contains("Content-Encoding: gzip"));
        assert!(head.contains("Vary: Accept-Encoding"));
        assert!(head.contains("immutable"));
        assert!(head.contains("Content-Length: 10"));
        assert!(body.is_empty());
    }

    #[test]
    fn http_responses_include_security_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let h = std::thread::spawn(move || {
            let (mut s1, _) = listener.accept().expect("a1");
            respond_extra_opts(&mut s1, "200 OK", "application/json", "", "{}", true, false)
                .expect("w1");
            drop(s1);
            let (mut s2, _) = listener.accept().expect("a2");
            respond_extra_opts(
                &mut s2,
                "200 OK",
                "text/html; charset=utf-8",
                "",
                "<!doctype html>",
                true,
                true,
            )
            .expect("w2");
        });
        let mut r1 = String::new();
        TcpStream::connect(addr)
            .unwrap()
            .read_to_string(&mut r1)
            .unwrap();
        let mut r2 = String::new();
        TcpStream::connect(addr)
            .unwrap()
            .read_to_string(&mut r2)
            .unwrap();
        h.join().unwrap();

        let h1 = r1.split_once("\r\n\r\n").unwrap().0;
        let l1: Vec<&str> = h1.split("\r\n").collect();
        assert!(
            l1.contains(&"X-Content-Type-Options: nosniff"),
            "obs-fold/missing nosniff: {h1:?}"
        );
        assert!(
            l1.contains(&"X-Frame-Options: DENY"),
            "obs-fold/missing xfo on api: {h1:?}"
        );
        assert!(
            l1.contains(&"Referrer-Policy: strict-origin-when-cross-origin"),
            "obs-fold/missing rp: {h1:?}"
        );
        assert!(
            l1.contains(&"Permissions-Policy: camera=(), microphone=(), geolocation=()"),
            "obs-fold/missing pp: {h1:?}"
        );
        assert!(
            l1.contains(&"Strict-Transport-Security: max-age=31536000; includeSubDomains"),
            "missing hsts: {h1:?}"
        );

        let h2 = r2.split_once("\r\n\r\n").unwrap().0;
        let l2: Vec<&str> = h2.split("\r\n").collect();
        assert!(
            l2.contains(&"X-Content-Type-Options: nosniff"),
            "obs-fold/missing nosniff html: {h2:?}"
        );
        assert!(
            l2.contains(&"X-Frame-Options: SAMEORIGIN"),
            "normal editor html must set SAMEORIGIN: {h2:?}"
        );
        let csp = l2
            .iter()
            .find(|l| l.starts_with("Content-Security-Policy: "))
            .expect("csp header");
        assert!(
            csp.contains("wasm-unsafe-eval"),
            "csp must allow wasm: {csp}"
        );
        assert!(
            csp.contains("frame-ancestors 'self'"),
            "normal editor html must guard framing: {csp}"
        );
        assert!(
            csp.contains("form-action 'self'"),
            "csp must restrict form-action: {csp}"
        );
    }
}
