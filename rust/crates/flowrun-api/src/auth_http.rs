use std::net::TcpStream;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::auth_db::{
    is_effective_admin, is_effective_super_admin, is_valid_token, AuthError, LoginOutcome,
    RateLimitBucket, SessionLookup, UserRecord, PENDING_LOGIN_TTL_SECS, SESSION_TTL_SECS,
};
use crate::{
    clear_cookie_header, extract_cookie, json_error, load_oauth_config, query_param,
    redirect_extra, respond, respond_extra, set_cookie_header, url_encode, verify_google_id_token,
    AuthContext, Request,
};

pub(crate) const SESSION_COOKIE_NAME: &str = "flowrun_session";
pub(crate) const PENDING_COOKIE_NAME: &str = "flowrun_pending_login";
const OAUTH_STATE_COOKIE_NAME: &str = "flowrun_oauth_state";
static EMAIL_INFLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const MAX_EMAIL_INFLIGHT: usize = 8;
const CLEANUP_INTERVAL_SECS: u64 = 600;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn maybe_cleanup(ctx: &AuthContext, now: u64) {
    let last = ctx.last_cleanup.load(std::sync::atomic::Ordering::Relaxed);
    if now >= last.saturating_add(CLEANUP_INTERVAL_SECS)
        && ctx
            .last_cleanup
            .compare_exchange(
                last,
                now,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Relaxed,
            )
            .is_ok()
    {
        let _ = ctx.db.cleanup_expired(now);
        let states_dir = ctx.data_root.join("oauth_states");
        if let Ok(entries) = std::fs::read_dir(states_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let expired = std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v.get("expiresAt").and_then(|x| x.as_u64()))
                    .is_none_or(|exp| exp <= now);
                if expired {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
}

pub(crate) fn parse_device_label(ua: &str) -> String {
    let u = ua.trim();
    if u.is_empty() {
        return "Perangkat tidak dikenal".into();
    }
    let browser = if u.contains("Edg/") || u.contains("EdgA/") || u.contains("EdgiOS/") {
        Some("Edge")
    } else if u.contains("OPR/") || u.contains("Opera") {
        Some("Opera")
    } else if u.contains("SamsungBrowser/") {
        Some("Samsung Internet")
    } else if u.contains("Firefox/") || u.contains("FxiOS/") {
        Some("Firefox")
    } else if u.contains("Chrome/") || u.contains("CriOS/") {
        Some("Chrome")
    } else if u.contains("Safari/") {
        Some("Safari")
    } else {
        None
    };

    let os = if u.contains("iPhone") {
        Some("iPhone")
    } else if u.contains("iPad") {
        Some("iPad")
    } else if u.contains("Android") {
        Some("Android")
    } else if u.contains("Windows") {
        Some("Windows")
    } else if u.contains("CrOS") {
        Some("ChromeOS")
    } else if u.contains("Mac OS X") || u.contains("Macintosh") {
        Some("macOS")
    } else if u.contains("Linux") {
        Some("Linux")
    } else {
        None
    };

    match (browser, os) {
        (Some(b), Some(o)) => format!("{b} di {o}"),
        (Some(b), None) => b.to_string(),
        (None, Some(o)) => format!("Browser di {o}"),
        (None, None) => "Perangkat tidak dikenal".into(),
    }
}

pub(crate) fn mask_ip(ip: &str) -> String {
    let ip = ip.trim();
    if ip.is_empty() {
        return String::new();
    }
    if ip.contains('.') && !ip.contains(':') {
        let mut parts = ip.split('.');
        if let (Some(a), Some(b), Some(c), Some(_)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        {
            return format!("{a}.{b}.{c}.x");
        }
    }
    if ip.contains(':') {
        let segs: Vec<&str> = ip.split(':').take(3).collect();
        if !segs.is_empty() {
            return format!("{}:x", segs.join(":"));
        }
    }
    "x".into()
}

pub(crate) fn user_to_json(u: &UserRecord, ctx: &AuthContext) -> serde_json::Value {
    serde_json::json!({
        "sub": u.sub,
        "username": u.username,
        "email": u.email,
        "name": u.name,
        "picture": u.picture,
        "provider": u.provider,
        "isAdmin": is_effective_admin(u, &ctx.admin_google_emails, &ctx.super_admin_google_emails),
        "isSuperAdmin": is_effective_super_admin(u, &ctx.super_admin_google_emails),
        "mustChangePassword": u.must_change_password,
    })
}

fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn respond_auth_error(stream: &mut TcpStream, err: AuthError) -> std::io::Result<()> {
    match err {
        AuthError::InvalidInput(m) => respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error(&m),
        ),
        AuthError::Conflict(m) => {
            respond(stream, "409 Conflict", "application/json", &json_error(&m))
        }
        AuthError::Unauthorized(m) => respond(
            stream,
            "401 Unauthorized",
            "application/json",
            &json_error(&m),
        ),
        AuthError::Forbidden(m) => {
            respond(stream, "403 Forbidden", "application/json", &json_error(&m))
        }
        AuthError::NotFound(m) => {
            respond(stream, "404 Not Found", "application/json", &json_error(&m))
        }
        AuthError::RateLimited(secs) => {
            let msg = format!("Terlalu banyak percobaan. Coba lagi dalam {secs} detik.");
            let body =
                serde_json::json!({ "error": "rate_limited", "message": msg, "retryAfter": secs })
                    .to_string();
            respond(stream, "429 Too Many Requests", "application/json", &body)
        }
        AuthError::Internal(m) => {
            eprintln!("[auth error] {m}");
            respond(
                stream,
                "500 Internal Server Error",
                "application/json",
                &json_error("Terjadi kesalahan server."),
            )
        }
    }
}

pub(crate) fn resolve_request_session(req: &Request, ctx: &AuthContext) -> SessionLookup {
    let now = now_secs();
    maybe_cleanup(ctx, now);
    let Some(tok) = extract_cookie(&req.cookie, SESSION_COOKIE_NAME) else {
        return SessionLookup::None;
    };
    ctx.db.load_session(tok, now).unwrap_or(SessionLookup::None)
}

pub(crate) fn respond_revoked(
    stream: &mut TcpStream,
    reason: &str,
    is_https: bool,
) -> std::io::Result<()> {
    let body = serde_json::json!({
        "error": "session_revoked",
        "revokedReason": reason,
    })
    .to_string();
    respond_extra(
        stream,
        "401 Unauthorized",
        "application/json",
        &clear_cookie_header(SESSION_COOKIE_NAME, is_https),
        &body,
    )
}

pub(crate) fn handle_auth_route(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> Option<std::io::Result<()>> {
    let method = if req.method == "HEAD" {
        "GET"
    } else {
        req.method.as_str()
    };
    match (method, req.path.as_str()) {
        ("GET", "/api/auth/config") => Some(handle_auth_config(stream, ctx)),
        ("GET", "/api/auth/me") => Some(handle_auth_me(stream, req, ctx)),
        ("POST", "/api/auth/register") => Some(handle_register(stream, req, ctx)),
        ("POST", "/api/auth/login") => Some(handle_login(stream, req, ctx)),
        ("GET", "/api/auth/login/pending") => Some(handle_login_pending(stream, req, ctx)),
        ("POST", "/api/auth/login/confirm") => Some(handle_login_confirm(stream, req, ctx)),
        ("POST", "/api/auth/login/cancel") => Some(handle_login_cancel(stream, req, ctx)),
        ("POST", "/api/auth/change-password") => Some(handle_change_password(stream, req, ctx)),
        ("POST", "/api/auth/forgot-password") => Some(handle_forgot_password(stream, req, ctx)),
        ("POST", "/api/auth/reset-password") => Some(handle_reset_password(stream, req, ctx)),
        ("POST", "/api/auth/logout") => Some(handle_logout(stream, req, ctx)),
        ("POST", "/api/auth/google") => Some(handle_auth_google_token(stream, req, ctx)),
        ("GET", "/auth/google") => Some(handle_oauth_google_start(stream, req, ctx)),
        ("GET", "/auth/google/callback") => Some(handle_oauth_google_callback(stream, req, ctx)),
        _ => None,
    }
}

fn handle_auth_config(stream: &mut TcpStream, ctx: &AuthContext) -> std::io::Result<()> {
    let cfg = load_oauth_config(&ctx.data_root);
    let body = serde_json::json!({
        "googleEnabled": cfg.google_enabled(),
        "googleClientId": cfg.google_client_id,
        "oauthRedirectEnabled": cfg.oauth_redirect_enabled(),
        "redirectUri": format!("{}/auth/google/callback", cfg.public_base_url),
        "localAuthEnabled": true,
        "emailResetEnabled": ctx.email_sender.is_some(),
        "inviteCodeRequired": ctx.invite_code.is_some(),
    })
    .to_string();
    respond(stream, "200 OK", "application/json", &body)
}

fn handle_auth_me(stream: &mut TcpStream, req: &Request, ctx: &AuthContext) -> std::io::Result<()> {
    let cfg = load_oauth_config(&ctx.data_root);
    match resolve_request_session(req, ctx) {
        SessionLookup::Active(user) => {
            let body = serde_json::json!({
                "authenticated": true,
                "googleEnabled": cfg.google_enabled(),
                "localAuthEnabled": true,
                "emailResetEnabled": ctx.email_sender.is_some(),
                "inviteCodeRequired": ctx.invite_code.is_some(),
                "user": user_to_json(&user, ctx),
            })
            .to_string();
            respond(stream, "200 OK", "application/json", &body)
        }
        SessionLookup::Revoked { reason } => {
            let body = serde_json::json!({
                "authenticated": false,
                "revokedReason": reason,
                "googleEnabled": cfg.google_enabled(),
                "localAuthEnabled": true,
                "emailResetEnabled": ctx.email_sender.is_some(),
                "inviteCodeRequired": ctx.invite_code.is_some(),
            })
            .to_string();
            respond_extra(
                stream,
                "200 OK",
                "application/json",
                &clear_cookie_header(SESSION_COOKIE_NAME, req.is_https),
                &body,
            )
        }
        SessionLookup::None => {
            let body = serde_json::json!({
                "authenticated": false,
                "googleEnabled": cfg.google_enabled(),
                "localAuthEnabled": true,
                "emailResetEnabled": ctx.email_sender.is_some(),
                "inviteCodeRequired": ctx.invite_code.is_some(),
            })
            .to_string();
            respond(stream, "200 OK", "application/json", &body)
        }
    }
}

fn handle_register(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let now = now_secs();
    if let Err(e) = ctx.db.check_rate_limit(
        RateLimitBucket::RegisterIp,
        &req.client_ip,
        &ctx.rate_limits,
        now,
    ) {
        return respond_auth_error(stream, e);
    }
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("Format JSON tidak valid."),
        );
    };
    if let Some(ref expected_code) = ctx.invite_code {
        let provided = parsed
            .get("inviteCode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if !ct_eq(provided, expected_code) {
            let _ = ctx.db.record_rate_limit_hit(
                RateLimitBucket::RegisterIp,
                &req.client_ip,
                &ctx.rate_limits,
                now,
            );
            return respond(
                stream,
                "403 Forbidden",
                "application/json",
                &json_error("Kode kelas tidak valid."),
            );
        }
    }
    let name = parsed.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let username = parsed
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let email = parsed.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let password = parsed
        .get("password")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let _ = ctx.db.record_rate_limit_hit(
        RateLimitBucket::RegisterIp,
        &req.client_ip,
        &ctx.rate_limits,
        now,
    );

    let user = match ctx
        .db
        .register_local_user(name, username, email, password, now)
    {
        Ok(u) => u,
        Err(e) => return respond_auth_error(stream, e),
    };
    let dev = parse_device_label(&req.user_agent);
    let ip_hint = mask_ip(&req.client_ip);
    match ctx.db.begin_login_session(&user, None, &dev, &ip_hint, now) {
        Ok(LoginOutcome::Authenticated {
            session_token,
            user,
        }) => {
            let body = serde_json::json!({
                "authenticated": true,
                "user": user_to_json(&user, ctx),
            })
            .to_string();
            respond_extra(
                stream,
                "201 Created",
                "application/json",
                &set_cookie_header(
                    SESSION_COOKIE_NAME,
                    &session_token,
                    SESSION_TTL_SECS,
                    req.is_https,
                ),
                &body,
            )
        }
        Ok(_) => respond_auth_error(stream, AuthError::Internal("unexpected pending".into())),
        Err(e) => respond_auth_error(stream, e),
    }
}

fn handle_login(stream: &mut TcpStream, req: &Request, ctx: &AuthContext) -> std::io::Result<()> {
    let now = now_secs();
    if let Err(e) = ctx.db.check_rate_limit(
        RateLimitBucket::LoginFailIp,
        &req.client_ip,
        &ctx.rate_limits,
        now,
    ) {
        return respond_auth_error(stream, e);
    }
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("Format JSON tidak valid."),
        );
    };
    let identifier = parsed
        .get("identifier")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let password = parsed
        .get("password")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let maybe_local = ctx
        .db
        .find_user_by_identifier(identifier)
        .ok()
        .flatten()
        .filter(|u| u.provider == "local");
    if let Some(ref u) = maybe_local {
        if let Err(e) = ctx.db.check_rate_limit(
            RateLimitBucket::LoginFailAccount,
            &u.sub,
            &ctx.rate_limits,
            now,
        ) {
            return respond_auth_error(stream, e);
        }
    }

    let user = match ctx.db.authenticate_local_user(identifier, password) {
        Ok(u) => {
            let _ = ctx
                .db
                .clear_rate_limit(RateLimitBucket::LoginFailAccount, &u.sub);
            u
        }
        Err(e @ AuthError::Unauthorized(_)) => {
            let _ = ctx.db.record_rate_limit_hit(
                RateLimitBucket::LoginFailIp,
                &req.client_ip,
                &ctx.rate_limits,
                now,
            );
            if let Some(ref u) = maybe_local {
                let _ = ctx.db.record_rate_limit_hit(
                    RateLimitBucket::LoginFailAccount,
                    &u.sub,
                    &ctx.rate_limits,
                    now,
                );
            }
            return respond_auth_error(stream, e);
        }
        Err(e) => return respond_auth_error(stream, e),
    };

    finish_login_for_user(stream, req, ctx, &user, now)
}

