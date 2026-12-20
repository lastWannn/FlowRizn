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
    pub is_super_admin_flag: bool,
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
    is_super_admin INTEGER NOT NULL DEFAULT 0,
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

pub(crate) fn is_effective_super_admin(
    user: &UserRecord,
    super_admin_google_emails: &[String],
) -> bool {
    user.is_super_admin_flag
        || (user.provider == "google"
            && super_admin_google_emails
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&user.email)))
}

pub(crate) fn is_effective_admin(
    user: &UserRecord,
    admin_google_emails: &[String],
    super_admin_google_emails: &[String],
) -> bool {
    user.is_admin_flag
        || is_effective_super_admin(user, super_admin_google_emails)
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
        is_super_admin_flag: row.get::<_, i64>(11)? != 0,
        disabled: row.get::<_, i64>(8)? != 0,
        created_at: created_i.max(0) as u64,
        last_login_at: last_login_i.max(0) as u64,
    })
}

const USER_SELECT_COLS: &str =
    "sub, provider, username, email, name, picture, must_change_password, is_admin, disabled, created_at, last_login_at, is_super_admin";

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
        let has_super_col: bool = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(users)")
                .map_err(|e| format!("gagal cek kolom users: {e}"))?;
            let cols = stmt
                .query_map([], |r| r.get::<_, String>(1))
                .map_err(|e| format!("gagal baca kolom users: {e}"))?;
            let found = cols.flatten().any(|name| name == "is_super_admin");
            drop(stmt);
            found
        };
        if !has_super_col {
            conn.execute_batch(
                "ALTER TABLE users ADD COLUMN is_super_admin INTEGER NOT NULL DEFAULT 0;",
            )
            .map_err(|e| format!("gagal migrasi kolom is_super_admin: {e}"))?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', '2')",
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
            is_super_admin_flag: false,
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
                let ph: Option<String> = row.get(12)?;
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

    pub(crate) fn find_users_by_identifier_exact(
        &self,
        identifier: &str,
    ) -> Result<Vec<UserRecord>, AuthError> {
        let id_raw = identifier.trim();
        let id_norm = id_raw.to_ascii_lowercase();
        if id_norm.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let sql = format!(
            "SELECT {USER_SELECT_COLS} FROM users
             WHERE sub = ?1 OR username = ?2 OR email = ?2
             ORDER BY created_at ASC"
        );
        let mut stmt = conn.prepare(&sql).map_err(map_sql_err)?;
        let rows = stmt
            .query_map(params![id_raw, id_norm], row_to_user)
            .map_err(map_sql_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sql_err)?);
        }
        Ok(out)
    }

    pub(crate) fn resolve_unique_user(&self, identifier: &str) -> Result<UserRecord, AuthError> {
        let matches = self.find_users_by_identifier_exact(identifier)?;
        match matches.len() {
            0 => Err(AuthError::NotFound("Akun tidak ditemukan.".into())),
            1 => Ok(matches.into_iter().next().unwrap()),
            _ => {
                let list: Vec<String> = matches
                    .iter()
                    .map(|u| {
                        let ulabel = u.username.as_deref().unwrap_or("-");
                        format!(
                            "{} (provider={}, username={ulabel}, email={})",
                            u.sub, u.provider, u.email
                        )
                    })
                    .collect();
                Err(AuthError::Conflict(format!(
                    "Identifier cocok dengan lebih dari satu akun. Gunakan sub secara tepat:\n{}",
                    list.join("\n")
                )))
            }
        }
    }
}

