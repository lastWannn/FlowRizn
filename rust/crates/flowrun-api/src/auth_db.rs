#![allow(dead_code)]
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection, Error as SqlError, ErrorCode, OptionalExtension};
use sha2::{Digest, Sha256};

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuthError {
    InvalidInput(String),
    Conflict(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    RateLimited(u64),
    Internal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserRecord {
    pub sub: String,
    pub provider: String,
    pub username: Option<String>,
    pub email: String,
    pub name: String,
    pub picture: String,
    pub must_change_password: bool,
    pub is_admin_flag: bool,
    pub disabled: bool,
    pub created_at: u64,
    pub last_login_at: u64,
}

pub(crate) struct AuthDb {
    conn: Mutex<Connection>,
}

const TEMP_PW_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";

const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS users (
    sub TEXT PRIMARY KEY,
    provider TEXT NOT NULL CHECK (provider IN ('local', 'google')),
    username TEXT,
    email TEXT NOT NULL,
    name TEXT NOT NULL,
    picture TEXT NOT NULL DEFAULT '',
    password_hash TEXT,
    must_change_password INTEGER NOT NULL DEFAULT 0,
    is_admin INTEGER NOT NULL DEFAULT 0,
    disabled INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    last_login_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_username
    ON users(username) WHERE username IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_local_email
    ON users(email) WHERE provider = 'local';

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    user_sub TEXT NOT NULL REFERENCES users(sub) ON DELETE CASCADE,
    device_label TEXT NOT NULL,
    ip_hint TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER,
    revoked_reason TEXT
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_sessions_one_active_per_user
    ON sessions(user_sub) WHERE revoked_at IS NULL;

CREATE TABLE IF NOT EXISTS pending_logins (
    token_hash TEXT PRIMARY KEY,
    user_sub TEXT NOT NULL REFERENCES users(sub) ON DELETE CASCADE,
    device_label TEXT NOT NULL,
    ip_hint TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS password_reset_codes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_sub TEXT NOT NULL REFERENCES users(sub) ON DELETE CASCADE,
    code_hash TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 5,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    used_at INTEGER
);

CREATE TABLE IF NOT EXISTS rate_limits (
    scope_key TEXT PRIMARY KEY,
    window_start INTEGER NOT NULL,
    count INTEGER NOT NULL,
    locked_until INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS admin_audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actor_sub TEXT NOT NULL,
    target_sub TEXT NOT NULL,
    action TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
";

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn is_valid_sub(sub: &str) -> bool {
    !sub.is_empty()
        && sub.len() <= 128
        && sub
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn is_valid_token(tok: &str) -> bool {
    tok.len() == 64 && tok.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn normalize_username(raw: &str) -> Result<String, AuthError> {
    let u = raw.trim().to_ascii_lowercase();
    if !(3..=32).contains(&u.len()) {
        return Err(AuthError::InvalidInput(
            "Username/NIM harus 3 sampai 32 karakter.".into(),
        ));
    }
    if !u
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(AuthError::InvalidInput(
            "Username/NIM hanya boleh berisi huruf kecil, angka, titik, garis bawah, atau tanda hubung.".into(),
        ));
    }
    Ok(u)
}

pub(crate) fn normalize_email(raw: &str) -> Result<String, AuthError> {
    let e = raw.trim().to_ascii_lowercase();
    if e.len() > 254 || e.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err(AuthError::InvalidInput("Format email tidak valid.".into()));
    }
    let Some((local, domain)) = e.split_once('@') else {
        return Err(AuthError::InvalidInput("Format email tidak valid.".into()));
    };
    if local.is_empty() || domain.contains('@') || !domain.contains('.') {
        return Err(AuthError::InvalidInput("Format email tidak valid.".into()));
    }
    if domain.split('.').any(|lbl| lbl.is_empty()) {
        return Err(AuthError::InvalidInput("Format email tidak valid.".into()));
    }
    Ok(e)
}

pub(crate) fn validate_name(raw: &str) -> Result<String, AuthError> {
    let n = raw.trim();
    let len = n.chars().count();
    if !(2..=80).contains(&len) {
        return Err(AuthError::InvalidInput(
            "Nama lengkap harus 2 sampai 80 karakter.".into(),
        ));
    }
    Ok(n.to_string())
}

pub(crate) fn validate_password(raw: &str) -> Result<(), AuthError> {
    let len = raw.chars().count();
    if !(8..=128).contains(&len) {
        return Err(AuthError::InvalidInput(
            "Password harus 8 sampai 128 karakter.".into(),
        ));
    }
    Ok(())
}

fn random_bytes_strict(buf: &mut [u8]) -> Result<(), AuthError> {
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| AuthError::Internal(format!("OS RNG tidak tersedia: {e}")))?;
    f.read_exact(buf)
        .map_err(|e| AuthError::Internal(format!("Gagal membaca OS RNG: {e}")))?;
    Ok(())
}

pub(crate) fn random_hex_strict(num_bytes: usize) -> Result<String, AuthError> {
    let mut bytes = vec![0u8; num_bytes];
    random_bytes_strict(&mut bytes)?;
    let mut out = String::with_capacity(num_bytes * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

#[allow(dead_code)]
pub(crate) fn random_digits_strict(len: usize) -> Result<String, AuthError> {
    let mut out = String::with_capacity(len);
    let mut buf = [0u8; 32];
    while out.len() < len {
        random_bytes_strict(&mut buf)?;
        for &b in &buf {
            if b < 250 {
                out.push((b'0' + (b % 10)) as char);
                if out.len() == len {
                    break;
                }
            }
        }
    }
    Ok(out)
}

#[allow(dead_code)]
pub(crate) fn random_temp_password_strict(len: usize) -> Result<String, AuthError> {
    let alpha_len = TEMP_PW_ALPHABET.len() as u8;
    let limit = (256u16 / u16::from(alpha_len)) * u16::from(alpha_len);
    let mut out = String::with_capacity(len);
    let mut buf = [0u8; 32];
    while out.len() < len {
        random_bytes_strict(&mut buf)?;
        for &b in &buf {
            if u16::from(b) < limit {
                out.push(TEMP_PW_ALPHABET[(b % alpha_len) as usize] as char);
                if out.len() == len {
                    break;
                }
            }
        }
    }
    Ok(out)
}

pub(crate) fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub(crate) fn hash_secret(secret: &str) -> Result<String, AuthError> {
    let mut salt_bytes = [0u8; 16];
    random_bytes_strict(&mut salt_bytes)?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| AuthError::Internal(format!("Gagal membuat salt: {e}")))?;
    Argon2::default()
        .hash_password(secret.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::Internal(format!("Gagal hashing secret: {e}")))
}

pub(crate) fn verify_secret(secret: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    Argon2::default()
        .verify_password(secret.as_bytes(), &parsed)
        .is_ok()
}

pub(crate) fn dummy_verify_secret(secret: &str) {
    static DUMMY_HASH: OnceLock<String> = OnceLock::new();
    let phc = DUMMY_HASH.get_or_init(|| {
        hash_secret("flowrizn-dummy-timing-guard").unwrap_or_else(|_| {
            "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
                .into()
        })
    });
    let _ = verify_secret(secret, phc);
}

pub(crate) fn is_effective_admin(user: &UserRecord, admin_google_emails: &[String]) -> bool {
    user.is_admin_flag
        || (user.provider == "google"
            && admin_google_emails
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&user.email)))
}

fn map_sql_err(e: SqlError) -> AuthError {
    if let SqlError::SqliteFailure(err, _) = &e {
        if err.code == ErrorCode::ConstraintViolation {
            return AuthError::Conflict("Data sudah terdaftar.".into());
        }
    }
    AuthError::Internal(format!("Database error: {e}"))
}

fn row_to_user(row: &rusqlite::Row<'_>) -> rusqlite::Result<UserRecord> {
    let created_i: i64 = row.get(9)?;
    let last_login_i: i64 = row.get(10)?;
    Ok(UserRecord {
        sub: row.get(0)?,
        provider: row.get(1)?,
        username: row.get(2)?,
        email: row.get(3)?,
        name: row.get(4)?,
        picture: row.get(5)?,
        must_change_password: row.get::<_, i64>(6)? != 0,
        is_admin_flag: row.get::<_, i64>(7)? != 0,
        disabled: row.get::<_, i64>(8)? != 0,
        created_at: created_i.max(0) as u64,
        last_login_at: last_login_i.max(0) as u64,
    })
}

const USER_SELECT_COLS: &str =
    "sub, provider, username, email, name, picture, must_change_password, is_admin, disabled, created_at, last_login_at";

impl AuthDb {
    pub(crate) fn open(data_root: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(data_root).map_err(|e| format!("gagal membuat data_root: {e}"))?;
        let db_path = data_root.join("auth.db");
        let conn = Connection::open(&db_path).map_err(|e| format!("gagal membuka auth.db: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o600));
        }
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
        )
        .map_err(|e| format!("gagal set PRAGMA auth.db: {e}"))?;
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| format!("gagal inisialisasi skema auth.db: {e}"))?;
        conn.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', '1')",
            [],
        )
        .map_err(|e| format!("gagal menulis meta schema_version: {e}"))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn migrate_legacy_json(&self, data_root: &Path) -> Result<usize, String> {
        let now = now_unix();
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "lock auth.db rusak".to_string())?;
        let already: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'json_migrated_at'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("gagal membaca meta: {e}"))?;
        if already.is_some() {
            return Ok(0);
        }

        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| format!("gagal mulai transaksi migrasi: {e}"))?;

        let mut imported = 0usize;

        let users_dir = data_root.join("users");
        if let Ok(entries) = std::fs::read_dir(&users_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
                    continue;
                };
                let Some(sub) = v
                    .get("sub")
                    .and_then(|x| x.as_str())
                    .filter(|s| is_valid_sub(s))
                else {
                    continue;
                };
                let email = v
                    .get("email")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                if email.is_empty() {
                    continue;
                }
                let name = v
                    .get("name")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&email);
                let picture = v.get("picture").and_then(|x| x.as_str()).unwrap_or("");
                let created_at = v.get("createdAt").and_then(|x| x.as_u64()).unwrap_or(now) as i64;
                let last_login_at = v
                    .get("lastLoginAt")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(created_at as u64) as i64;
                let changed = tx
                    .execute(
                        "INSERT OR IGNORE INTO users
                         (sub, provider, username, email, name, picture, password_hash, must_change_password, is_admin, disabled, created_at, last_login_at)
                         VALUES (?1, 'google', NULL, ?2, ?3, ?4, NULL, 0, 0, 0, ?5, ?6)",
                        params![sub, email, name, picture, created_at, last_login_at],
                    )
                    .map_err(|e| format!("gagal migrasi user {sub}: {e}"))?;
                imported += changed;
            }
        }

        let mut newest_by_sub: std::collections::BTreeMap<
            String,
            (u64, String, String, String, String, u64),
        > = std::collections::BTreeMap::new();
        let sess_dir = data_root.join("sessions");
        if let Ok(entries) = std::fs::read_dir(&sess_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
                    continue;
                };
                let Some(tok) = v
                    .get("token")
                    .and_then(|x| x.as_str())
                    .filter(|t| is_valid_token(t))
                else {
                    continue;
                };
                let expires_at = v.get("expiresAt").and_then(|x| x.as_u64()).unwrap_or(0);
                if expires_at <= now {
                    continue;
                }
                let Some(sub) = v
                    .get("sub")
                    .and_then(|x| x.as_str())
                    .filter(|s| is_valid_sub(s))
                else {
                    continue;
                };
                let email = v
                    .get("email")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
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
                let created_at = v.get("createdAt").and_then(|x| x.as_u64()).unwrap_or(now);
                let replace = newest_by_sub
                    .get(sub)
                    .is_none_or(|prev| created_at >= prev.0);
                if replace {
                    newest_by_sub.insert(
                        sub.to_string(),
                        (
                            created_at,
                            tok.to_string(),
                            email,
                            name,
                            picture,
                            expires_at,
                        ),
                    );
                }
            }
        }

        for (sub, (created_at, tok, email, name, picture, expires_at)) in newest_by_sub {
            if !email.is_empty() {
                let _ = tx.execute(
                    "INSERT OR IGNORE INTO users
                     (sub, provider, username, email, name, picture, password_hash, must_change_password, is_admin, disabled, created_at, last_login_at)
                     VALUES (?1, 'google', NULL, ?2, ?3, ?4, NULL, 0, 0, 0, ?5, ?5)",
                    params![sub, email, name, picture, created_at as i64],
                );
            }
            let user_exists: bool = tx
                .query_row("SELECT 1 FROM users WHERE sub = ?1", params![sub], |_| {
                    Ok(())
                })
                .optional()
                .map_err(|e| format!("gagal cek user {sub}: {e}"))?
                .is_some();
            if !user_exists {
                continue;
            }
            let token_hash = sha256_hex(&tok);
            let _ = tx.execute(
                "INSERT OR IGNORE INTO sessions
                 (token_hash, user_sub, device_label, ip_hint, created_at, last_seen_at, expires_at, revoked_at, revoked_reason)
                 VALUES (?1, ?2, 'Sesi lama', '', ?3, ?3, ?4, NULL, NULL)",
                params![token_hash, sub, created_at as i64, expires_at as i64],
            );
        }

        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('json_migrated_at', ?1)",
            params![now.to_string()],
        )
        .map_err(|e| format!("gagal menyimpan marker migrasi: {e}"))?;
        tx.commit()
            .map_err(|e| format!("gagal commit migrasi: {e}"))?;
        Ok(imported)
    }

    pub(crate) fn register_local_user(
        &self,
        name: &str,
        username: &str,
        email: &str,
        password: &str,
        now: u64,
    ) -> Result<UserRecord, AuthError> {
        let name = validate_name(name)?;
        let username = normalize_username(username)?;
        let email = normalize_email(email)?;
        validate_password(password)?;
        let sub = format!("local_{}", random_hex_strict(8)?);
        let password_hash = hash_secret(password)?;

        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let exists_username: bool = conn
            .query_row(
                "SELECT 1 FROM users WHERE username = ?1",
                params![username],
                |_| Ok(()),
            )
            .optional()
            .map_err(map_sql_err)?
            .is_some();
        if exists_username {
            return Err(AuthError::Conflict("Username/NIM sudah terdaftar.".into()));
        }
        let exists_email: bool = conn
            .query_row(
                "SELECT 1 FROM users WHERE provider = 'local' AND email = ?1",
                params![email],
                |_| Ok(()),
            )
            .optional()
            .map_err(map_sql_err)?
            .is_some();
        if exists_email {
            return Err(AuthError::Conflict("Email sudah terdaftar.".into()));
        }

        conn.execute(
            "INSERT INTO users
             (sub, provider, username, email, name, picture, password_hash, must_change_password, is_admin, disabled, created_at, last_login_at)
             VALUES (?1, 'local', ?2, ?3, ?4, '', ?5, 0, 0, 0, ?6, ?6)",
            params![sub, username, email, name, password_hash, now as i64],
        )
        .map_err(map_sql_err)?;

        Ok(UserRecord {
            sub,
            provider: "local".into(),
            username: Some(username),
            email,
            name,
            picture: String::new(),
            must_change_password: false,
            is_admin_flag: false,
            disabled: false,
            created_at: now,
            last_login_at: now,
        })
    }

    pub(crate) fn authenticate_local_user(
        &self,
        identifier: &str,
        password: &str,
    ) -> Result<UserRecord, AuthError> {
        let id_norm = identifier.trim().to_ascii_lowercase();
        if id_norm.is_empty() || password.is_empty() {
            dummy_verify_secret(password);
            return Err(AuthError::Unauthorized(
                "Username/email atau password salah.".into(),
            ));
        }

        let found: Option<(UserRecord, Option<String>)> = {
            let conn = self
                .conn
                .lock()
                .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
            let sql = format!(
                "SELECT {USER_SELECT_COLS}, password_hash FROM users
                 WHERE provider = 'local' AND (username = ?1 OR email = ?1)
                 LIMIT 1"
            );
            conn.query_row(&sql, params![id_norm], |row| {
                let u = row_to_user(row)?;
                let ph: Option<String> = row.get(11)?;
                Ok((u, ph))
            })
            .optional()
            .map_err(map_sql_err)?
        };

        let Some((user, Some(phc))) = found else {
            dummy_verify_secret(password);
            return Err(AuthError::Unauthorized(
                "Username/email atau password salah.".into(),
            ));
        };
        if !verify_secret(password, &phc) {
            return Err(AuthError::Unauthorized(
                "Username/email atau password salah.".into(),
            ));
        }
        if user.disabled {
            return Err(AuthError::Forbidden(
                "Akun Anda sedang dinonaktifkan. Hubungi admin atau dosen.".into(),
            ));
        }
        Ok(user)
    }

    pub(crate) fn upsert_google_user(
        &self,
        sub: &str,
        email: &str,
        name: &str,
        picture: &str,
        now: u64,
    ) -> Result<UserRecord, AuthError> {
        if !is_valid_sub(sub) {
            return Err(AuthError::InvalidInput("ID pengguna tidak valid.".into()));
        }
        let email = email.trim().to_ascii_lowercase();
        if email.is_empty() {
            return Err(AuthError::InvalidInput("Email tidak valid.".into()));
        }
        let name = if name.trim().is_empty() {
            email.as_str()
        } else {
            name.trim()
        };

        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let existing_provider: Option<String> = conn
            .query_row(
                "SELECT provider FROM users WHERE sub = ?1",
                params![sub],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql_err)?;
        if let Some(p) = existing_provider {
            if p != "google" {
                return Err(AuthError::Conflict("Konflik identitas akun.".into()));
            }
            conn.execute(
                "UPDATE users SET email = ?2, name = ?3, picture = ?4, last_login_at = ?5 WHERE sub = ?1",
                params![sub, email, name, picture, now as i64],
            )
            .map_err(map_sql_err)?;
        } else {
            conn.execute(
                "INSERT INTO users
                 (sub, provider, username, email, name, picture, password_hash, must_change_password, is_admin, disabled, created_at, last_login_at)
                 VALUES (?1, 'google', NULL, ?2, ?3, ?4, NULL, 0, 0, 0, ?5, ?5)",
                params![sub, email, name, picture, now as i64],
            )
            .map_err(map_sql_err)?;
        }

        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        conn.query_row(&sql, params![sub], row_to_user)
            .map_err(map_sql_err)
    }

    pub(crate) fn find_user_by_sub(&self, sub: &str) -> Result<Option<UserRecord>, AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        conn.query_row(&sql, params![sub], row_to_user)
            .optional()
            .map_err(map_sql_err)
    }

    #[allow(dead_code)]
    pub(crate) fn find_user_by_identifier(
        &self,
        identifier: &str,
    ) -> Result<Option<UserRecord>, AuthError> {
        let id_norm = identifier.trim().to_ascii_lowercase();
        if id_norm.is_empty() {
            return Ok(None);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let sql = format!(
            "SELECT {USER_SELECT_COLS} FROM users
             WHERE username = ?1 OR email = ?1
             ORDER BY (provider = 'local') DESC, last_login_at DESC
             LIMIT 1"
        );
        conn.query_row(&sql, params![id_norm], row_to_user)
            .optional()
            .map_err(map_sql_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(label: &str) -> PathBuf {
        let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "flowrun_auth_db_test_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn register_login_and_uniqueness_rules() {
        let dir = temp_dir("reg_login");
        let db = AuthDb::open(&dir).expect("open db");
        let user = db
            .register_local_user(
                "Budi Santoso",
                "2301001",
                "Budi@Kampus.ac.id",
                "rahasia123",
                1_700_000_000,
            )
            .expect("register");
        assert!(user.sub.starts_with("local_"));
        assert!(is_valid_sub(&user.sub));
        assert_eq!(user.provider, "local");
        assert_eq!(user.username.as_deref(), Some("2301001"));
        assert_eq!(user.email, "budi@kampus.ac.id");

        let by_user = db
            .authenticate_local_user("2301001", "rahasia123")
            .expect("login by username");
        assert_eq!(by_user.sub, user.sub);

        let by_email = db
            .authenticate_local_user("BUDI@kampus.ac.id", "rahasia123")
            .expect("login by email");
        assert_eq!(by_email.sub, user.sub);

        let bad_pw = db.authenticate_local_user("2301001", "salah1234");
        assert!(matches!(bad_pw, Err(AuthError::Unauthorized(_))));

        let dup_u = db.register_local_user(
            "Lain",
            "2301001",
            "lain@kampus.ac.id",
            "rahasia123",
            1_700_000_001,
        );
        assert!(matches!(dup_u, Err(AuthError::Conflict(_))));

        let dup_e = db.register_local_user(
            "Lain",
            "2301002",
            "budi@kampus.ac.id",
            "rahasia123",
            1_700_000_002,
        );
        assert!(matches!(dup_e, Err(AuthError::Conflict(_))));

        let google = db
            .upsert_google_user(
                "102294",
                "budi@kampus.ac.id",
                "Budi Google",
                "https://example.com/a.png",
                1_700_000_003,
            )
            .expect("google same email ok");
        assert_eq!(google.provider, "google");
        assert_eq!(google.sub, "102294");

        let found = db
            .find_user_by_identifier("budi@kampus.ac.id")
            .expect("find")
            .expect("exists");
        assert_eq!(found.sub, user.sub);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unverified_local_user_cannot_inherit_env_admin() {
        let dir = temp_dir("admin_takeover");
        let db = AuthDb::open(&dir).expect("open db");
        let local = db
            .register_local_user(
                "Mahasiswa",
                "mhs1",
                "dosen@kampus.ac.id",
                "password123",
                1_700_000_000,
            )
            .expect("register local");
        let admins = vec!["dosen@kampus.ac.id".to_string()];
        assert!(!is_effective_admin(&local, &admins));

        let google = db
            .upsert_google_user(
                "999001",
                "dosen@kampus.ac.id",
                "Dosen Asli",
                "",
                1_700_000_001,
            )
            .expect("upsert google");
        assert!(is_effective_admin(&google, &admins));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_legacy_json_imports_google_users_and_sessions_idempotently() {
        let dir = temp_dir("legacy_mig");
        let users_dir = dir.join("users");
        let sess_dir = dir.join("sessions");
        std::fs::create_dir_all(&users_dir).unwrap();
        std::fs::create_dir_all(&sess_dir).unwrap();

        let user_file = users_dir.join("102294.json");
        std::fs::write(
            &user_file,
            serde_json::json!({
                "sub": "102294",
                "email": "lama@gmail.com",
                "name": "Pengguna Lama",
                "picture": "https://example.com/old.png",
                "createdAt": 1_690_000_000u64,
                "lastLoginAt": 1_699_000_000u64
            })
            .to_string(),
        )
        .unwrap();

        let tok = "a".repeat(64);
        let sess_file = sess_dir.join(format!("{tok}.json"));
        let future_exp = now_unix() + 3600;
        std::fs::write(
            &sess_file,
            serde_json::json!({
                "token": tok,
                "sub": "102294",
                "email": "lama@gmail.com",
                "name": "Pengguna Lama",
                "picture": "https://example.com/old.png",
                "createdAt": 1_699_000_000u64,
                "expiresAt": future_exp
            })
            .to_string(),
        )
        .unwrap();

        let db = AuthDb::open(&dir).expect("open db");
        let first = db.migrate_legacy_json(&dir).expect("migrate first");
        assert!(first >= 1);
        let imported = db
            .find_user_by_sub("102294")
            .expect("find")
            .expect("exists");
        assert_eq!(imported.provider, "google");
        assert_eq!(imported.email, "lama@gmail.com");
        assert!(user_file.exists(), "legacy user file must remain");
        assert!(sess_file.exists(), "legacy session file must remain");

        let hash_exists: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE token_hash = ?1 AND revoked_at IS NULL",
                params![sha256_hex(&tok)],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hash_exists, 1);

        let second = db.migrate_legacy_json(&dir).expect("migrate second");
        assert_eq!(second, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