fn finish_login_for_user(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
    user: &UserRecord,
    now: u64,
) -> std::io::Result<()> {
    let current_tok = extract_cookie(&req.cookie, SESSION_COOKIE_NAME);
    let dev = parse_device_label(&req.user_agent);
    let ip_hint = mask_ip(&req.client_ip);
    match ctx
        .db
        .begin_login_session(user, current_tok, &dev, &ip_hint, now)
    {
        Ok(LoginOutcome::Authenticated {
            session_token,
            user,
        }) => {
            let body = serde_json::json!({
                "authenticated": true,
                "user": user_to_json(&user, ctx),
            })
            .to_string();
            respond_extra(
                stream,
                "200 OK",
                "application/json",
                &set_cookie_header(
                    SESSION_COOKIE_NAME,
                    &session_token,
                    SESSION_TTL_SECS,
                    req.is_https,
                ),
                &body,
            )
        }
        Ok(LoginOutcome::NeedsConfirmation {
            pending_token,
            active_session,
        }) => {
            let body = serde_json::json!({
                "requiresConfirmation": true,
                "activeSession": {
                    "deviceLabel": active_session.device_label,
                    "lastSeenAt": active_session.last_seen_at,
                }
            })
            .to_string();
            respond_extra(
                stream,
                "409 Conflict",
                "application/json",
                &set_cookie_header(
                    PENDING_COOKIE_NAME,
                    &pending_token,
                    PENDING_LOGIN_TTL_SECS,
                    req.is_https,
                ),
                &body,
            )
        }
        Err(e) => respond_auth_error(stream, e),
    }
}