pub(crate) const SESSION_TTL_SECS: u64 = 30 * 24 * 3600;
pub(crate) const PENDING_LOGIN_TTL_SECS: u64 = 120;
const LAST_SEEN_THROTTLE_SECS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveSessionInfo {
    pub device_label: String,
    pub last_seen_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LoginOutcome {
    Authenticated {
        session_token: String,
        user: UserRecord,
    },
    NeedsConfirmation {
        pending_token: String,
        active_session: ActiveSessionInfo,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionLookup {
    Active(UserRecord),
    Revoked { reason: String },
    None,
}

#[derive(Debug, Clone)]
pub(crate) struct RateLimitConfig {
    pub trusted_ips: Vec<String>,
    pub reg_per_ip_hour: u32,
    pub login_fail_per_ip_15m: u32,
    pub reset_per_ip_hour: u32,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            trusted_ips: Vec::new(),
            reg_per_ip_hour: 60,
            login_fail_per_ip_15m: 40,
            reset_per_ip_hour: 30,
        }
    }
}

impl RateLimitConfig {
    pub(crate) fn from_env() -> Self {
        let trusted_ips = std::env::var("FLOWRUN_TRUSTED_IPS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let parse_u32 = |name: &str, default: u32| {
            std::env::var(name)
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .filter(|&v| v > 0)
                .unwrap_or(default)
        };
        Self {
            trusted_ips,
            reg_per_ip_hour: parse_u32("FLOWRUN_RL_REG_PER_IP_HOUR", 60),
            login_fail_per_ip_15m: parse_u32("FLOWRUN_RL_LOGIN_FAIL_PER_IP_15M", 40),
            reset_per_ip_hour: parse_u32("FLOWRUN_RL_RESET_PER_IP_HOUR", 30),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RateLimitBucket {
    RegisterIp,
    LoginFailIp,
    LoginFailAccount,
    ResetIp,
    ResetAccount,
}

impl RateLimitBucket {
    fn scope_key(self, key: &str) -> String {
        let prefix = match self {
            Self::RegisterIp => "reg_ip",
            Self::LoginFailIp => "login_fail_ip",
            Self::LoginFailAccount => "login_fail_acct",
            Self::ResetIp => "reset_ip",
            Self::ResetAccount => "reset_acct",
        };
        format!("{prefix}:{}", key.trim().to_ascii_lowercase())
    }

    fn policy(self, cfg: &RateLimitConfig) -> (u64, u32, u64, bool) {
        match self {
            Self::RegisterIp => (3600, cfg.reg_per_ip_hour, 3600, true),
            Self::LoginFailIp => (900, cfg.login_fail_per_ip_15m, 900, true),
            Self::LoginFailAccount => (900, 5, 900, false),
            Self::ResetIp => (3600, cfg.reset_per_ip_hour, 3600, true),
            Self::ResetAccount => (900, 3, 900, false),
        }
    }
}

fn is_ip_trusted(key: &str, cfg: &RateLimitConfig) -> bool {
    let k = key.trim();
    !k.is_empty() && cfg.trusted_ips.iter().any(|ip| ip == k)
}

impl AuthDb {
    pub(crate) fn begin_login_session(
        &self,
        user: &UserRecord,
        current_cookie_token: Option<&str>,
        device_label: &str,
        ip_hint: &str,
        now: u64,
    ) -> Result<LoginOutcome, AuthError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;

        tx.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'expired'
             WHERE user_sub = ?2 AND revoked_at IS NULL AND expires_at <= ?1",
            params![now as i64, user.sub],
        )
        .map_err(map_sql_err)?;

        let active: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT token_hash, device_label, last_seen_at FROM sessions
                 WHERE user_sub = ?1 AND revoked_at IS NULL
                 LIMIT 1",
                params![user.sub],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(map_sql_err)?;

        if let Some((active_hash, active_device, active_last_seen)) = active {
            let same_device = current_cookie_token
                .filter(|t| is_valid_token(t))
                .map(sha256_hex)
                .as_deref()
                == Some(active_hash.as_str());
            if same_device {
                tx.execute(
                    "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'rotated'
                     WHERE token_hash = ?2 AND revoked_at IS NULL",
                    params![now as i64, active_hash],
                )
                .map_err(map_sql_err)?;
            } else {
                tx.execute(
                    "DELETE FROM pending_logins WHERE expires_at <= ?1",
                    params![now as i64],
                )
                .map_err(map_sql_err)?;
                let pending_token = random_hex_strict(32)?;
                let pending_hash = sha256_hex(&pending_token);
                tx.execute(
                    "INSERT INTO pending_logins
                     (token_hash, user_sub, device_label, ip_hint, created_at, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        pending_hash,
                        user.sub,
                        device_label,
                        ip_hint,
                        now as i64,
                        (now + PENDING_LOGIN_TTL_SECS) as i64
                    ],
                )
                .map_err(map_sql_err)?;
                tx.commit().map_err(map_sql_err)?;
                return Ok(LoginOutcome::NeedsConfirmation {
                    pending_token,
                    active_session: ActiveSessionInfo {
                        device_label: active_device,
                        last_seen_at: active_last_seen.max(0) as u64,
                    },
                });
            }
        }

        let session_token = random_hex_strict(32)?;
        let token_hash = sha256_hex(&session_token);
        tx.execute(
            "INSERT INTO sessions
             (token_hash, user_sub, device_label, ip_hint, created_at, last_seen_at, expires_at, revoked_at, revoked_reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, NULL, NULL)",
            params![
                token_hash,
                user.sub,
                device_label,
                ip_hint,
                now as i64,
                (now + SESSION_TTL_SECS) as i64
            ],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE users SET last_login_at = ?1 WHERE sub = ?2",
            params![now as i64, user.sub],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;

        let mut updated = user.clone();
        updated.last_login_at = now;
        Ok(LoginOutcome::Authenticated {
            session_token,
            user: updated,
        })
    }

    pub(crate) fn inspect_pending_login(
        &self,
        pending_token: &str,
        now: u64,
    ) -> Result<Option<ActiveSessionInfo>, AuthError> {
        if !is_valid_token(pending_token) {
            return Ok(None);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let pending_hash = sha256_hex(pending_token);
        let pending: Option<(String, i64)> = conn
            .query_row(
                "SELECT user_sub, expires_at FROM pending_logins WHERE token_hash = ?1",
                params![pending_hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(map_sql_err)?;
        let Some((user_sub, expires_at)) = pending else {
            return Ok(None);
        };
        if expires_at.max(0) as u64 <= now {
            let _ = conn.execute(
                "DELETE FROM pending_logins WHERE token_hash = ?1",
                params![pending_hash],
            );
            return Ok(None);
        }
        let active: Option<ActiveSessionInfo> = conn
            .query_row(
                "SELECT device_label, last_seen_at FROM sessions
                 WHERE user_sub = ?1 AND revoked_at IS NULL AND expires_at > ?2
                 LIMIT 1",
                params![user_sub, now as i64],
                |r| {
                    Ok(ActiveSessionInfo {
                        device_label: r.get(0)?,
                        last_seen_at: r.get::<_, i64>(1)?.max(0) as u64,
                    })
                },
            )
            .optional()
            .map_err(map_sql_err)?;
        Ok(active)
    }

    pub(crate) fn confirm_pending_login(
        &self,
        pending_token: &str,
        now: u64,
    ) -> Result<(String, UserRecord), AuthError> {
        if !is_valid_token(pending_token) {
            return Err(AuthError::Unauthorized(
                "Konfirmasi login tidak valid.".into(),
            ));
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;

        let pending_hash = sha256_hex(pending_token);
        let row: Option<(String, String, String, i64)> = tx
            .query_row(
                "SELECT user_sub, device_label, ip_hint, expires_at FROM pending_logins WHERE token_hash = ?1",
                params![pending_hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(map_sql_err)?;
        let Some((user_sub, device_label, ip_hint, expires_at)) = row else {
            return Err(AuthError::Unauthorized(
                "Konfirmasi login tidak ditemukan atau sudah dipakai.".into(),
            ));
        };
        tx.execute(
            "DELETE FROM pending_logins WHERE token_hash = ?1",
            params![pending_hash],
        )
        .map_err(map_sql_err)?;
        if expires_at.max(0) as u64 <= now {
            tx.commit().map_err(map_sql_err)?;
            return Err(AuthError::Unauthorized(
                "Konfirmasi login sudah kedaluwarsa. Silakan masuk ulang.".into(),
            ));
        }

        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        let Some(mut user) = tx
            .query_row(&sql, params![user_sub], row_to_user)
            .optional()
            .map_err(map_sql_err)?
        else {
            tx.commit().map_err(map_sql_err)?;
            return Err(AuthError::Unauthorized("Akun tidak ditemukan.".into()));
        };
        if user.disabled {
            tx.commit().map_err(map_sql_err)?;
            return Err(AuthError::Forbidden(
                "Akun Anda sedang dinonaktifkan. Hubungi admin atau dosen.".into(),
            ));
        }

        tx.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'replaced_by_other_device'
             WHERE user_sub = ?2 AND revoked_at IS NULL",
            params![now as i64, user_sub],
        )
        .map_err(map_sql_err)?;

        let session_token = random_hex_strict(32)?;
        let token_hash = sha256_hex(&session_token);
        tx.execute(
            "INSERT INTO sessions
             (token_hash, user_sub, device_label, ip_hint, created_at, last_seen_at, expires_at, revoked_at, revoked_reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, NULL, NULL)",
            params![
                token_hash,
                user_sub,
                device_label,
                ip_hint,
                now as i64,
                (now + SESSION_TTL_SECS) as i64
            ],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE users SET last_login_at = ?1 WHERE sub = ?2",
            params![now as i64, user_sub],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;

        user.last_login_at = now;
        Ok((session_token, user))
    }

    pub(crate) fn cancel_pending_login(&self, pending_token: &str) -> Result<(), AuthError> {
        if !is_valid_token(pending_token) {
            return Ok(());
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "DELETE FROM pending_logins WHERE token_hash = ?1",
            params![sha256_hex(pending_token)],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    pub(crate) fn load_session(
        &self,
        raw_token: &str,
        now: u64,
    ) -> Result<SessionLookup, AuthError> {
        if !is_valid_token(raw_token) {
            return Ok(SessionLookup::None);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let token_hash = sha256_hex(raw_token);
        let sql = "SELECT u.sub, u.provider, u.username, u.email, u.name, u.picture,
                          u.must_change_password, u.is_admin, u.disabled, u.created_at, u.last_login_at, u.is_super_admin,
                          s.last_seen_at, s.expires_at, s.revoked_at, s.revoked_reason
                   FROM sessions s
                   JOIN users u ON u.sub = s.user_sub
                   WHERE s.token_hash = ?1
                   LIMIT 1";
        struct LoadedSessionRow {
            user: UserRecord,
            last_seen_i: i64,
            expires_i: i64,
            revoked_at: Option<i64>,
            revoked_reason: Option<String>,
        }
        let row: Option<LoadedSessionRow> = conn
            .query_row(sql, params![token_hash], |r| {
                Ok(LoadedSessionRow {
                    user: row_to_user(r)?,
                    last_seen_i: r.get(12)?,
                    expires_i: r.get(13)?,
                    revoked_at: r.get(14)?,
                    revoked_reason: r.get(15)?,
                })
            })
            .optional()
            .map_err(map_sql_err)?;
        let Some(LoadedSessionRow {
            user,
            last_seen_i,
            expires_i,
            revoked_at,
            revoked_reason,
        }) = row
        else {
            return Ok(SessionLookup::None);
        };
        if revoked_at.is_some() {
            return Ok(SessionLookup::Revoked {
                reason: revoked_reason.unwrap_or_else(|| "revoked".into()),
            });
        }
        if user.disabled {
            return Ok(SessionLookup::Revoked {
                reason: "account_disabled".into(),
            });
        }
        if expires_i.max(0) as u64 <= now {
            return Ok(SessionLookup::None);
        }
        let last_seen = last_seen_i.max(0) as u64;
        if now >= last_seen.saturating_add(LAST_SEEN_THROTTLE_SECS) {
            let _ = conn.execute(
                "UPDATE sessions SET last_seen_at = ?1 WHERE token_hash = ?2",
                params![now as i64, token_hash],
            );
        }
        Ok(SessionLookup::Active(user))
    }

    pub(crate) fn revoke_session_by_token(
        &self,
        raw_token: &str,
        reason: &str,
        now: u64,
    ) -> Result<(), AuthError> {
        if !is_valid_token(raw_token) {
            return Ok(());
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = ?2
             WHERE token_hash = ?3 AND revoked_at IS NULL",
            params![now as i64, reason, sha256_hex(raw_token)],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    #[allow(dead_code)]
    pub(crate) fn revoke_all_user_sessions(
        &self,
        user_sub: &str,
        reason: &str,
        now: u64,
    ) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = ?2
             WHERE user_sub = ?3 AND revoked_at IS NULL",
            params![now as i64, reason, user_sub],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    pub(crate) fn check_rate_limit(
        &self,
        bucket: RateLimitBucket,
        key: &str,
        cfg: &RateLimitConfig,
        now: u64,
    ) -> Result<(), AuthError> {
        let (window, max_count, _lock_secs, ip_scoped) = bucket.policy(cfg);
        if ip_scoped && is_ip_trusted(key, cfg) {
            return Ok(());
        }
        let scope_key = bucket.scope_key(key);
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let row: Option<(i64, i64, i64)> = conn
            .query_row(
                "SELECT window_start, count, locked_until FROM rate_limits WHERE scope_key = ?1",
                params![scope_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(map_sql_err)?;
        let Some((window_start_i, count_i, locked_until_i)) = row else {
            return Ok(());
        };
        let locked_until = locked_until_i.max(0) as u64;
        if locked_until > now {
            return Err(AuthError::RateLimited(locked_until - now));
        }
        let window_start = window_start_i.max(0) as u64;
        if now < window_start.saturating_add(window) && count_i.max(0) as u32 >= max_count {
            return Err(AuthError::RateLimited(
                window_start.saturating_add(window).saturating_sub(now),
            ));
        }
        Ok(())
    }

    pub(crate) fn record_rate_limit_hit(
        &self,
        bucket: RateLimitBucket,
        key: &str,
        cfg: &RateLimitConfig,
        now: u64,
    ) -> Result<(), AuthError> {
        let (window, max_count, lock_secs, ip_scoped) = bucket.policy(cfg);
        if ip_scoped && is_ip_trusted(key, cfg) {
            return Ok(());
        }
        let scope_key = bucket.scope_key(key);
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let row: Option<(i64, i64, i64)> = tx
            .query_row(
                "SELECT window_start, count, locked_until FROM rate_limits WHERE scope_key = ?1",
                params![scope_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(map_sql_err)?;
        let (new_ws, new_count, new_lock) = match row {
            Some((ws_i, cnt_i, lock_i)) => {
                let ws = ws_i.max(0) as u64;
                let prev_lock = lock_i.max(0) as u64;
                if now >= ws.saturating_add(window) && prev_lock <= now {
                    let lock = if max_count <= 1 { now + lock_secs } else { 0 };
                    (now, 1u32, lock)
                } else {
                    let c = (cnt_i.max(0) as u32).saturating_add(1);
                    let lock = if c >= max_count {
                        (now + lock_secs).max(prev_lock)
                    } else {
                        prev_lock
                    };
                    (ws, c, lock)
                }
            }
            None => {
                let lock = if max_count <= 1 { now + lock_secs } else { 0 };
                (now, 1u32, lock)
            }
        };
        tx.execute(
            "INSERT INTO rate_limits (scope_key, window_start, count, locked_until)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(scope_key) DO UPDATE SET
                 window_start = excluded.window_start,
                 count = excluded.count,
                 locked_until = excluded.locked_until",
            params![
                scope_key,
                new_ws as i64,
                i64::from(new_count),
                new_lock as i64
            ],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub(crate) fn clear_rate_limit(
        &self,
        bucket: RateLimitBucket,
        key: &str,
    ) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "DELETE FROM rate_limits WHERE scope_key = ?1",
            params![bucket.scope_key(key)],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }

    pub(crate) fn cleanup_expired(&self, now: u64) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "DELETE FROM pending_logins WHERE expires_at <= ?1",
            params![now as i64],
        )
        .map_err(map_sql_err)?;
        conn.execute(
            "DELETE FROM password_reset_codes WHERE created_at < ?1",
            params![now.saturating_sub(86_400) as i64],
        )
        .map_err(map_sql_err)?;
        conn.execute(
            "DELETE FROM sessions WHERE revoked_at IS NOT NULL AND revoked_at < ?1",
            params![now.saturating_sub(7 * 86_400) as i64],
        )
        .map_err(map_sql_err)?;
        conn.execute(
            "DELETE FROM rate_limits WHERE locked_until <= ?1 AND window_start < ?2",
            params![now as i64, now.saturating_sub(2 * 3600) as i64],
        )
        .map_err(map_sql_err)?;
        Ok(())
    }
}

pub(crate) const RESET_OTP_TTL_SECS: u64 = 15 * 60;
pub(crate) const RESET_OTP_MAX_ATTEMPTS: i64 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdminUserSummary {
    pub user: UserRecord,
    pub active_session: Option<ActiveSessionInfo>,
}

impl AuthDb {
    pub(crate) fn change_password(
        &self,
        user_sub: &str,
        current_password: &str,
        new_password: &str,
        now: u64,
    ) -> Result<(), AuthError> {
        validate_password(new_password)?;
        let phc_opt: Option<(String, Option<String>)> = {
            let conn = self
                .conn
                .lock()
                .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
            conn.query_row(
                "SELECT provider, password_hash FROM users WHERE sub = ?1",
                params![user_sub],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(map_sql_err)?
        };
        let Some((provider, Some(current_hash))) = phc_opt else {
            return Err(AuthError::InvalidInput(
                "Perubahan password hanya tersedia untuk akun lokal.".into(),
            ));
        };
        if provider != "local" {
            return Err(AuthError::InvalidInput(
                "Password akun Google dikelola oleh Google.".into(),
            ));
        }
        if !verify_secret(current_password, &current_hash) {
            return Err(AuthError::Unauthorized("Password saat ini salah.".into()));
        }
        let new_hash = hash_secret(new_password)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 0 WHERE sub = ?2",
            params![new_hash, user_sub],
        )
        .map_err(map_sql_err)?;
        let _ = conn.execute(
            "DELETE FROM pending_logins WHERE user_sub = ?1",
            params![user_sub],
        );
        let _ = conn.execute(
            "UPDATE password_reset_codes SET used_at = ?1 WHERE user_sub = ?2 AND used_at IS NULL",
            params![now as i64, user_sub],
        );
        let _ = conn.execute(
            "DELETE FROM rate_limits WHERE scope_key = ?1",
            params![RateLimitBucket::LoginFailAccount.scope_key(user_sub)],
        );
        let _ = now;
        Ok(())
    }

    #[allow(dead_code)]
    pub(crate) fn create_password_reset_code(
        &self,
        identifier: &str,
        now: u64,
    ) -> Result<Option<(UserRecord, String)>, AuthError> {
        let id_norm = identifier.trim().to_ascii_lowercase();
        if id_norm.is_empty() {
            return Ok(None);
        }
        let user_opt: Option<UserRecord> = {
            let conn = self
                .conn
                .lock()
                .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
            let sql = format!(
                "SELECT {USER_SELECT_COLS} FROM users
                 WHERE provider = 'local' AND (username = ?1 OR email = ?1)
                 LIMIT 1"
            );
            conn.query_row(&sql, params![id_norm], row_to_user)
                .optional()
                .map_err(map_sql_err)?
        };
        let Some(user) = user_opt else {
            return Ok(None);
        };
        if user.disabled {
            return Ok(None);
        }
        let code = self.issue_reset_code_for_user(&user.sub, now)?;
        Ok(Some((user, code)))
    }

    pub(crate) fn create_password_reset_code_for_sub(
        &self,
        user_sub: &str,
        now: u64,
    ) -> Result<(UserRecord, String), AuthError> {
        let user = self
            .find_user_by_sub(user_sub)?
            .ok_or_else(|| AuthError::NotFound("Akun tidak ditemukan.".into()))?;
        if user.provider != "local" {
            return Err(AuthError::InvalidInput(
                "Password akun Google dikelola oleh Google.".into(),
            ));
        }
        if user.disabled {
            return Err(AuthError::InvalidInput("Akun sedang dinonaktifkan.".into()));
        }
        let code = self.issue_reset_code_for_user(&user.sub, now)?;
        Ok((user, code))
    }

    fn issue_reset_code_for_user(&self, user_sub: &str, now: u64) -> Result<String, AuthError> {
        let code = random_digits_strict(6)?;
        let code_hash = hash_secret(&code)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE password_reset_codes SET used_at = ?1 WHERE user_sub = ?2 AND used_at IS NULL",
            params![now as i64, user_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO password_reset_codes
             (user_sub, code_hash, attempts, max_attempts, created_at, expires_at, used_at)
             VALUES (?1, ?2, 0, ?3, ?4, ?5, NULL)",
            params![
                user_sub,
                code_hash,
                RESET_OTP_MAX_ATTEMPTS,
                now as i64,
                (now + RESET_OTP_TTL_SECS) as i64
            ],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(code)
    }

    pub(crate) fn consume_password_reset_code(
        &self,
        identifier: &str,
        code: &str,
        new_password: &str,
        now: u64,
    ) -> Result<(), AuthError> {
        validate_password(new_password)?;
        let code_trim = code.trim();
        if code_trim.len() != 6 || !code_trim.bytes().all(|b| b.is_ascii_digit()) {
            dummy_verify_secret(code_trim);
            return Err(AuthError::Unauthorized(
                "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
            ));
        }
        let id_norm = identifier.trim().to_ascii_lowercase();

        // TX1: locate active OTP & atomically reserve one attempt slot before releasing DB lock.
        let candidate: Option<(String, i64, String)> = 'tx: {
            let mut conn = self
                .conn
                .lock()
                .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(map_sql_err)?;
            let user_sub: Option<String> = tx
                .query_row(
                    "SELECT sub FROM users
                     WHERE provider = 'local' AND disabled = 0 AND (username = ?1 OR email = ?1)
                     LIMIT 1",
                    params![id_norm],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_sql_err)?;
            let Some(user_sub) = user_sub else {
                tx.commit().map_err(map_sql_err)?;
                break 'tx None;
            };
            let row: Option<(i64, String, i64, i64, i64)> = tx
                .query_row(
                    "SELECT id, code_hash, attempts, max_attempts, expires_at
                     FROM password_reset_codes
                     WHERE user_sub = ?1 AND used_at IS NULL
                     ORDER BY id DESC LIMIT 1",
                    params![user_sub],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()
                .map_err(map_sql_err)?;
            let Some((code_id, code_hash, attempts, max_attempts, expires_i)) = row else {
                tx.commit().map_err(map_sql_err)?;
                return Err(AuthError::Unauthorized(
                    "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
                ));
            };
            if expires_i.max(0) as u64 <= now || attempts >= max_attempts {
                tx.execute(
                    "UPDATE password_reset_codes SET used_at = ?1 WHERE id = ?2",
                    params![now as i64, code_id],
                )
                .map_err(map_sql_err)?;
                tx.commit().map_err(map_sql_err)?;
                return Err(AuthError::Unauthorized(
                    "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
                ));
            }
            let next_attempts = attempts.saturating_add(1);
            tx.execute(
                "UPDATE password_reset_codes SET attempts = ?1 WHERE id = ?2",
                params![next_attempts, code_id],
            )
            .map_err(map_sql_err)?;
            tx.commit().map_err(map_sql_err)?;
            Some((user_sub, code_id, code_hash))
        };

        let Some((user_sub, code_id, code_hash)) = candidate else {
            dummy_verify_secret(code_trim);
            return Err(AuthError::Unauthorized(
                "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
            ));
        };

        // Run expensive Argon2id verification & hashing WITHOUT holding AuthDb mutex.
        if !verify_secret(code_trim, &code_hash) {
            let conn = self
                .conn
                .lock()
                .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
            let _ = conn.execute(
                "UPDATE password_reset_codes SET used_at = ?1
                 WHERE id = ?2 AND attempts >= max_attempts AND used_at IS NULL",
                params![now as i64, code_id],
            );
            return Err(AuthError::Unauthorized(
                "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
            ));
        }
        let new_hash = hash_secret(new_password)?;

        // TX2: commit reset only if code is still unused & unexpired.
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let still_valid: Option<(i64, i64)> = tx
            .query_row(
                "SELECT attempts, expires_at FROM password_reset_codes WHERE id = ?1 AND used_at IS NULL",
                params![code_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(map_sql_err)?;
        let Some((_att, exp_i)) = still_valid else {
            return Err(AuthError::Unauthorized(
                "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
            ));
        };
        if exp_i.max(0) as u64 <= now {
            tx.execute(
                "UPDATE password_reset_codes SET used_at = ?1 WHERE id = ?2",
                params![now as i64, code_id],
            )
            .map_err(map_sql_err)?;
            tx.commit().map_err(map_sql_err)?;
            return Err(AuthError::Unauthorized(
                "Kode reset tidak valid atau sudah kedaluwarsa.".into(),
            ));
        }
        tx.execute(
            "UPDATE password_reset_codes SET used_at = ?1 WHERE user_sub = ?2 AND used_at IS NULL",
            params![now as i64, user_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 0 WHERE sub = ?2",
            params![new_hash, user_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'password_reset'
             WHERE user_sub = ?2 AND revoked_at IS NULL",
            params![now as i64, user_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "DELETE FROM pending_logins WHERE user_sub = ?1",
            params![user_sub],
        )
        .map_err(map_sql_err)?;
        let _ = tx.execute(
            "DELETE FROM rate_limits WHERE scope_key = ?1",
            params![RateLimitBucket::LoginFailAccount.scope_key(&user_sub)],
        );
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub(crate) fn admin_list_users(
        &self,
        query: &str,
        page: u32,
        per_page: u32,
        now: u64,
    ) -> Result<(Vec<AdminUserSummary>, u64), AuthError> {
        let per_page = per_page.clamp(1, 50);
        let page = page.max(1);
        let offset = i64::from(page - 1) * i64::from(per_page);
        let q_trim = query.trim().to_ascii_lowercase();
        let pattern = format!("%{q_trim}%");

        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let total_i: i64 = if q_trim.is_empty() {
            conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
                .map_err(map_sql_err)?
        } else {
            conn.query_row(
                "SELECT COUNT(*) FROM users
                 WHERE lower(name) LIKE ?1 OR lower(email) LIKE ?1 OR lower(COALESCE(username, '')) LIKE ?1",
                params![pattern],
                |r| r.get(0),
            )
            .map_err(map_sql_err)?
        };

        let sql = if q_trim.is_empty() {
            "SELECT u.sub, u.provider, u.username, u.email, u.name, u.picture,
                    u.must_change_password, u.is_admin, u.disabled, u.created_at, u.last_login_at, u.is_super_admin,
                    s.device_label, s.last_seen_at
             FROM users u
             LEFT JOIN sessions s ON s.user_sub = u.sub AND s.revoked_at IS NULL AND s.expires_at > ?1
             ORDER BY u.last_login_at DESC, u.created_at DESC
             LIMIT ?2 OFFSET ?3"
        } else {
            "SELECT u.sub, u.provider, u.username, u.email, u.name, u.picture,
                    u.must_change_password, u.is_admin, u.disabled, u.created_at, u.last_login_at, u.is_super_admin,
                    s.device_label, s.last_seen_at
             FROM users u
             LEFT JOIN sessions s ON s.user_sub = u.sub AND s.revoked_at IS NULL AND s.expires_at > ?1
             WHERE lower(u.name) LIKE ?4 OR lower(u.email) LIKE ?4 OR lower(COALESCE(u.username, '')) LIKE ?4
             ORDER BY u.last_login_at DESC, u.created_at DESC
             LIMIT ?2 OFFSET ?3"
        };

        let mut stmt = conn.prepare(sql).map_err(map_sql_err)?;
        let mapper = |r: &rusqlite::Row<'_>| {
            let user = row_to_user(r)?;
            let dev: Option<String> = r.get(12)?;
            let seen: Option<i64> = r.get(13)?;
            let active_session = match (dev, seen) {
                (Some(device_label), Some(ls)) => Some(ActiveSessionInfo {
                    device_label,
                    last_seen_at: ls.max(0) as u64,
                }),
                _ => None,
            };
            Ok(AdminUserSummary {
                user,
                active_session,
            })
        };
        let rows = if q_trim.is_empty() {
            stmt.query_map(params![now as i64, i64::from(per_page), offset], mapper)
                .map_err(map_sql_err)?
        } else {
            stmt.query_map(
                params![now as i64, i64::from(per_page), offset, pattern],
                mapper,
            )
            .map_err(map_sql_err)?
        };
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(map_sql_err)?);
        }
        Ok((out, total_i.max(0) as u64))
    }

    pub(crate) fn admin_reset_temp_password(
        &self,
        actor_sub: &str,
        target_sub: &str,
        custom_password: Option<&str>,
        now: u64,
    ) -> Result<String, AuthError> {
        let temp_pw = match custom_password {
            Some(p) if !p.is_empty() => {
                validate_password(p)?;
                p.to_string()
            }
            _ => random_temp_password_strict(10)?,
        };
        let new_hash = hash_secret(&temp_pw)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let provider: Option<String> = tx
            .query_row(
                "SELECT provider FROM users WHERE sub = ?1",
                params![target_sub],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sql_err)?;
        let Some(provider) = provider else {
            return Err(AuthError::NotFound("Akun tidak ditemukan.".into()));
        };
        if provider != "local" {
            return Err(AuthError::InvalidInput(
                "Password akun Google dikelola oleh Google.".into(),
            ));
        }
        tx.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 1 WHERE sub = ?2",
            params![new_hash, target_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'password_reset'
             WHERE user_sub = ?2 AND revoked_at IS NULL",
            params![now as i64, target_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "DELETE FROM pending_logins WHERE user_sub = ?1",
            params![target_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE password_reset_codes SET used_at = ?1 WHERE user_sub = ?2 AND used_at IS NULL",
            params![now as i64, target_sub],
        )
        .map_err(map_sql_err)?;
        let _ = tx.execute(
            "DELETE FROM rate_limits WHERE scope_key = ?1",
            params![RateLimitBucket::LoginFailAccount.scope_key(target_sub)],
        );
        tx.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, 'reset_password', 'temp_password', ?3)",
            params![actor_sub, target_sub, now as i64],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(temp_pw)
    }

    pub(crate) fn admin_update_user(
        &self,
        actor_sub: &str,
        target_sub: &str,
        new_email: Option<&str>,
        disabled: Option<bool>,
        now: u64,
    ) -> Result<UserRecord, AuthError> {
        if actor_sub == target_sub && disabled == Some(true) {
            return Err(AuthError::InvalidInput(
                "Admin tidak dapat menonaktifkan akun sendiri.".into(),
            ));
        }
        let norm_email = match new_email {
            Some(e) => Some(normalize_email(e)?),
            None => None,
        };
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        let Some(existing) = tx
            .query_row(&sql, params![target_sub], row_to_user)
            .optional()
            .map_err(map_sql_err)?
        else {
            return Err(AuthError::NotFound("Akun tidak ditemukan.".into()));
        };

        if let Some(ref email) = norm_email {
            if existing.provider != "local" {
                return Err(AuthError::InvalidInput(
                    "Email akun Google dikelola oleh Google.".into(),
                ));
            }
            let conflict: bool = tx
                .query_row(
                    "SELECT 1 FROM users WHERE provider = 'local' AND email = ?1 AND sub != ?2",
                    params![email, target_sub],
                    |_| Ok(()),
                )
                .optional()
                .map_err(map_sql_err)?
                .is_some();
            if conflict {
                return Err(AuthError::Conflict(
                    "Email sudah digunakan akun lokal lain.".into(),
                ));
            }
            tx.execute(
                "UPDATE users SET email = ?1 WHERE sub = ?2",
                params![email, target_sub],
            )
            .map_err(map_sql_err)?;
            tx.execute(
                "UPDATE password_reset_codes SET used_at = ?1 WHERE user_sub = ?2 AND used_at IS NULL",
                params![now as i64, target_sub],
            )
            .map_err(map_sql_err)?;
            tx.execute(
                "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
                 VALUES (?1, ?2, 'update_email', ?3, ?4)",
                params![actor_sub, target_sub, email, now as i64],
            )
            .map_err(map_sql_err)?;
        }

        if let Some(dis) = disabled {
            tx.execute(
                "UPDATE users SET disabled = ?1 WHERE sub = ?2",
                params![i64::from(dis), target_sub],
            )
            .map_err(map_sql_err)?;
            if dis {
                tx.execute(
                    "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'account_disabled'
                     WHERE user_sub = ?2 AND revoked_at IS NULL",
                    params![now as i64, target_sub],
                )
                .map_err(map_sql_err)?;
                tx.execute(
                    "DELETE FROM pending_logins WHERE user_sub = ?1",
                    params![target_sub],
                )
                .map_err(map_sql_err)?;
            }
            tx.execute(
                "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
                 VALUES (?1, ?2, 'set_disabled', ?3, ?4)",
                params![
                    actor_sub,
                    target_sub,
                    if dis { "true" } else { "false" },
                    now as i64
                ],
            )
            .map_err(map_sql_err)?;
        }

        let updated = tx
            .query_row(&sql, params![target_sub], row_to_user)
            .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(updated)
    }

    pub(crate) fn admin_set_admin_flag(
        &self,
        actor_sub: &str,
        identifier: &str,
        is_admin: bool,
        now: u64,
    ) -> Result<UserRecord, AuthError> {
        let user = self.resolve_unique_user(identifier)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        tx.execute(
            "UPDATE users SET is_admin = ?1 WHERE sub = ?2",
            params![i64::from(is_admin), user.sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, 'set_admin', ?3, ?4)",
            params![
                actor_sub,
                user.sub,
                if is_admin { "grant" } else { "revoke" },
                now as i64
            ],
        )
        .map_err(map_sql_err)?;
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        let updated = tx
            .query_row(&sql, params![user.sub], row_to_user)
            .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(updated)
    }

    pub(crate) fn admin_set_super_admin_flag(
        &self,
        actor_sub: &str,
        identifier: &str,
        is_super_admin: bool,
        now: u64,
    ) -> Result<UserRecord, AuthError> {
        let user = self.resolve_unique_user(identifier)?;
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        if is_super_admin {
            tx.execute(
                "UPDATE users SET is_super_admin = 1, is_admin = 1 WHERE sub = ?1",
                params![user.sub],
            )
            .map_err(map_sql_err)?;
        } else {
            tx.execute(
                "UPDATE users SET is_super_admin = 0 WHERE sub = ?1",
                params![user.sub],
            )
            .map_err(map_sql_err)?;
        }
        tx.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, 'set_super_admin', ?3, ?4)",
            params![
                actor_sub,
                user.sub,
                if is_super_admin { "grant" } else { "revoke" },
                now as i64
            ],
        )
        .map_err(map_sql_err)?;
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        let updated = tx
            .query_row(&sql, params![user.sub], row_to_user)
            .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(updated)
    }

    pub(crate) fn super_admin_set_admin_by_sub(
        &self,
        actor_sub: &str,
        target_sub: &str,
        is_admin: bool,
        now: u64,
    ) -> Result<UserRecord, AuthError> {
        if actor_sub == target_sub && !is_admin {
            return Err(AuthError::InvalidInput(
                "Tidak dapat mencabut hak admin sendiri.".into(),
            ));
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE sub = ?1");
        let Some(existing) = tx
            .query_row(&sql, params![target_sub], row_to_user)
            .optional()
            .map_err(map_sql_err)?
        else {
            return Err(AuthError::NotFound("Akun tidak ditemukan.".into()));
        };
        if existing.is_super_admin_flag {
            return Err(AuthError::Forbidden(
                "Status super admin hanya dapat diubah lewat CLI VPS.".into(),
            ));
        }
        tx.execute(
            "UPDATE users SET is_admin = ?1 WHERE sub = ?2",
            params![i64::from(is_admin), target_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, 'set_admin', ?3, ?4)",
            params![
                actor_sub,
                target_sub,
                if is_admin { "grant" } else { "revoke" },
                now as i64
            ],
        )
        .map_err(map_sql_err)?;
        let updated = tx
            .query_row(&sql, params![target_sub], row_to_user)
            .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(updated)
    }

    pub(crate) fn super_admin_create_local_admin(
        &self,
        actor_sub: &str,
        name: &str,
        username: &str,
        email: &str,
        custom_password: Option<&str>,
        now: u64,
    ) -> Result<(UserRecord, Option<String>), AuthError> {
        let name = validate_name(name)?;
        let username = normalize_username(username)?;
        let email = normalize_email(email)?;
        let (password, generated_temp) =
            match custom_password.map(str::trim).filter(|s| !s.is_empty()) {
                Some(pw) => {
                    validate_password(pw)?;
                    (pw.to_string(), None)
                }
                None => {
                    let pw = random_temp_password_strict(10)?;
                    (pw.clone(), Some(pw))
                }
            };
        let sub = format!("local_{}", random_hex_strict(8)?);
        let password_hash = hash_secret(&password)?;

        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let exists_username: bool = tx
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
        let exists_email: bool = tx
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
        tx.execute(
            "INSERT INTO users
             (sub, provider, username, email, name, picture, password_hash, must_change_password, is_admin, is_super_admin, disabled, created_at, last_login_at)
             VALUES (?1, 'local', ?2, ?3, ?4, '', ?5, 1, 1, 0, 0, ?6, ?6)",
            params![sub, username, email, name, password_hash, now as i64],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, 'create_admin', ?3, ?4)",
            params![actor_sub, sub, username, now as i64],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok((
            UserRecord {
                sub,
                provider: "local".into(),
                username: Some(username),
                email,
                name,
                picture: String::new(),
                must_change_password: true,
                is_admin_flag: true,
                is_super_admin_flag: false,
                disabled: false,
                created_at: now,
                last_login_at: now,
            },
            generated_temp,
        ))
    }

    pub(crate) fn admin_revoke_user_session(
        &self,
        actor_sub: &str,
        target_sub: &str,
        now: u64,
    ) -> Result<(), AuthError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sql_err)?;
        let exists: bool = tx
            .query_row(
                "SELECT 1 FROM users WHERE sub = ?1",
                params![target_sub],
                |_| Ok(()),
            )
            .optional()
            .map_err(map_sql_err)?
            .is_some();
        if !exists {
            return Err(AuthError::NotFound("Akun tidak ditemukan.".into()));
        }
        tx.execute(
            "UPDATE sessions SET revoked_at = ?1, revoked_reason = 'admin_revoked'
             WHERE user_sub = ?2 AND revoked_at IS NULL",
            params![now as i64, target_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "DELETE FROM pending_logins WHERE user_sub = ?1",
            params![target_sub],
        )
        .map_err(map_sql_err)?;
        tx.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, 'revoke_session', 'admin_revoked', ?3)",
            params![actor_sub, target_sub, now as i64],
        )
        .map_err(map_sql_err)?;
        tx.commit().map_err(map_sql_err)?;
        Ok(())
    }

    pub(crate) fn record_audit(
        &self,
        actor_sub: &str,
        target_sub: &str,
        action: &str,
        detail: &str,
        now: u64,
    ) -> Result<(), AuthError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| AuthError::Internal("lock auth.db rusak".into()))?;
        conn.execute(
            "INSERT INTO admin_audit_log (actor_sub, target_sub, action, detail, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![actor_sub, target_sub, action, detail, now as i64],
        )
        .map_err(map_sql_err)?;
        Ok(())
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
        assert!(!is_effective_admin(&local, &admins, &[]));

        let google = db
            .upsert_google_user(
                "999001",
                "dosen@kampus.ac.id",
                "Dosen Asli",
                "",
                1_700_000_001,
            )
            .expect("upsert google");
        assert!(is_effective_admin(&google, &admins, &[]));
        assert!(!is_effective_super_admin(&local, &admins));
        assert!(is_effective_super_admin(&google, &admins));
        assert!(is_effective_admin(&google, &[], &admins));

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

    #[test]
    fn single_device_takeover_confirm_and_revoked_reason() {
        let dir = temp_dir("takeover");
        let db = AuthDb::open(&dir).expect("open db");
        let user = db
            .register_local_user(
                "Ani",
                "2301010",
                "ani@kampus.ac.id",
                "password123",
                1_700_000_000,
            )
            .expect("register");

        let tok_a = match db
            .begin_login_session(&user, None, "Chrome di Windows", "10.0.0.x", 1_700_000_010)
            .expect("login a")
        {
            LoginOutcome::Authenticated { session_token, .. } => session_token,
            other => panic!("expected Authenticated, got {other:?}"),
        };

        let tok_a2 = match db
            .begin_login_session(
                &user,
                Some(&tok_a),
                "Chrome di Windows",
                "10.0.0.x",
                1_700_000_020,
            )
            .expect("relogin same device")
        {
            LoginOutcome::Authenticated { session_token, .. } => session_token,
            other => panic!("expected Authenticated on same device, got {other:?}"),
        };

        let pending_tok = match db
            .begin_login_session(&user, None, "Safari di iPhone", "10.0.1.x", 1_700_000_030)
            .expect("login b")
        {
            LoginOutcome::NeedsConfirmation {
                pending_token,
                active_session,
            } => {
                assert_eq!(active_session.device_label, "Chrome di Windows");
                pending_token
            }
            other => panic!("expected NeedsConfirmation, got {other:?}"),
        };

        assert!(db
            .inspect_pending_login(&pending_tok, 1_700_000_040)
            .expect("inspect")
            .is_some());
        let expired_tok = match db
            .begin_login_session(&user, None, "Firefox di Linux", "10.0.2.x", 1_700_000_035)
            .expect("login c")
        {
            LoginOutcome::NeedsConfirmation { pending_token, .. } => pending_token,
            other => panic!("expected NeedsConfirmation, got {other:?}"),
        };
        assert!(db
            .inspect_pending_login(&expired_tok, 1_700_000_200)
            .expect("inspect expired")
            .is_none());

        let (tok_b, _) = db
            .confirm_pending_login(&pending_tok, 1_700_000_050)
            .expect("confirm b");
        assert!(db
            .confirm_pending_login(&pending_tok, 1_700_000_051)
            .is_err());

        assert_eq!(
            db.load_session(&tok_a2, 1_700_000_060).expect("load a2"),
            SessionLookup::Revoked {
                reason: "replaced_by_other_device".into()
            }
        );
        assert!(matches!(
            db.load_session(&tok_b, 1_700_000_060).expect("load b"),
            SessionLookup::Active(_)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_takeover_leaves_exactly_one_active_session() {
        let dir = temp_dir("concurrent");
        let db1 = AuthDb::open(&dir).expect("open db1");
        let user = db1
            .register_local_user(
                "Raka",
                "2301011",
                "raka@kampus.ac.id",
                "password123",
                1_700_000_000,
            )
            .expect("register");
        let _ = db1
            .begin_login_session(&user, None, "Device 0", "10.0.0.x", 1_700_000_001)
            .expect("init");
        let p1 = match db1
            .begin_login_session(&user, None, "Device 1", "10.0.0.x", 1_700_000_002)
            .expect("p1")
        {
            LoginOutcome::NeedsConfirmation { pending_token, .. } => pending_token,
            _ => panic!("expected pending"),
        };
        let p2 = match db1
            .begin_login_session(&user, None, "Device 2", "10.0.0.x", 1_700_000_003)
            .expect("p2")
        {
            LoginOutcome::NeedsConfirmation { pending_token, .. } => pending_token,
            _ => panic!("expected pending"),
        };

        let db2 = AuthDb::open(&dir).expect("open db2");
        let h1 = std::thread::spawn(move || db1.confirm_pending_login(&p1, 1_700_000_010));
        let h2 = std::thread::spawn(move || db2.confirm_pending_login(&p2, 1_700_000_010));
        let r1 = h1.join().expect("join1");
        let r2 = h2.join().expect("join2");
        assert!(r1.is_ok() && r2.is_ok());

        let db_check = AuthDb::open(&dir).expect("reopen");
        let active: i64 = db_check
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE user_sub = ?1 AND revoked_at IS NULL",
                params![user.sub],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(active, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lab_nat_rate_limit_allows_40_successes_but_locks_account_after_5_failures() {
        let dir = temp_dir("ratelimit");
        let db = AuthDb::open(&dir).expect("open db");
        let mut cfg = RateLimitConfig::default();
        for i in 0..40 {
            db.check_rate_limit(
                RateLimitBucket::LoginFailIp,
                "203.0.113.10",
                &cfg,
                1_700_000_000 + i,
            )
            .expect("successful login must never trip IP limit");
        }
        for _ in 0..5 {
            db.record_rate_limit_hit(
                RateLimitBucket::LoginFailAccount,
                "local_1",
                &cfg,
                1_700_000_050,
            )
            .expect("record fail");
        }
        assert!(matches!(
            db.check_rate_limit(
                RateLimitBucket::LoginFailAccount,
                "local_1",
                &cfg,
                1_700_000_055
            ),
            Err(AuthError::RateLimited(_))
        ));
        db.clear_rate_limit(RateLimitBucket::LoginFailAccount, "local_1")
            .expect("clear");
        db.check_rate_limit(
            RateLimitBucket::LoginFailAccount,
            "local_1",
            &cfg,
            1_700_000_060,
        )
        .expect("unlocked");

        cfg.trusted_ips.push("203.0.113.10".into());
        for _ in 0..50 {
            db.record_rate_limit_hit(
                RateLimitBucket::LoginFailIp,
                "203.0.113.10",
                &cfg,
                1_700_000_070,
            )
            .expect("record trusted");
        }
        db.check_rate_limit(
            RateLimitBucket::LoginFailIp,
            "203.0.113.10",
            &cfg,
            1_700_000_075,
        )
        .expect("trusted ip bypasses ip limit");
        for _ in 0..5 {
            db.record_rate_limit_hit(
                RateLimitBucket::LoginFailAccount,
                "local_2",
                &cfg,
                1_700_000_080,
            )
            .expect("record acct");
        }
        assert!(matches!(
            db.check_rate_limit(
                RateLimitBucket::LoginFailAccount,
                "local_2",
                &cfg,
                1_700_000_085
            ),
            Err(AuthError::RateLimited(_))
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn otp_reset_enforces_5_attempt_cap_single_use_and_revokes_sessions() {
        let dir = temp_dir("otp_reset");
        let db = AuthDb::open(&dir).expect("open db");
        let user = db
            .register_local_user(
                "Dina",
                "2301020",
                "dina@kampus.ac.id",
                "passwordAwal1",
                1_700_000_000,
            )
            .expect("register");
        let tok = match db
            .begin_login_session(&user, None, "Chrome di Windows", "10.0.0.x", 1_700_000_001)
            .expect("login")
        {
            LoginOutcome::Authenticated { session_token, .. } => session_token,
            _ => panic!("expected Authenticated"),
        };

        let (_, code1) = db
            .create_password_reset_code("2301020", 1_700_000_010)
            .expect("create otp")
            .expect("some otp");
        assert_eq!(code1.len(), 6);
        assert!(code1.bytes().all(|b| b.is_ascii_digit()));

        for _ in 0..5 {
            assert!(matches!(
                db.consume_password_reset_code(
                    "2301020",
                    if code1 == "000000" {
                        "111111"
                    } else {
                        "000000"
                    },
                    "passwordBaru1",
                    1_700_000_020
                ),
                Err(AuthError::Unauthorized(_))
            ));
        }
        // Exhausted even with the right code
        assert!(matches!(
            db.consume_password_reset_code("2301020", &code1, "passwordBaru1", 1_700_000_025),
            Err(AuthError::Unauthorized(_))
        ));

        let (_, code2) = db
            .create_password_reset_code("2301020", 1_700_000_030)
            .expect("create otp2")
            .expect("some otp2");
        let (_, code3) = db
            .create_password_reset_code("2301020", 1_700_000_035)
            .expect("create otp3")
            .expect("some otp3");
        // code2 invalidated by code3
        if code2 != code3 {
            assert!(matches!(
                db.consume_password_reset_code("2301020", &code2, "passwordBaru2", 1_700_000_040),
                Err(AuthError::Unauthorized(_))
            ));
        }
        db.consume_password_reset_code("2301020", &code3, "passwordBaru2", 1_700_000_045)
            .expect("valid reset");
        // Reuse fails
        assert!(matches!(
            db.consume_password_reset_code("2301020", &code3, "passwordBaru3", 1_700_000_050),
            Err(AuthError::Unauthorized(_))
        ));
        assert_eq!(
            db.load_session(&tok, 1_700_000_055).expect("load old"),
            SessionLookup::Revoked {
                reason: "password_reset".into()
            }
        );
        db.authenticate_local_user("2301020", "passwordBaru2")
            .expect("login with new pw");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn admin_operations_enforce_guards_and_write_audit_log() {
        let dir = temp_dir("admin_ops");
        let db = AuthDb::open(&dir).expect("open db");
        let admin = db
            .register_local_user(
                "Admin Dosen",
                "admin01",
                "admin@kampus.ac.id",
                "adminPass123",
                1_700_000_000,
            )
            .expect("reg admin");
        let student = db
            .register_local_user(
                "Siti",
                "2301021",
                "siti@kampus.ac.id",
                "sitiPass123",
                1_700_000_001,
            )
            .expect("reg student");
        let google = db
            .upsert_google_user(
                "555666",
                "guser@gmail.com",
                "Google User",
                "",
                1_700_000_002,
            )
            .expect("upsert google");
        let tok = match db
            .begin_login_session(
                &student,
                None,
                "Firefox di Linux",
                "10.0.0.x",
                1_700_000_003,
            )
            .expect("student login")
        {
            LoginOutcome::Authenticated { session_token, .. } => session_token,
            _ => panic!("expected Authenticated"),
        };

        let temp_pw = db
            .admin_reset_temp_password(&admin.sub, &student.sub, None, 1_700_000_010)
            .expect("temp reset");
        assert_eq!(temp_pw.len(), 10);
        assert!(temp_pw
            .chars()
            .all(|c| !matches!(c, '0' | 'O' | '1' | 'l' | 'I')));
        assert!(
            db.find_user_by_sub(&student.sub)
                .unwrap()
                .unwrap()
                .must_change_password
        );
        assert_eq!(
            db.load_session(&tok, 1_700_000_012).unwrap(),
            SessionLookup::Revoked {
                reason: "password_reset".into()
            }
        );

        assert!(matches!(
            db.admin_reset_temp_password(&admin.sub, &google.sub, None, 1_700_000_015),
            Err(AuthError::InvalidInput(_))
        ));
        assert!(matches!(
            db.admin_update_user(&admin.sub, &admin.sub, None, Some(true), 1_700_000_016),
            Err(AuthError::InvalidInput(_))
        ));
        assert!(matches!(
            db.admin_update_user(
                &admin.sub,
                &google.sub,
                Some("baru@gmail.com"),
                None,
                1_700_000_017
            ),
            Err(AuthError::InvalidInput(_))
        ));

        let audit_count: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM admin_audit_log", [], |r| r.get(0))
            .unwrap();
        assert!(audit_count >= 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn security_state_changes_revoke_pending_logins_and_unused_otps() {
        let dir = temp_dir("stale_pending_otp");
        let db = AuthDb::open(&dir).expect("open db");
        let admin = db
            .register_local_user(
                "Admin",
                "adm9",
                "adm9@kampus.ac.id",
                "adminPass123",
                1_700_000_000,
            )
            .expect("reg admin");
        let user = db
            .register_local_user(
                "Dewi",
                "2301900",
                "dewi@kampus.ac.id",
                "passAwal123",
                1_700_000_001,
            )
            .expect("reg user");
        let _ = db
            .begin_login_session(&user, None, "Chrome di Windows", "10.0.0.x", 1_700_000_002)
            .expect("login A");

        let p1 = match db
            .begin_login_session(&user, None, "Safari di iPhone", "10.0.1.x", 1_700_000_003)
            .expect("pending 1")
        {
            LoginOutcome::NeedsConfirmation { pending_token, .. } => pending_token,
            _ => panic!("expected pending"),
        };
        let (_, otp1) = db
            .create_password_reset_code("2301900", 1_700_000_004)
            .expect("otp1")
            .unwrap();
        db.change_password(&user.sub, "passAwal123", "passBaru123", 1_700_000_005)
            .expect("change pw");
        assert!(
            db.inspect_pending_login(&p1, 1_700_000_006)
                .unwrap()
                .is_none(),
            "pending login survived change_password"
        );
        assert!(
            db.consume_password_reset_code("2301900", &otp1, "passLain123", 1_700_000_006)
                .is_err(),
            "OTP survived change_password"
        );

        let p2 = match db
            .begin_login_session(&user, None, "Edge di Windows", "10.0.2.x", 1_700_000_010)
            .expect("pending 2")
        {
            LoginOutcome::NeedsConfirmation { pending_token, .. } => pending_token,
            _ => panic!("expected pending"),
        };
        let (_, otp2) = db
            .create_password_reset_code("2301900", 1_700_000_011)
            .expect("otp2")
            .unwrap();
        let _ = db
            .admin_reset_temp_password(&admin.sub, &user.sub, None, 1_700_000_012)
            .expect("admin reset");
        assert!(
            db.inspect_pending_login(&p2, 1_700_000_013)
                .unwrap()
                .is_none(),
            "pending login survived admin_reset_temp_password"
        );
        assert!(
            db.consume_password_reset_code("2301900", &otp2, "passLain456", 1_700_000_013)
                .is_err(),
            "OTP survived admin_reset_temp_password"
        );

        let (_, otp3) = db
            .create_password_reset_code("2301900", 1_700_000_020)
            .expect("otp3")
            .unwrap();
        db.admin_update_user(
            &admin.sub,
            &user.sub,
            Some("dewi.baru@kampus.ac.id"),
            None,
            1_700_000_021,
        )
        .expect("update email");
        assert!(
            db.consume_password_reset_code("2301900", &otp3, "passLain789", 1_700_000_022)
                .is_err(),
            "OTP survived email change"
        );

        let _ = db
            .begin_login_session(&user, None, "Chrome di Windows", "10.0.0.x", 1_700_000_030)
            .expect("relogin");
        let p3 = match db
            .begin_login_session(&user, None, "Firefox di Linux", "10.0.3.x", 1_700_000_031)
            .expect("pending 3")
        {
            LoginOutcome::NeedsConfirmation { pending_token, .. } => pending_token,
            _ => panic!("expected pending"),
        };
        db.admin_revoke_user_session(&admin.sub, &user.sub, 1_700_000_032)
            .expect("revoke");
        assert!(
            db.inspect_pending_login(&p3, 1_700_000_033)
                .unwrap()
                .is_none(),
            "pending login survived admin_revoke_user_session"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ambiguous_email_across_local_and_google_fails_cli_grant() {
        let dir = temp_dir("ambig_grant");
        let db = AuthDb::open(&dir).expect("open db");
        let _local = db
            .register_local_user(
                "Penyusup",
                "squatter",
                "dosen@kampus.ac.id",
                "password123",
                1_700_000_000,
            )
            .expect("reg local");
        let google = db
            .upsert_google_user(
                "888777666",
                "dosen@kampus.ac.id",
                "Dosen Asli",
                "",
                1_700_000_001,
            )
            .expect("upsert google");

        let res = db.admin_set_admin_flag("cli", "dosen@kampus.ac.id", true, 1_700_000_002);
        assert!(
            matches!(res, Err(AuthError::Conflict(_))),
            "ambiguous email must fail, got {res:?}"
        );

        let ok = db
            .admin_set_admin_flag("cli", &google.sub, true, 1_700_000_003)
            .expect("exact sub must succeed");
        assert_eq!(ok.sub, google.sub);
        assert!(ok.is_admin_flag);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_db_without_is_super_admin_migrates_cleanly() {
        let dir = temp_dir("super_col_mig");
        let db_path = dir.join("auth.db");
        {
            let conn = Connection::open(&db_path).expect("create old db");
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE users (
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
                 INSERT INTO users VALUES ('102294', 'google', NULL, 'owner@gmail.com', 'Owner', '', NULL, 0, 1, 0, 1700000000, 1700000000);",
            )
            .expect("init legacy schema");
        }
        let db = AuthDb::open(&dir).expect("reopen with migration");
        let u = db.find_user_by_sub("102294").unwrap().unwrap();
        assert!(u.is_admin_flag);
        assert!(!u.is_super_admin_flag);

        let sa = db
            .admin_set_super_admin_flag("cli", "102294", true, 1_700_000_010)
            .expect("grant super");
        assert!(sa.is_super_admin_flag);
        assert!(sa.is_admin_flag);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