fn handle_login_pending(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let now = now_secs();
    if let Some(tok) = extract_cookie(&req.cookie, PENDING_COOKIE_NAME) {
        if let Ok(Some(info)) = ctx.db.inspect_pending_login(tok, now) {
            let body = serde_json::json!({
                "pending": true,
                "activeSession": {
                    "deviceLabel": info.device_label,
                    "lastSeenAt": info.last_seen_at,
                }
            })
            .to_string();
            return respond(stream, "200 OK", "application/json", &body);
        }
    }
    respond_extra(
        stream,
        "200 OK",
        "application/json",
        &clear_cookie_header(PENDING_COOKIE_NAME, req.is_https),
        "{\"pending\":false}",
    )
}

fn handle_login_confirm(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let now = now_secs();
    let Some(tok) = extract_cookie(&req.cookie, PENDING_COOKIE_NAME) else {
        return respond(
            stream,
            "401 Unauthorized",
            "application/json",
            &json_error("Konfirmasi login tidak ditemukan."),
        );
    };
    match ctx.db.confirm_pending_login(tok, now) {
        Ok((session_token, user)) => {
            let cookies = format!(
                "{}{}",
                set_cookie_header(
                    SESSION_COOKIE_NAME,
                    &session_token,
                    SESSION_TTL_SECS,
                    req.is_https
                ),
                clear_cookie_header(PENDING_COOKIE_NAME, req.is_https)
            );
            let body = serde_json::json!({
                "authenticated": true,
                "user": user_to_json(&user, ctx),
            })
            .to_string();
            respond_extra(stream, "200 OK", "application/json", &cookies, &body)
        }
        Err(e) => {
            let extra = clear_cookie_header(PENDING_COOKIE_NAME, req.is_https);
            let (status, msg) = match e {
                AuthError::Forbidden(m) => ("403 Forbidden", m),
                AuthError::Unauthorized(m) => ("401 Unauthorized", m),
                _ => (
                    "500 Internal Server Error",
                    "Terjadi kesalahan server.".into(),
                ),
            };
            respond_extra(
                stream,
                status,
                "application/json",
                &extra,
                &json_error(&msg),
            )
        }
    }
}

fn handle_login_cancel(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    if let Some(tok) = extract_cookie(&req.cookie, PENDING_COOKIE_NAME) {
        let _ = ctx.db.cancel_pending_login(tok);
    }
    respond_extra(
        stream,
        "200 OK",
        "application/json",
        &clear_cookie_header(PENDING_COOKIE_NAME, req.is_https),
        "{\"ok\":true}",
    )
}

fn handle_change_password(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let user = match resolve_request_session(req, ctx) {
        SessionLookup::Active(u) => u,
        SessionLookup::Revoked { reason } => return respond_revoked(stream, &reason, req.is_https),
        SessionLookup::None => {
            return respond(
                stream,
                "401 Unauthorized",
                "application/json",
                &json_error("Silakan masuk terlebih dahulu."),
            );
        }
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("Format JSON tidak valid."),
        );
    };
    let cur = parsed
        .get("currentPassword")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let next = parsed
        .get("newPassword")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match ctx.db.change_password(&user.sub, cur, next, now_secs()) {
        Ok(()) => respond(stream, "200 OK", "application/json", "{\"ok\":true}"),
        Err(e) => respond_auth_error(stream, e),
    }
}

fn handle_forgot_password(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let Some(ref sender) = ctx.email_sender else {
        let body = serde_json::json!({
            "error": "email_not_configured",
            "message": "Reset password lewat email belum aktif. Silakan hubungi admin atau dosen."
        })
        .to_string();
        return respond(stream, "503 Service Unavailable", "application/json", &body);
    };
    let now = now_secs();
    if let Err(e) = ctx.db.check_rate_limit(
        RateLimitBucket::ResetIp,
        &req.client_ip,
        &ctx.rate_limits,
        now,
    ) {
        return respond_auth_error(stream, e);
    }
    let _ = ctx.db.record_rate_limit_hit(
        RateLimitBucket::ResetIp,
        &req.client_ip,
        &ctx.rate_limits,
        now,
    );
    let identifier = serde_json::from_str::<serde_json::Value>(&req.body)
        .ok()
        .and_then(|v| {
            v.get("identifier")
                .and_then(|x| x.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();

    if !identifier.trim().is_empty() {
        let maybe_user = ctx
            .db
            .find_user_by_identifier(&identifier)
            .ok()
            .flatten()
            .filter(|u| u.provider == "local" && !u.disabled);
        if let Some(u) = maybe_user {
            if ctx
                .db
                .check_rate_limit(RateLimitBucket::ResetAccount, &u.sub, &ctx.rate_limits, now)
                .is_ok()
            {
                let _ = ctx.db.record_rate_limit_hit(
                    RateLimitBucket::ResetAccount,
                    &u.sub,
                    &ctx.rate_limits,
                    now,
                );
                if let Ok((user, code)) = ctx.db.create_password_reset_code_for_sub(&u.sub, now) {
                    if EMAIL_INFLIGHT.fetch_add(1, std::sync::atomic::Ordering::AcqRel)
                        < MAX_EMAIL_INFLIGHT
                    {
                        let sender_c = std::sync::Arc::clone(sender);
                        std::thread::spawn(move || {
                            if let Err(e) = sender_c.send_reset_otp(&user.email, &user.name, &code)
                            {
                                eprintln!("[email reset] gagal kirim OTP: {e}");
                            }
                            EMAIL_INFLIGHT.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                        });
                    } else {
                        EMAIL_INFLIGHT.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                    }
                }
            }
        }
    }

    let body = serde_json::json!({
        "ok": true,
        "message": "Jika akun terdaftar, kode reset 6 digit telah dikirim ke email terdaftar."
    })
    .to_string();
    respond(stream, "200 OK", "application/json", &body)
}

fn handle_reset_password(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let now = now_secs();
    if let Err(e) = ctx.db.check_rate_limit(
        RateLimitBucket::LoginFailIp,
        &req.client_ip,
        &ctx.rate_limits,
        now,
    ) {
        return respond_auth_error(stream, e);
    }
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("Format JSON tidak valid."),
        );
    };
    let identifier = parsed
        .get("identifier")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let code = parsed.get("code").and_then(|v| v.as_str()).unwrap_or("");
    let new_pw = parsed
        .get("newPassword")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match ctx
        .db
        .consume_password_reset_code(identifier, code, new_pw, now_secs())
    {
        Ok(()) => respond(stream, "200 OK", "application/json", "{\"ok\":true}"),
        Err(e) => {
            if matches!(e, AuthError::Unauthorized(_)) {
                let _ = ctx.db.record_rate_limit_hit(
                    RateLimitBucket::LoginFailIp,
                    &req.client_ip,
                    &ctx.rate_limits,
                    now,
                );
            }
            respond_auth_error(stream, e)
        }
    }
}

fn handle_logout(stream: &mut TcpStream, req: &Request, ctx: &AuthContext) -> std::io::Result<()> {
    let now = now_secs();
    if let Some(tok) = extract_cookie(&req.cookie, SESSION_COOKIE_NAME) {
        let _ = ctx.db.revoke_session_by_token(tok, "logout", now);
    }
    if let Some(ptok) = extract_cookie(&req.cookie, PENDING_COOKIE_NAME) {
        let _ = ctx.db.cancel_pending_login(ptok);
    }
    let extra = format!(
        "{}{}",
        clear_cookie_header(SESSION_COOKIE_NAME, req.is_https),
        clear_cookie_header(PENDING_COOKIE_NAME, req.is_https)
    );
    respond_extra(
        stream,
        "200 OK",
        "application/json",
        &extra,
        "{\"authenticated\":false}",
    )
}

fn handle_auth_google_token(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let cfg = load_oauth_config(&ctx.data_root);
    let Some(client_id) = cfg.google_client_id.as_deref() else {
        return respond(
            stream,
            "503 Service Unavailable",
            "application/json",
            &json_error("GOOGLE_CLIENT_ID belum dikonfigurasi di server"),
        );
    };
    let parsed: serde_json::Value = match serde_json::from_str(&req.body) {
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
    let Some(credential) = parsed.get("credential").and_then(|v| v.as_str()) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("missing 'credential'"),
        );
    };
    let gu = match verify_google_id_token(credential, client_id) {
        Ok(u) => u,
        Err(msg) => {
            return respond(
                stream,
                "401 Unauthorized",
                "application/json",
                &json_error(&msg),
            );
        }
    };
    let now = now_secs();
    let user = match ctx
        .db
        .upsert_google_user(&gu.sub, &gu.email, &gu.name, &gu.picture, now)
    {
        Ok(u) => u,
        Err(e) => return respond_auth_error(stream, e),
    };
    if user.disabled {
        return respond(
            stream,
            "403 Forbidden",
            "application/json",
            &json_error("Akun Anda sedang dinonaktifkan. Hubungi admin atau dosen."),
        );
    }
    finish_login_for_user(stream, req, ctx, &user, now)
}

fn handle_oauth_google_start(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    let cfg = load_oauth_config(&ctx.data_root);
    let Some(client_id) = cfg.google_client_id.as_deref() else {
        return crate::redirect(stream, "../?login_err=not_configured");
    };
    if !cfg.oauth_redirect_enabled() {
        return crate::redirect(stream, "../?login_err=use_gis");
    }
    let Ok(state) = crate::auth_db::random_hex_strict(24) else {
        return crate::redirect(stream, "../?login_err=session_error");
    };
    let state_path = ctx
        .data_root
        .join("oauth_states")
        .join(format!("{state}.json"));
    let _ = crate::atomic_write(
        &state_path,
        serde_json::json!({ "expiresAt": now_secs() + 600 })
            .to_string()
            .as_bytes(),
    );
    let redirect_uri = format!("{}/auth/google/callback", cfg.public_base_url);
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope=openid%20email%20profile&state={}&prompt=select_account",
        url_encode(client_id),
        url_encode(&redirect_uri),
        url_encode(&state),
    );
    redirect_extra(
        stream,
        &url,
        &set_cookie_header(OAUTH_STATE_COOKIE_NAME, &state, 600, req.is_https),
    )
}

fn handle_oauth_google_callback(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> std::io::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let cfg = load_oauth_config(&ctx.data_root);
    let (Some(client_id), Some(client_secret)) = (
        cfg.google_client_id.as_deref(),
        cfg.google_client_secret.as_deref(),
    ) else {
        return crate::redirect(stream, "../../?login_err=not_configured");
    };
    let Some(code) = query_param(&req.query, "code") else {
        return crate::redirect(stream, "../../?login_err=cancelled");
    };
    let Some(state) = query_param(&req.query, "state") else {
        return crate::redirect(stream, "../../?login_err=bad_state");
    };
    let state_cookie = extract_cookie(&req.cookie, OAUTH_STATE_COOKIE_NAME).unwrap_or("");
    let clear_state = clear_cookie_header(OAUTH_STATE_COOKIE_NAME, req.is_https);
    if state.len() != 48
        || !state.bytes().all(|b| b.is_ascii_hexdigit())
        || !ct_eq(state_cookie, &state)
    {
        return redirect_extra(stream, "../../?login_err=bad_state", &clear_state);
    }
    let state_path = ctx
        .data_root
        .join("oauth_states")
        .join(format!("{state}.json"));
    let state_ok = std::fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("expiresAt").and_then(|x| x.as_u64()))
        .is_some_and(|exp| exp > now_secs());
    let _ = std::fs::remove_file(&state_path);
    if !state_ok {
        return crate::redirect(stream, "../../?login_err=expired_state");
    }

    let redirect_uri = format!("{}/auth/google/callback", cfg.public_base_url);
    let form = format!(
        "code={}&client_id={}&client_secret={}&redirect_uri={}&grant_type=authorization_code",
        url_encode(&code),
        url_encode(client_id),
        url_encode(client_secret),
        url_encode(&redirect_uri),
    );
    let out = Command::new("/usr/bin/curl")
        .args([
            "-sS",
            "--max-time",
            "10",
            "-X",
            "POST",
            "https://oauth2.googleapis.com/token",
            "-H",
            "Content-Type: application/x-www-form-urlencoded",
            "--data-binary",
            "@-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(form.as_bytes())?;
            }
            child.wait_with_output()
        });
    let body = match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        _ => return crate::redirect(stream, "../../?login_err=token_exchange"),
    };
    let token_json: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(_) => return crate::redirect(stream, "../../?login_err=token_parse"),
    };
    let Some(id_token) = token_json.get("id_token").and_then(|x| x.as_str()) else {
        return crate::redirect(stream, "../../?login_err=no_id_token");
    };
    let Ok(gu) = verify_google_id_token(id_token, client_id) else {
        return crate::redirect(stream, "../../?login_err=verify_failed");
    };
    let now = now_secs();
    let Ok(user) = ctx
        .db
        .upsert_google_user(&gu.sub, &gu.email, &gu.name, &gu.picture, now)
    else {
        return crate::redirect(stream, "../../?login_err=session_error");
    };
    if user.disabled {
        return crate::redirect(stream, "../../?login_err=disabled");
    }
    let current_tok =
        extract_cookie(&req.cookie, SESSION_COOKIE_NAME).filter(|t| is_valid_token(t));
    let dev = parse_device_label(&req.user_agent);
    let ip_hint = mask_ip(&req.client_ip);
    match ctx
        .db
        .begin_login_session(&user, current_tok, &dev, &ip_hint, now)
    {
        Ok(LoginOutcome::Authenticated { session_token, .. }) => redirect_extra(
            stream,
            "../../?login=ok",
            &format!(
                "{}{}",
                clear_state,
                set_cookie_header(
                    SESSION_COOKIE_NAME,
                    &session_token,
                    SESSION_TTL_SECS,
                    req.is_https,
                )
            ),
        ),
        Ok(LoginOutcome::NeedsConfirmation { pending_token, .. }) => redirect_extra(
            stream,
            "../../?pending_login=1",
            &format!(
                "{}{}",
                clear_state,
                set_cookie_header(
                    PENDING_COOKIE_NAME,
                    &pending_token,
                    PENDING_LOGIN_TTL_SECS,
                    req.is_https,
                )
            ),
        ),
        Err(_) => crate::redirect(stream, "../../?login_err=session_error"),
    }
}

fn protected_admin_target_reason(
    actor_sub: &str,
    actor_is_super: bool,
    target_u: &UserRecord,
    ctx: &AuthContext,
) -> Option<&'static str> {
    if actor_is_super {
        return None;
    }
    if is_effective_super_admin(target_u, &ctx.super_admin_google_emails) {
        return Some("Akun super admin hanya dapat dikelola oleh super admin.");
    }
    if target_u.sub != actor_sub
        && is_effective_admin(
            target_u,
            &ctx.admin_google_emails,
            &ctx.super_admin_google_emails,
        )
    {
        return Some("Akun admin lain hanya dapat dikelola oleh super admin.");
    }
    None
}

pub(crate) fn handle_admin_route(
    stream: &mut TcpStream,
    req: &Request,
    ctx: &AuthContext,
) -> Option<std::io::Result<()>> {
    if !req.path.starts_with("/api/admin/") {
        return None;
    }
    let actor = match resolve_request_session(req, ctx) {
        SessionLookup::Active(u) => u,
        SessionLookup::Revoked { reason } => {
            return Some(respond_revoked(stream, &reason, req.is_https));
        }
        SessionLookup::None => {
            return Some(respond(
                stream,
                "401 Unauthorized",
                "application/json",
                &json_error("Silakan masuk terlebih dahulu."),
            ));
        }
    };
    if actor.must_change_password {
        return Some(respond(
            stream,
            "403 Forbidden",
            "application/json",
            "{\"error\":\"password_change_required\",\"message\":\"Ganti password sementara Anda terlebih dahulu.\"}",
        ));
    }
    let actor_is_super = is_effective_super_admin(&actor, &ctx.super_admin_google_emails);
    if !is_effective_admin(
        &actor,
        &ctx.admin_google_emails,
        &ctx.super_admin_google_emails,
    ) {
        return Some(respond(
            stream,
            "403 Forbidden",
            "application/json",
            &json_error("Akses khusus admin."),
        ));
    }

    let method = if req.method == "HEAD" {
        "GET"
    } else {
        req.method.as_str()
    };
    let rest = req.path.strip_prefix("/api/admin/").unwrap_or("");
    let now = now_secs();

    if method == "GET" && rest.trim_end_matches('/') == "users" {
        let q = query_param(&req.query, "q").unwrap_or_default();
        let page = query_param(&req.query, "page")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(1)
            .max(1);
        let per_page = 50u32;
        return Some(match ctx.db.admin_list_users(&q, page, per_page, now) {
            Ok((items, total)) => {
                let users_json: Vec<serde_json::Value> = items
                    .into_iter()
                    .map(|it| {
                        let u = it.user;
                        let is_protected =
                            protected_admin_target_reason(&actor.sub, actor_is_super, &u, ctx)
                                .is_some();
                        let active = if is_protected {
                            None
                        } else {
                            it.active_session.map(|s| {
                                serde_json::json!({
                                    "deviceLabel": s.device_label,
                                    "lastSeenAt": s.last_seen_at,
                                })
                            })
                        };
                        serde_json::json!({
                            "sub": u.sub,
                            "provider": u.provider,
                            "username": u.username,
                            "email": u.email,
                            "name": u.name,
                            "mustChangePassword": u.must_change_password,
                            "isAdmin": is_effective_admin(&u, &ctx.admin_google_emails, &ctx.super_admin_google_emails),
                            "isSuperAdmin": is_effective_super_admin(&u, &ctx.super_admin_google_emails),
                            "disabled": u.disabled,
                            "createdAt": u.created_at,
                            "lastLoginAt": u.last_login_at,
                            "activeSession": active,
                        })
                    })
                    .collect();
                let body = serde_json::json!({
                    "users": users_json,
                    "total": total,
                    "page": page,
                    "perPage": per_page,
                })
                .to_string();
                respond(stream, "200 OK", "application/json", &body)
            }
            Err(e) => respond_auth_error(stream, e),
        });
    }

    if method == "POST" && rest.trim_end_matches('/') == "admins" {
        if !actor_is_super {
            return Some(respond(
                stream,
                "403 Forbidden",
                "application/json",
                &json_error("Hanya super admin yang dapat membuat akun admin."),
            ));
        }
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
            return Some(respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error("Format JSON tidak valid."),
            ));
        };
        let name = parsed.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let username = parsed
            .get("username")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let email = parsed.get("email").and_then(|v| v.as_str()).unwrap_or("");
        let password = parsed.get("password").and_then(|v| v.as_str());
        return Some(
            match ctx
                .db
                .super_admin_create_local_admin(&actor.sub, name, username, email, password, now)
            {
                Ok((u, temp_pw)) => {
                    let body = serde_json::json!({
                        "ok": true,
                        "user": {
                            "sub": u.sub,
                            "provider": u.provider,
                            "username": u.username,
                            "email": u.email,
                            "name": u.name,
                            "disabled": u.disabled,
                            "mustChangePassword": u.must_change_password,
                            "isAdmin": true,
                            "isSuperAdmin": false,
                        },
                        "tempPassword": temp_pw,
                    })
                    .to_string();
                    respond(stream, "201 Created", "application/json", &body)
                }
                Err(e) => respond_auth_error(stream, e),
            },
        );
    }

    if let Some(sub_rest) = rest.strip_prefix("users/") {
        let sub_rest = sub_rest.trim_end_matches('/');
        if let Some(target_sub) = sub_rest.strip_suffix("/reset-password") {
            if method != "POST" {
                return Some(respond(
                    stream,
                    "405 Method Not Allowed",
                    "application/json",
                    &json_error("method not allowed"),
                ));
            }
            if !crate::auth_db::is_valid_sub(target_sub) {
                return Some(respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("ID akun tidak valid."),
                ));
            }
            let target_opt = match ctx.db.find_user_by_sub(target_sub) {
                Ok(t) => t,
                Err(e) => return Some(respond_auth_error(stream, e)),
            };
            let Some(target_u) = target_opt else {
                return Some(respond(
                    stream,
                    "404 Not Found",
                    "application/json",
                    &json_error("Akun tidak ditemukan."),
                ));
            };
            if let Some(msg) =
                protected_admin_target_reason(&actor.sub, actor_is_super, &target_u, ctx)
            {
                return Some(respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    &json_error(msg),
                ));
            }
            let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
                return Some(respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("Format JSON tidak valid."),
                ));
            };
            let mode = parsed
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("temp_password");
            return Some(match mode {
                "temp_password" => {
                    let custom = parsed.get("tempPassword").and_then(|v| v.as_str());
                    match ctx
                        .db
                        .admin_reset_temp_password(&actor.sub, target_sub, custom, now)
                    {
                        Ok(temp_pw) => {
                            let body = serde_json::json!({
                                "ok": true,
                                "tempPassword": temp_pw,
                            })
                            .to_string();
                            respond(stream, "200 OK", "application/json", &body)
                        }
                        Err(e) => respond_auth_error(stream, e),
                    }
                }
                "send_email" => {
                    let Some(ref sender) = ctx.email_sender else {
                        return Some(respond(
                            stream,
                            "503 Service Unavailable",
                            "application/json",
                            &json_error("Layanan email belum dikonfigurasi di server."),
                        ));
                    };
                    match ctx.db.create_password_reset_code_for_sub(target_sub, now) {
                        Ok((target_user, code)) => {
                            if let Err(e) =
                                sender.send_reset_otp(&target_user.email, &target_user.name, &code)
                            {
                                eprintln!("[admin send_email] gagal kirim OTP: {e}");
                                return Some(respond(
                                    stream,
                                    "502 Bad Gateway",
                                    "application/json",
                                    &json_error("Gagal mengirim email kode reset."),
                                ));
                            }
                            let _ = ctx.db.record_audit(
                                &actor.sub,
                                target_sub,
                                "send_reset_email",
                                &target_user.email,
                                now,
                            );
                            respond(stream, "200 OK", "application/json", "{\"ok\":true}")
                        }
                        Err(e) => respond_auth_error(stream, e),
                    }
                }
                _ => respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("Mode reset tidak dikenal."),
                ),
            });
        }

        if let Some(target_sub) = sub_rest.strip_suffix("/revoke-session") {
            if method != "POST" {
                return Some(respond(
                    stream,
                    "405 Method Not Allowed",
                    "application/json",
                    &json_error("method not allowed"),
                ));
            }
            if !crate::auth_db::is_valid_sub(target_sub) {
                return Some(respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("ID akun tidak valid."),
                ));
            }
            let target_opt = match ctx.db.find_user_by_sub(target_sub) {
                Ok(t) => t,
                Err(e) => return Some(respond_auth_error(stream, e)),
            };
            let Some(target_u) = target_opt else {
                return Some(respond(
                    stream,
                    "404 Not Found",
                    "application/json",
                    &json_error("Akun tidak ditemukan."),
                ));
            };
            if let Some(msg) =
                protected_admin_target_reason(&actor.sub, actor_is_super, &target_u, ctx)
            {
                return Some(respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    &json_error(msg),
                ));
            }
            return Some(
                match ctx
                    .db
                    .admin_revoke_user_session(&actor.sub, target_sub, now)
                {
                    Ok(()) => respond(stream, "200 OK", "application/json", "{\"ok\":true}"),
                    Err(e) => respond_auth_error(stream, e),
                },
            );
        }

        if method == "PATCH" && !sub_rest.contains('/') {
            let target_sub = sub_rest;
            if !crate::auth_db::is_valid_sub(target_sub) {
                return Some(respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("ID akun tidak valid."),
                ));
            }
            let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&req.body) else {
                return Some(respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("Format JSON tidak valid."),
                ));
            };
            let new_email = parsed.get("email").and_then(|v| v.as_str());
            let disabled = parsed.get("disabled").and_then(|v| v.as_bool());
            let set_admin = parsed.get("isAdmin").and_then(|v| v.as_bool());
            let target_opt = match ctx.db.find_user_by_sub(target_sub) {
                Ok(t) => t,
                Err(e) => return Some(respond_auth_error(stream, e)),
            };
            let Some(target_u) = target_opt else {
                return Some(respond(
                    stream,
                    "404 Not Found",
                    "application/json",
                    &json_error("Akun tidak ditemukan."),
                ));
            };
            let target_is_super =
                is_effective_super_admin(&target_u, &ctx.super_admin_google_emails);
            if let Some(msg) =
                protected_admin_target_reason(&actor.sub, actor_is_super, &target_u, ctx)
            {
                return Some(respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    &json_error(msg),
                ));
            }
            if set_admin.is_some() {
                if !actor_is_super {
                    return Some(respond(
                        stream,
                        "403 Forbidden",
                        "application/json",
                        &json_error("Hanya super admin yang dapat mengubah peran admin."),
                    ));
                }
                if target_is_super {
                    return Some(respond(
                        stream,
                        "403 Forbidden",
                        "application/json",
                        &json_error("Status super admin hanya dapat diubah lewat CLI VPS."),
                    ));
                }
            }
            let mut latest = target_u;
            if new_email.is_some() || disabled.is_some() {
                latest = match ctx
                    .db
                    .admin_update_user(&actor.sub, target_sub, new_email, disabled, now)
                {
                    Ok(u) => u,
                    Err(e) => return Some(respond_auth_error(stream, e)),
                };
            }
            if let Some(is_adm) = set_admin {
                latest = match ctx
                    .db
                    .super_admin_set_admin_by_sub(&actor.sub, target_sub, is_adm, now)
                {
                    Ok(u) => u,
                    Err(e) => return Some(respond_auth_error(stream, e)),
                };
            }
            let u = latest;
            let body = serde_json::json!({
                "ok": true,
                "user": {
                    "sub": u.sub,
                    "provider": u.provider,
                    "username": u.username,
                    "email": u.email,
                    "name": u.name,
                    "disabled": u.disabled,
                    "mustChangePassword": u.must_change_password,
                    "isAdmin": is_effective_admin(&u, &ctx.admin_google_emails, &ctx.super_admin_google_emails),
                    "isSuperAdmin": is_effective_super_admin(&u, &ctx.super_admin_google_emails),
                }
            })
            .to_string();
            return Some(respond(stream, "200 OK", "application/json", &body));
        }
    }

    Some(respond(
        stream,
        "404 Not Found",
        "application/json",
        &json_error("not found"),
    ))
}
