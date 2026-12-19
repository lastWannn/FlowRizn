# Student Local Auth, Single-Device Session & Admin Panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add self-service student accounts (username/NIM + email + password) with Argon2id hashing, embedded SQLite auth/session storage, 1-device-per-account confirmed takeover, 6-digit email OTP password reset (Resend/Brevo), and a Web Admin panel + VPS CLI fallback to FlowRizn Web without breaking existing Google accounts, saved `.flowrun` projects, or the offline Desktop app.

**Architecture:** Extract auth persistence, crypto, rate-limiting, email sending, HTTP handlers, and CLI subcommands into four focused modules inside `rust/crates/flowrun-api/src/` (`auth_db.rs`, `email.rs`, `auth_http.rs`, `admin_cli.rs`), backed by `<data_root>/auth.db` (SQLite WAL with a partial unique index enforcing at most 1 active session per user) while leaving `.flowrun` programs in `data/programs/`. Update `wasm_editor.html` with tabbed Login/Register/Forgot-Password, `HttpOnly`-cookie-backed device takeover confirmation, kicked-out session recovery (preserving canvas & `localStorage`), forced password change, and an Admin user-management modal; keep `rust/desktop/bridge/desktop-bridge.js` strictly offline.

**Tech Stack:** Rust 2021 (`flowrun-api`), `rusqlite` (`0.32`, `features = ["bundled"]`), `argon2` (`0.5`), `sha2` (`0.10`), `/usr/bin/curl` (`--config -` stdin for Resend/Brevo HTTPS API), Vanilla JS/HTML/CSS (`wasm_editor.html`), Playwright (browser E2E verification).

**Spec:** `docs/superpowers/specs/2026-12-19-student-local-auth-design.md`

## Global Constraints

- **Crate isolation:** `rusqlite`, `argon2`, and `sha2` MUST only be added to `rust/crates/flowrun-api/Cargo.toml` (never `flowrun-wasm` or `rust/desktop`).
- **Workspace quality gates:** every task must pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` inside `rust/`.
- **Offline Desktop untouched:** `rust/desktop/bridge/desktop-bridge.js` `/api/auth/config` shim returns `localAuthEnabled: false, emailResetEnabled: false, inviteCodeRequired: false`.
- **Legacy compatibility:** existing Google accounts in `data/users/*.json` and `data/sessions/*.json` migrate once idempotently into `data/auth.db` without deleting legacy files; local `sub` format is `local_<16-hex>` (valid under `is_valid_sub`); `data/programs/*.json` storage format stays unchanged.
- **Strict secret & entropy hygiene:** all session tokens, pending-login tokens, temp passwords, and 6-digit OTPs read from `/dev/urandom` (fail hard on OS RNG error, zero weak PRNG fallback); session and pending tokens are stored as SHA-256 hex in SQLite and passed only via `HttpOnly; SameSite=Lax; Path=/` cookies (plus `; Secure` on HTTPS), never in URL query strings; email API keys pass to `/usr/bin/curl` via `--config -` stdin, never CLI args.
- **No persistent connections:** kicked-out detection uses `visibilitychange` + 45s visible-tab polling + `401` API intercept, never WebSocket/SSE (preserves `MAX_CONCURRENT_CONNS = 128`).
- **UI copy & theme:** Indonesian UI copy matching existing FlowRizn modals (`fm-head`/`fm-body`), full light mode, dark mode, and 390 px mobile responsiveness, zero em dash characters in new copy.

## Review Focus

1. **Admin takeover via unverified local signup:** a student registers locally with an email listed in `FLOWRUN_ADMIN_EMAILS` -> must receive `isAdmin: false` and `403 Forbidden` on `/api/admin/*` (pinned in Task 1 and Task 6).
2. **Campus lab shared NAT IP:** 40 successful logins from the same IP in 15 minutes must NOT trip the IP rate limit, while 5 consecutive failed logins on 1 account MUST lock that account for 15 minutes (pinned in Task 2).
3. **Concurrent single-device takeover race:** two threads confirming takeover or creating initial sessions simultaneously for the same `user_sub` must leave at most 1 row with `revoked_at IS NULL` in `sessions` (pinned in Task 2).
4. **Forced password change bypass & OTP exhaustion:** a user with `must_change_password = 1` calling `POST /api/programs` directly must get `403 { "error": "password_change_required" }`; 5 wrong OTP guesses must permanently invalidate that reset code (pinned in Task 3 and Task 5).
5. **Kicked-out student with unsaved flowchart:** when Device B takes over a session while Device A has unsaved edits on canvas, Device A must show the takeover notice and log out cleanly while keeping the edited flowchart intact on canvas and in `localStorage` autosave (pinned in Task 7).

---

## File Structure

- **Modify** `rust/crates/flowrun-api/Cargo.toml` (+ `rust/Cargo.lock`): add `rusqlite` (`bundled`), `argon2`, `sha2`.
- **Create** `rust/crates/flowrun-api/src/auth_db.rs`: SQLite init/WAL/schema, legacy JSON migration, OS RNG, Argon2id & SHA-256 helpers, user/session/pending-login/OTP/rate-limit/audit-log queries and transactions.
- **Create** `rust/crates/flowrun-api/src/email.rs`: `EmailConfig`, `EmailSender` trait, `CurlEmailSender` (Resend + Brevo via `curl --config -`), `MockEmailSender` (tests).
- **Create** `rust/crates/flowrun-api/src/admin_cli.rs`: `flowrun-api admin grant|revoke|reset-password|set-email|list` CLI subcommands.
- **Create** `rust/crates/flowrun-api/src/auth_http.rs`: all `/api/auth/*` and `/api/admin/*` HTTP handlers, Google OAuth single-device integration, User-Agent device-label parser, IP masking, cookie builders.
- **Create** `rust/crates/flowrun-api/src/lib.rs`: thin library facade exporting `auth_db`, `email`, `auth_http`, `admin_cli`, and `serve_on` so `tests/auth_integration.rs` can bind an ephemeral `127.0.0.1:0` server with `MockEmailSender`.
- **Modify** `rust/crates/flowrun-api/src/main.rs`: delegate to `lib.rs`, dispatch CLI `admin` before `TcpListener::bind`, extend `Request` (`user_agent`, `client_ip`), route `/api/auth/*` and `/api/admin/*`, guard `/api/programs*` for auth/revoked-reason/`must_change_password`, remove superseded JSON session helpers.
- **Modify** `rust/crates/flowrun-api/src/wasm_editor.html`: tabbed Login/Register/Forgot-Password modal, Device Takeover confirmation modal, Forced Password Change modal, Kicked-Out session watcher/dialog, Admin `Kelola Akun` modal, dark mode & mobile CSS.
- **Modify** `rust/desktop/bridge/desktop-bridge.js`: add `localAuthEnabled: false, emailResetEnabled: false, inviteCodeRequired: false` to `/api/auth/config` shim.
- **Create** `rust/crates/flowrun-api/tests/auth_integration.rs`: end-to-end HTTP integration tests over ephemeral local TCP port.

---

### Task 1: SQLite Auth Store, Crypto Primitives & Legacy JSON Migration

**Files:**
- Modify: `rust/crates/flowrun-api/Cargo.toml`
- Create: `rust/crates/flowrun-api/src/auth_db.rs`
- Modify: `rust/crates/flowrun-api/src/main.rs` (declare `mod auth_db;` only)

**Interfaces:**
- Consumes: `is_valid_sub` (can live in `auth_db.rs` and be re-exported to `main.rs`), `now_secs`
- Produces (all `pub(crate)` in `auth_db`):
  - `pub(crate) struct AuthDb` (`open(data_root: &Path) -> Result<Self, String>`, `migrate_legacy_json(&self, data_root: &Path) -> Result<usize, String>`)
  - `pub(crate) struct UserRecord { sub, provider, username: Option<String>, email, name, picture, must_change_password: bool, is_admin_flag: bool, disabled: bool, created_at: u64, last_login_at: u64 }`
  - `pub(crate) enum AuthError { InvalidInput(String), Conflict(String), Unauthorized(String), Forbidden(String), NotFound(String), RateLimited(u64), Internal(String) }`
  - `pub(crate) fn random_hex_strict(num_bytes: usize) -> Result<String, AuthError>`
  - `pub(crate) fn random_digits_strict(len: usize) -> Result<String, AuthError>`
  - `pub(crate) fn random_temp_password_strict(len: usize) -> Result<String, AuthError>` (unambiguous alphabet excluding `0/O/1/l/I`)
  - `pub(crate) fn sha256_hex(input: &str) -> String`
  - `pub(crate) fn hash_secret(secret: &str) -> Result<String, AuthError>` (Argon2id PHC string)
  - `pub(crate) fn verify_secret(secret: &str, phc: &str) -> bool` + `pub(crate) fn dummy_verify_secret(secret: &str)`
  - `pub(crate) fn is_effective_admin(user: &UserRecord, admin_google_emails: &[String]) -> bool`
  - `AuthDb::register_local_user(&self, name: &str, username: &str, email: &str, password: &str, now: u64) -> Result<UserRecord, AuthError>`
  - `AuthDb::authenticate_local_user(&self, identifier: &str, password: &str) -> Result<UserRecord, AuthError>`
  - `AuthDb::upsert_google_user(&self, sub: &str, email: &str, name: &str, picture: &str, now: u64) -> Result<UserRecord, AuthError>`
  - `AuthDb::find_user_by_sub(&self, sub: &str) -> Result<Option<UserRecord>, AuthError>`
  - `AuthDb::find_user_by_identifier(&self, identifier: &str) -> Result<Option<UserRecord>, AuthError>` (matches local `username`, local `email`, or Google `email` case-insensitively)

- [ ] **Step 1: Add dependencies to `rust/crates/flowrun-api/Cargo.toml`**

Add under `[dependencies]`:
- `rusqlite = { version = "0.32", features = ["bundled"] }`
- `argon2 = "0.5"`
- `sha2 = "0.10"`
Verify `rust/crates/flowrun-wasm/Cargo.toml` is unchanged.

- [ ] **Step 2: Write failing unit tests in `rust/crates/flowrun-api/src/auth_db.rs`**

Add `#[cfg(test)] mod tests` asserting:
```rust
#[test]
fn register_login_and_uniqueness_rules() {
    // Registers local user ("Budi", "2301001", "Budi@Kampus.ac.id", "rahasia123")
    // Asserts sub starts with "local_", username/email normalized lowercase, Argon2id verify works
    // Asserts login works by username ("2301001") AND by email ("budi@kampus.ac.id")
    // Asserts duplicate username (case-insensitive) and duplicate local email fail with AuthError::Conflict
    // Asserts Google user with SAME email ("budi@kampus.ac.id", sub="102294") succeeds without conflict
}

#[test]
fn unverified_local_user_cannot_inherit_env_admin() {
    // Register local user with email "dosen@kampus.ac.id"
    // Assert !is_effective_admin(&local_user, &["dosen@kampus.ac.id".to_string()])
    // Upsert Google user with email "dosen@kampus.ac.id"
    // Assert is_effective_admin(&google_user, &["dosen@kampus.ac.id".to_string()])
}

#[test]
fn migrate_legacy_json_imports_google_users_and_sessions_idempotently() {
    // Write 1 legacy data/users/102294.json and 1 non-expired data/sessions/<64-hex>.json
    // Open AuthDb, run migrate_legacy_json twice
    // Assert user exists with provider="google", session row exists with token_hash=sha256_hex(tok), legacy files untouched, second run returns Ok(0)
}
```

- [ ] **Step 3: Run tests to verify failure**

Run (on VPS in `/home/ubuntu/projects/flowrun-rust/rust`): `cargo test -p flowrun-api auth_db::tests`
Expected: FAIL (unimplemented symbols).

- [ ] **Step 4: Implement `auth_db.rs` core schema, crypto, user CRUD, and legacy migration**

Implement in `rust/crates/flowrun-api/src/auth_db.rs`:
- `AuthDb::open`: opens `<data_root>/auth.db` via `Mutex<Connection>` (or pooled per-call connection with `PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;`), creates all 7 tables (`meta`, `users`, `sessions`, `pending_logins`, `password_reset_codes`, `rate_limits`, `admin_audit_log`) and partial unique indexes `idx_users_username`, `idx_users_local_email`, and `idx_sessions_one_active_per_user` matching Spec Section 5.1.
- Strict `/dev/urandom` helper (`random_bytes_strict`) returning `AuthError::Internal` if OS RNG fails (never falls back to PRNG).
- Argon2id (`Argon2::default()` with random 16-byte OS salt) for `hash_secret`, constant-time `verify_secret`, and `dummy_verify_secret` on missing local users so login timing stays uniform.
- Validation rules from Spec Section 5.3: `name` trimmed 2..=80 chars, `username` 3..=32 ASCII `[a-z0-9._-]`, `email` basic RFC-style shape (`local@domain.tld`, <= 254 chars, no whitespace), `password` 8..=128 chars.
- `is_effective_admin`: `user.is_admin_flag || (user.provider == "google" && admin_google_emails.iter().any(|e| e.eq_ignore_ascii_case(&user.email)))`.
- `migrate_legacy_json`: skips if `meta.key = 'json_migrated_at'` exists; imports `data/users/*.json` as `provider='google'` and active `data/sessions/*.json` (keeping only newest unexpired session per user so `idx_sessions_one_active_per_user` holds), then records `json_migrated_at`.

- [ ] **Step 5: Run tests and clippy to verify pass**

Run: `cargo test -p flowrun-api auth_db::tests && cargo clippy -p flowrun-api --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 6: Commit**

```bash
git add rust/Cargo.lock rust/crates/flowrun-api/Cargo.toml rust/crates/flowrun-api/src/auth_db.rs rust/crates/flowrun-api/src/main.rs
git commit -m "feat(auth): add SQLite auth store, Argon2id crypto, and legacy JSON migration"
```

---

### Task 2: Single-Device Sessions, Pending Takeover & Campus-Lab Rate-Limiter

**Files:**
- Modify: `rust/crates/flowrun-api/src/auth_db.rs`

**Interfaces:**
- Consumes: `AuthDb`, `UserRecord`, `AuthError`, `random_hex_strict`, `sha256_hex` from Task 1
- Produces (all `pub(crate)` in `auth_db`):
  - `pub(crate) const SESSION_TTL_SECS: u64 = 30 * 24 * 3600;`
  - `pub(crate) const PENDING_LOGIN_TTL_SECS: u64 = 120;`
  - `pub(crate) struct ActiveSessionInfo { pub device_label: String, pub last_seen_at: u64 }`
  - `pub(crate) enum LoginOutcome { Authenticated { session_token: String, user: UserRecord }, NeedsConfirmation { pending_token: String, active_session: ActiveSessionInfo } }`
  - `pub(crate) enum SessionLookup { Active(UserRecord), Revoked { reason: String }, None }`
  - `pub(crate) struct RateLimitConfig { pub trusted_ips: Vec<String>, pub reg_per_ip_hour: u32, pub login_fail_per_ip_15m: u32, pub reset_per_ip_hour: u32 }` (`from_env()`)
  - `pub(crate) enum RateLimitBucket { RegisterIp, LoginFailIp, LoginFailAccount, ResetIp, ResetAccount }`
  - `AuthDb::begin_login_session(&self, user: &UserRecord, current_cookie_token: Option<&str>, device_label: &str, ip_hint: &str, now: u64) -> Result<LoginOutcome, AuthError>`
  - `AuthDb::inspect_pending_login(&self, pending_token: &str, now: u64) -> Result<Option<ActiveSessionInfo>, AuthError>`
  - `AuthDb::confirm_pending_login(&self, pending_token: &str, now: u64) -> Result<(String, UserRecord), AuthError>`
  - `AuthDb::cancel_pending_login(&self, pending_token: &str) -> Result<(), AuthError>`
  - `AuthDb::load_session(&self, raw_token: &str, now: u64) -> Result<SessionLookup, AuthError>`
  - `AuthDb::revoke_session_by_token(&self, raw_token: &str, reason: &str, now: u64) -> Result<(), AuthError>`
  - `AuthDb::revoke_all_user_sessions(&self, user_sub: &str, reason: &str, now: u64) -> Result<(), AuthError>`
  - `AuthDb::check_rate_limit(&self, bucket: RateLimitBucket, key: &str, cfg: &RateLimitConfig, now: u64) -> Result<(), AuthError>`
  - `AuthDb::record_rate_limit_hit(&self, bucket: RateLimitBucket, key: &str, cfg: &RateLimitConfig, now: u64) -> Result<(), AuthError>`
  - `AuthDb::clear_rate_limit(&self, bucket: RateLimitBucket, key: &str) -> Result<(), AuthError>`
  - `AuthDb::cleanup_expired(&self, now: u64) -> Result<(), AuthError>`

- [ ] **Step 1: Write failing unit tests in `auth_db.rs`**

Add tests asserting:
```rust
#[test]
fn single_device_takeover_confirm_and_revoked_reason() {
    // Device A logs in -> Authenticated { tok_a }
    // Same Device A re-logs in passing current_cookie_token=Some(&tok_a) -> Authenticated { tok_a2 } (no 409)
    // Device B logs in (no cookie) -> NeedsConfirmation { pending_token, active_session }
    // inspect_pending_login returns Some(active_session); expired pending_token returns None
    // confirm_pending_login -> returns (tok_b, user); second confirm with same pending_token fails Unauthorized
    // load_session(&tok_a2) -> SessionLookup::Revoked { reason: "replaced_by_other_device" }
    // load_session(&tok_b) -> SessionLookup::Active(user)
}

#[test]
fn concurrent_takeover_leaves_exactly_one_active_session() {
    // Spawn 2 threads sharing AuthDb on same temp file; both call begin_login_session / confirm_pending_login concurrently
    // Query COUNT(*) FROM sessions WHERE user_sub=? AND revoked_at IS NULL -> assert == 1
}

#[test]
fn lab_nat_rate_limit_allows_40_successes_but_locks_account_after_5_failures() {
    // Default RateLimitConfig (login_fail_per_ip_15m=40, reg_per_ip_hour=60)
    // Successful logins never call record_rate_limit_hit -> 40 logins from 1 IP all pass check_rate_limit
    // 5 failures on LoginFailAccount("local_1") -> 6th check returns AuthError::RateLimited(_)
    // clear_rate_limit(LoginFailAccount, "local_1") unlocks immediately
    // Trusted IP in cfg.trusted_ips bypasses LoginFailIp and RegisterIp, but NOT LoginFailAccount
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p flowrun-api auth_db::tests`
Expected: FAIL.

- [ ] **Step 3: Implement session state machine, rate-limiter, and cleanup in `auth_db.rs`**

Implement:
- `begin_login_session` and `confirm_pending_login` inside SQLite `BEGIN IMMEDIATE` transactions (revoking any expired active row first so `idx_sessions_one_active_per_user` never blocks a stale session).
- `load_session`: rejects invalid token format (`len != 64 || !is_ascii_hexdigit`), looks up `sha256_hex(raw_token)`, checks `revoked_at` (returns `SessionLookup::Revoked { reason }`), checks `expires_at <= now` or `user.disabled` (returns `Revoked` with `'account_disabled'` when disabled, or `None` when expired), and throttles `UPDATE sessions SET last_seen_at = ?` to at most once every 60 seconds.
- `RateLimitConfig::from_env()` reading `FLOWRUN_TRUSTED_IPS`, `FLOWRUN_RL_REG_PER_IP_HOUR` (60), `FLOWRUN_RL_LOGIN_FAIL_PER_IP_15M` (40), `FLOWRUN_RL_RESET_PER_IP_HOUR` (30); account limits hardcoded per spec (5 login failures / 15m -> 15m lock; 3 reset emails / 15m).
- `cleanup_expired`: deletes expired `pending_logins`, `password_reset_codes` older than 24h, and `sessions` with `revoked_at < now - 7*86400`.

- [ ] **Step 4: Run tests and clippy to verify pass**

Run: `cargo test -p flowrun-api auth_db::tests && cargo clippy -p flowrun-api --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/flowrun-api/src/auth_db.rs
git commit -m "feat(auth): implement single-device sessions, pending takeover, and SQLite rate-limiting"
```

---

### Task 3: Password Reset OTP, Admin DB Operations & HTTP Email Sender

**Files:**
- Modify: `rust/crates/flowrun-api/src/auth_db.rs`
- Create: `rust/crates/flowrun-api/src/email.rs`
- Modify: `rust/crates/flowrun-api/src/main.rs` (declare `mod email;`)

**Interfaces:**
- Consumes: `AuthDb`, `UserRecord`, `AuthError`, `hash_secret`, `verify_secret`, `random_digits_strict`, `random_temp_password_strict` from Task 1-2
- Produces:
  - In `auth_db.rs`:
    - `pub(crate) struct AdminUserSummary { pub user: UserRecord, pub active_session: Option<ActiveSessionInfo> }`
    - `AuthDb::change_password(&self, user_sub: &str, current_password: &str, new_password: &str, now: u64) -> Result<(), AuthError>`
    - `AuthDb::create_password_reset_code(&self, identifier: &str, now: u64) -> Result<Option<(UserRecord, String)>, AuthError>` (returns `None` if user not found, disabled, or `provider != "local"`; invalidates prior unused codes; 6-digit OTP, 15m TTL)
    - `AuthDb::create_password_reset_code_for_sub(&self, user_sub: &str, now: u64) -> Result<(UserRecord, String), AuthError>` (used by admin `send_email` mode; rejects non-local or disabled users)
    - `AuthDb::consume_password_reset_code(&self, identifier: &str, code: &str, new_password: &str, now: u64) -> Result<(), AuthError>` (max 5 attempts, updates password, clears `must_change_password`, revokes all sessions with `password_reset`)
    - `AuthDb::admin_list_users(&self, query: &str, page: u32, per_page: u32, now: u64) -> Result<(Vec<AdminUserSummary>, u64), AuthError>`
    - `AuthDb::admin_reset_temp_password(&self, actor_sub: &str, target_sub: &str, custom_password: Option<&str>, now: u64) -> Result<String, AuthError>` (local-only, sets `must_change_password = 1`, revokes sessions, logs audit)
    - `AuthDb::admin_update_user(&self, actor_sub: &str, target_sub: &str, new_email: Option<&str>, disabled: Option<bool>, now: u64) -> Result<UserRecord, AuthError>` (rejects self-disable, rejects email change on Google users, revokes session when disabled, logs audit)
    - `AuthDb::admin_set_admin_flag(&self, actor_sub: &str, identifier: &str, is_admin: bool, now: u64) -> Result<UserRecord, AuthError>`
    - `AuthDb::admin_revoke_user_session(&self, actor_sub: &str, target_sub: &str, now: u64) -> Result<(), AuthError>`
    - `AuthDb::record_audit(&self, actor_sub: &str, target_sub: &str, action: &str, detail: &str, now: u64) -> Result<(), AuthError>`
  - In `email.rs`:
    - `pub(crate) enum EmailProvider { Resend, Brevo }`
    - `pub(crate) struct EmailConfig { pub provider: EmailProvider, pub api_key: String, pub from: String }` (`from_env() -> Option<Self>`)
    - `pub(crate) trait EmailSender: Send + Sync { fn send_reset_otp(&self, to_email: &str, recipient_name: &str, code: &str) -> Result<(), String>; }`
    - `pub(crate) struct CurlEmailSender { cfg: EmailConfig }` (`build_curl_config_and_payload(...)` testable helper)

- [ ] **Step 1: Write failing unit tests in `auth_db.rs` and `email.rs`**

Add tests asserting:
```rust
#[test]
fn otp_reset_enforces_5_attempt_cap_single_use_and_revokes_sessions() {
    // Create local user + active session + create_password_reset_code -> 6 ASCII digits
    // 4 wrong guesses fail Unauthorized; 5th wrong guess fails and marks code exhausted
    // Creating a new code invalidates older codes; correct guess updates password, revokes active session ("password_reset"), and second reuse fails
}

#[test]
fn admin_operations_enforce_guards_and_write_audit_log() {
    // admin_reset_temp_password on local user -> returns 10-char password without 0/O/1/l/I, sets must_change_password=true, revokes session, writes audit row
    // admin_reset_temp_password on Google user -> returns AuthError::InvalidInput
    // admin_update_user self-disable (actor_sub == target_sub && disabled == Some(true)) -> returns AuthError::InvalidInput
    // admin_update_user email edit on Google user -> returns AuthError::InvalidInput
}

#[test]
fn curl_email_builder_puts_api_key_in_stdin_config_not_cli_args() {
    // Test both EmailProvider::Resend and EmailProvider::Brevo payload/header generation
    // Assert Resend targets https://api.resend.com/emails with Authorization: Bearer <key> inside config string
    // Assert Brevo targets https://api.brevo.com/v3/smtp/email with api-key: <key> inside config string
    // Assert email body includes the 6-digit code and 15-minute expiry in Indonesian, without em dashes
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p flowrun-api auth_db::tests && cargo test -p flowrun-api email::tests`
Expected: FAIL.

- [ ] **Step 3: Implement OTP, admin DB methods, and `email.rs`**

Implement:
- `auth_db.rs` methods listed in Interfaces with strict `BEGIN IMMEDIATE` transactions on `consume_password_reset_code` and admin mutations.
- `email.rs`: `CurlEmailSender::send_reset_otp` invokes `/usr/bin/curl -sS --fail-with-body --max-time 10 --config -` and writes the `url`, `request = "POST"`, `header` (escaping `"` and `\`), and `data-raw` JSON payload to `curl`'s stdin so `FLOWRUN_EMAIL_API_KEY` never appears in `ps aux`.

- [ ] **Step 4: Run tests and clippy to verify pass**

Run: `cargo test -p flowrun-api && cargo clippy -p flowrun-api --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/flowrun-api/src/auth_db.rs rust/crates/flowrun-api/src/email.rs rust/crates/flowrun-api/src/main.rs
git commit -m "feat(auth): add OTP password reset, admin DB operations, and HTTPS email sender"
```

---

### Task 4: VPS Admin CLI Subcommands

**Files:**
- Create: `rust/crates/flowrun-api/src/admin_cli.rs`
- Modify: `rust/crates/flowrun-api/src/main.rs:119-140` (dispatch `admin_cli::try_run` before `TcpListener::bind`)

**Interfaces:**
- Consumes: `AuthDb`, `admin_set_admin_flag`, `admin_reset_temp_password`, `admin_update_user`, `admin_list_users`, `find_user_by_identifier` from Task 1-3
- Produces:
  - `pub(crate) fn try_run(args: &[String], data_root: &Path) -> Option<Result<String, String>>` (returns `None` when `args.get(1) != Some("admin")`; otherwise executes the subcommand and returns printable output or error message; `main()` prints and exits `0` or `1` without starting HTTP server)

- [ ] **Step 1: Write failing unit tests in `admin_cli.rs`**

Add tests asserting:
```rust
#[test]
fn cli_admin_subcommands_grant_reset_email_and_list() {
    // Register local user "2301099" ("old@kampus.ac.id") in temp data_root
    // try_run(["flowrun-api", "admin", "grant", "2301099"]) -> Ok, user.is_admin_flag == true
    // try_run(["flowrun-api", "admin", "revoke", "2301099"]) -> Ok, user.is_admin_flag == false
    // try_run(["flowrun-api", "admin", "set-email", "2301099", "new@kampus.ac.id"]) -> Ok, user.email == "new@kampus.ac.id"
    // try_run(["flowrun-api", "admin", "reset-password", "2301099"]) -> Ok(output containing 10-char temp password), must_change_password == true
    // try_run(["flowrun-api", "admin", "list", "--query", "2301099"]) -> Ok(output containing "2301099" and "new@kampus.ac.id")
    // Verify admin_audit_log rows exist with actor_sub == "cli"
    // try_run(["flowrun-api"]) -> None (normal server boot unaffected)
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p flowrun-api admin_cli::tests`
Expected: FAIL.

- [ ] **Step 3: Implement `admin_cli.rs` and wire into `main.rs`**

Implement all 5 subcommands from Spec Section 5.4 (`grant`, `revoke`, `reset-password [--password <pw>]`, `set-email <username> <new_email>`, `list [--query <q>]`), plus a usage message on unknown flags. In `main.rs`, run `admin_cli::try_run(&args, &data_root())` at the very start of `main()`.

- [ ] **Step 4: Run tests and clippy to verify pass**

Run: `cargo test -p flowrun-api && cargo clippy -p flowrun-api --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/flowrun-api/src/admin_cli.rs rust/crates/flowrun-api/src/main.rs
git commit -m "feat(auth): add VPS admin CLI subcommands for grant, reset-password, email, and list"
```

---

### Task 5: HTTP Auth, Single-Device Cookie Flow & Program Guards

**Files:**
- Create: `rust/crates/flowrun-api/src/auth_http.rs`
- Create: `rust/crates/flowrun-api/src/lib.rs` (exposes `serve_on` + auth modules for integration testing)
- Modify: `rust/crates/flowrun-api/src/main.rs` (`Request` header parsing, shared `AuthDb` init + startup legacy migration, route wiring for `/api/auth/*`, `/auth/google/callback`, and `/api/programs*`)
- Create: `rust/crates/flowrun-api/tests/auth_integration.rs`

**Interfaces:**
- Consumes: `AuthDb`, `LoginOutcome`, `SessionLookup`, `RateLimitConfig`, `EmailSender`, `CurlEmailSender` from Tasks 1-3
- Produces (in `auth_http.rs`):
  - `pub(crate) const PENDING_COOKIE_NAME: &str = "flowrun_pending_login";`
  - `pub(crate) fn parse_device_label(ua: &str) -> String` (maps UA to concise Indonesian label, e.g. `"Chrome di Windows"`, `"Safari di iPhone"`, `"Perangkat tidak dikenal"`)
  - `pub(crate) fn mask_ip(ip: &str) -> String` (IPv4 `/24` masking e.g. `103.10.20.x`, IPv6 prefix masking)
  - `pub(crate) fn handle_auth_route(stream: &mut TcpStream, req: &Request, ctx: &AuthContext) -> Option<std::io::Result<()>>` covering:
    - `GET /api/auth/config`
    - `GET /api/auth/me`
    - `POST /api/auth/register`
    - `POST /api/auth/login`
    - `GET /api/auth/login/pending`
    - `POST /api/auth/login/confirm`
    - `POST /api/auth/login/cancel`
    - `POST /api/auth/change-password`
    - `POST /api/auth/forgot-password`
    - `POST /api/auth/reset-password`
    - `POST /api/auth/logout`
    - `POST /api/auth/google`
    - `GET /auth/google/callback` (sets `flowrun_pending_login` `HttpOnly` cookie and redirects to `../../?pending_login=1` on active-session conflict, never putting any token in URL)
  - `pub(crate) fn resolve_request_session(req: &Request, ctx: &AuthContext) -> SessionLookup` (used by `/api/programs*` handlers)

- [ ] **Step 1: Write failing integration tests in `rust/crates/flowrun-api/tests/auth_integration.rs`**

Add integration tests spinning up `flowrun-api` (or calling the HTTP server helper bound to `127.0.0.1:0` with a temp `FLOWRUN_DATA_DIR`) asserting:
1. `register -> /api/auth/me` returns `201` + `HttpOnly` cookie, `isAdmin: false`, `mustChangePassword: false`.
2. Second client `POST /api/auth/login` while Device A is active -> returns `409 Conflict` with `requiresConfirmation: true`, `activeSession.deviceLabel`, `Set-Cookie: flowrun_pending_login=...; HttpOnly`, and NO raw token in JSON body!
3. `GET /api/auth/login/pending` with `flowrun_pending_login` cookie returns `pending: true` + `activeSession`.
4. `POST /api/auth/login/confirm` with `flowrun_pending_login` cookie sets new `flowrun_session` cookie and clears `flowrun_pending_login`; Device A calling `GET /api/auth/me` OR `POST /api/programs` immediately gets `revokedReason: "replaced_by_other_device"` + `Max-Age=0` clear cookie.
5. `POST /api/auth/login/cancel` clears pending login so a subsequent confirm fails with `401`.
6. User with `must_change_password = 1` calling `POST /api/programs` gets `403 { "error": "password_change_required" }`; after `POST /api/auth/change-password`, `POST /api/programs` returns `200/201`.
7. `POST /api/auth/forgot-password` returns `200` with identical generic message for both existing and nonexistent identifiers (when email enabled) or `503` when email env is unset.
8. `FLOWRUN_INVITE_CODE` env gates `POST /api/auth/register` (`400/403` when missing/wrong, `201` when matching).

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p flowrun-api --test auth_integration`
Expected: FAIL.

- [ ] **Step 3: Implement `auth_http.rs` and wire into `main.rs`**

- Extend `Request` in `main.rs` with `user_agent: String` and `client_ip: String` (`CF-Connecting-IP` -> first `X-Forwarded-For` -> `stream.peer_addr()`).
- Initialize global/shared `AuthDb` at startup (calling `migrate_legacy_json(&data_root())` once) and run periodic `cleanup_expired` every 10 minutes (throttled via `AtomicU64`).
- Update `GET /api/programs`, `POST /api/programs`, `PUT/PATCH/DELETE /api/programs/<id>` to use `resolve_request_session`:
  - On `SessionLookup::Revoked { reason }`: respond `401 Unauthorized` with `{ "error": "session_revoked", "revokedReason": reason }` + clear session cookie header.
  - On `SessionLookup::Active(user)` with `user.must_change_password` on mutating endpoints (`POST`/`PUT`/`PATCH`/`DELETE`): respond `403 Forbidden` with `{ "error": "password_change_required", "message": "Ganti password sementara Anda terlebih dahulu." }`.
  - Local auth is always enabled (`localAuthEnabled: true`), so `POST /api/programs` requires login even when Google OAuth is not configured.
- Remove old `create_session_in` / `load_session_in` JSON file helpers and update existing `main.rs` unit tests to use `AuthDb`.

- [ ] **Step 4: Run full workspace tests and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/flowrun-api/src/auth_http.rs rust/crates/flowrun-api/src/main.rs rust/crates/flowrun-api/tests/auth_integration.rs
git commit -m "feat(auth): wire HTTP auth endpoints, single-device cookie confirmation, and program guards"
```

---

### Task 6: HTTP Admin Panel Endpoints (`/api/admin/*`)

**Files:**
- Modify: `rust/crates/flowrun-api/src/auth_http.rs`
- Modify: `rust/crates/flowrun-api/src/main.rs` (route `/api/admin/*`)
- Modify: `rust/crates/flowrun-api/tests/auth_integration.rs`

**Interfaces:**
- **Consumes:** `AuthDb` admin methods (`admin_list_users`, `admin_reset_temp_password`, `create_password_reset_code_for_sub`, `admin_update_user`, `admin_revoke_user_session`, `record_audit`) from Task 3, `is_effective_admin` (Task 1), `EmailSender` (Task 3), `resolve_request_session` (Task 5)
- Produces (in `auth_http.rs`):
  - `pub(crate) fn handle_admin_route(stream: &mut TcpStream, req: &Request, ctx: &AuthContext) -> Option<std::io::Result<()>>` covering:
    - `GET /api/admin/users?q=&page=` (paginated, max 50/page)
    - `POST /api/admin/users/<sub_id>/reset-password` (`mode: "temp_password"` | `"send_email"`)
    - `PATCH /api/admin/users/<sub_id>` (`email?`, `disabled?`)
    - `POST /api/admin/users/<sub_id>/revoke-session`

- [ ] **Step 1: Write failing integration tests in `tests/auth_integration.rs`**

Add tests asserting:
1. Unauthenticated request to `GET /api/admin/users` -> `401`.
2. Normal student account -> `403`.
3. Local account registered with an email matching `FLOWRUN_ADMIN_EMAILS` -> `403` (anti-takeover check!).
4. CLI-granted local admin -> `GET /api/admin/users?q=budi` returns `200` with student row + active device info.
5. Admin `POST /api/admin/users/<student_sub>/reset-password` with `{ "mode": "temp_password" }` -> returns `200 { ok: true, tempPassword }`, revokes student's active session (`revokedReason: "password_reset"`), and student can log in with `tempPassword` and gets `mustChangePassword: true`.
6. Admin `PATCH /api/admin/users/<student_sub>` updates email and `disabled: true` (revokes session with `account_disabled`); admin attempting to disable self returns `400`; admin attempting temp-password reset on a Google user returns `400`.
7. Admin `POST /api/admin/users/<student_sub>/revoke-session` revokes active session with `admin_revoked`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p flowrun-api --test auth_integration`
Expected: FAIL.

- [ ] **Step 3: Implement `handle_admin_route` in `auth_http.rs` and wire into `main.rs`**

Enforce `resolve_request_session` -> `Active(u)` -> `!u.must_change_password` -> `is_effective_admin(&u, &ctx.admin_google_emails)`. Parse `<sub_id>` with `is_valid_sub`. Return clean JSON error codes (`400`/`403`/`404`/`409`/`503`).

- [ ] **Step 4: Run full workspace tests and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/flowrun-api/src/auth_http.rs rust/crates/flowrun-api/src/main.rs rust/crates/flowrun-api/tests/auth_integration.rs
git commit -m "feat(admin): add authenticated HTTP endpoints for user search, password reset, and session control"
```

---

### Task 7: Frontend Auth Modals, Device-Takeover UX, Kicked-Out Guard & Desktop Bridge

**Files:**
- Modify: `rust/crates/flowrun-api/src/wasm_editor.html` (CSS around `.auth-modal-box`, JS auth section around L8850-9060 & boot L10783-10800)
- Modify: `rust/desktop/bridge/desktop-bridge.js` (`/api/auth/config` shim around L37-43)

**Interfaces:**
- Consumes: HTTP endpoints from Task 5 (`/api/auth/config`, `/api/auth/me`, `/api/auth/register`, `/api/auth/login`, `/api/auth/login/pending`, `/api/auth/login/confirm`, `/api/auth/login/cancel`, `/api/auth/change-password`, `/api/auth/forgot-password`, `/api/auth/reset-password`, `/api/auth/logout`, `/api/auth/google`)
- Produces (frontend functions in `wasm_editor.html` used by Task 8):
  - `openAuthDialog(opts)` (tabs: `Masuk`, `Daftar`, plus `Lupa password?` view)
  - `openPendingTakeoverDialog(activeSession)`
  - `openForceChangePasswordDialog()`
  - `handleSessionRevoked(reason)` (logs out UI without clearing canvas or `localStorage`, opens clear notice modal)
  - `formatRelativeTimeId(unixSecs)` (concise Indonesian relative time, e.g. `"baru saja"`, `"3 menit lalu"`)
  - `authUser` object containing `{ sub, username, email, name, picture, provider, isAdmin, mustChangePassword }`

- [ ] **Step 1: Update `rust/desktop/bridge/desktop-bridge.js` offline shim**

Update `/api/auth/config` shim response to include:
```js
localAuthEnabled: false,
emailResetEnabled: false,
inviteCodeRequired: false,
```
so Desktop remains 100% offline.

- [ ] **Step 2: Implement Frontend Auth, Takeover, Forced Password Change, and Kicked-Out Watcher in `wasm_editor.html`**

Implement using FlowRizn's existing `fm-head`/`fm-body` modal styling (supporting `body.dark` / `[data-theme="dark"]` and `@media (max-width: 600px)`):
- **Auth Dialog (`dialog.flowrun-auth-dialog`):**
  - Tab **Masuk:** Username/NIM atau Email + Password + tombol submit + link *"Lupa password?"*.
  - Tab **Daftar:** Nama Lengkap, Username/NIM, Email, Password, Konfirmasi Password, plus field Kode Kelas only when `authConfig.inviteCodeRequired === true`.
  - Pemisah *"atau"* + tombol Google Sign-In rendered below ONLY when `authConfig.googleEnabled === true`.
  - View **Lupa Password:** if `authConfig.emailResetEnabled`: Step 1 input Username/Email -> `POST /api/auth/forgot-password`; Step 2 input Kode 6 digit + Password Baru -> `POST /api/auth/reset-password`. If `!authConfig.emailResetEnabled`: clear note to contact admin/dosen.
- **Konfirmasi Pindah Perangkat:**
  - Triggered on `409 { requiresConfirmation: true, activeSession }` from local login or Google login, OR at boot when URL has `?pending_login=1` (strips param via `history.replaceState` and fetches `GET /api/auth/login/pending`).
  - Shows `activeSession.deviceLabel` + `formatRelativeTimeId(activeSession.lastSeenAt)`.
  - Buttons: **Batal** (`POST /api/auth/login/cancel`) and **Ya, Pindahkan ke Sini** (`POST /api/auth/login/confirm`).
- **Wajib Ganti Password:**
  - Triggered after login or boot whenever `authUser && authUser.mustChangePassword` (blocks dismissal until `POST /api/auth/change-password` succeeds or user clicks Keluar). Also add **Ganti Password** item to account popover for `provider === 'local'`.
- **Kicked-Out Watcher (Perangkat Lama):**
  - When `!IS_DESKTOP && authUser`: poll `GET /api/auth/me` every 45s while `document.visibilityState === 'visible'` AND on `visibilitychange` when becoming visible.
  - Also inspect `401` responses in `saveToServer`, `openLibraryDialog('saved')`, and project patch/delete for `data.revokedReason`.
  - `handleSessionRevoked(reason)`: sets `authUser = null`, re-renders auth button, leaves canvas and `localStorage` autosave 100% untouched, and shows a clear modal explaining the reason (for `'replaced_by_other_device'`: *"Sesi Anda dipindahkan ke perangkat lain. Proyek yang sedang terbuka tetap tersimpan di autosave lokal."* with **Masuk Lagi** and **Tutup**).
- Update `saveToServer` auth guard from `authConfig.googleEnabled` to `(authConfig.localAuthEnabled || authConfig.googleEnabled)`.

- [ ] **Step 3: Write and run Playwright E2E test for Auth, Takeover & Unsaved Canvas Preservation**

Run headless Playwright against a local test instance of `flowrun-api` verifying:
1. Context A registers student account, edits flowchart on canvas (unsaved change).
2. Context B logs into same account -> sees Konfirmasi Pindah Perangkat modal showing Context A's device label -> clicks **Ya, Pindahkan ke Sini** -> Context B is logged in.
3. Context A triggers tab focus / Save -> sees *"Sesi Anda dipindahkan ke perangkat lain"* modal -> **unsaved node edit on Context A's canvas & `localStorage` is still present**!
4. Light mode, dark mode, and 390 px mobile viewport have zero horizontal overflow and zero console/page errors.

- [ ] **Step 4: Run `cargo test -p flowrun-api` and `cargo fmt --check`**

Run: `cargo fmt --all -- --check && cargo test -p flowrun-api`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/flowrun-api/src/wasm_editor.html rust/desktop/bridge/desktop-bridge.js
git commit -m "feat(ui): add local auth modals, single-device takeover confirmation, and kicked-out guard"
```

---

### Task 8: Frontend Admin Panel Modal & Full Verification

**Files:**
- Modify: `rust/crates/flowrun-api/src/wasm_editor.html` (popover menu item + `<dialog class="flowrun-modal wide flowrun-admin-dialog">` + JS/CSS)

**Interfaces:**
- Consumes: Task 6 `/api/admin/*` endpoints, Task 7 `authUser.isAdmin`, `formatRelativeTimeId`, modal CSS classes
- Produces: `openAdminDialog()` accessible from account popover ONLY when `authUser && authUser.isAdmin === true`

- [ ] **Step 1: Add Admin modal and account popover entry in `wasm_editor.html`**

- Add `<dialog class="flowrun-modal wide flowrun-admin-dialog"></dialog>` next to `dialog.flowrun-auth-dialog`.
- In `openAccountPopover()`: if `authUser.isAdmin`, append button **Kelola Akun (Admin)** (`admin_panel_settings` icon) opening `openAdminDialog()`.
- Inside `openAdminDialog()`:
  - Search input (debounced 250 ms) calling `GET /api/admin/users?q=...&page=...` + pagination (`Sebelumnya` / `Berikutnya`).
  - Responsive list/table showing Nama, Username/NIM, Email, Provider badge (`Lokal` / `Google`), status aktif (`deviceLabel` + waktu aktif / `Nonaktif` / `Wajib ganti password`).
  - Per-row actions (using custom in-modal confirmation, zero native browser `confirm()`/`prompt()`):
    - **Reset Password** (khusus `provider === 'local'`): modal pilihan **Buat Password Sementara** (menampilkan password 1x + tombol Salin) atau **Kirim Kode ke Email** (aktif jika `authConfig.emailResetEnabled`).
    - **Ubah Email** (khusus `provider === 'local'`): input email baru -> `PATCH /api/admin/users/<sub_id>`.
    - **Keluarkan Sesi** (jika sedang ada sesi aktif) -> `POST /api/admin/users/<sub_id>/revoke-session`.
    - **Nonaktifkan / Aktifkan** (disabled untuk akun admin sendiri) -> `PATCH /api/admin/users/<sub_id>`.
  - Full light mode, dark mode, and 390 px mobile styling.

- [ ] **Step 2: Run full Playwright E2E test covering Admin Panel + Forced Password Change + Dark/Mobile**

Verify via Playwright against local `flowrun-api`:
1. Normal student popover does NOT show `Kelola Akun (Admin)`.
2. CLI-granted admin logs in -> opens `Kelola Akun (Admin)` -> searches student -> clicks **Reset Password (Password Sementara)** -> copies temp password.
3. Student logs in with temp password -> Wajib Ganti Password modal appears automatically -> sets new password -> can save project to cloud.
4. Admin edits student email and clicks **Keluarkan Sesi** -> verifies updates reflect cleanly.
5. Light mode, dark mode, and 390 px mobile screenshots of Login/Daftar, Konfirmasi Pindah Perangkat, and Panel Admin show clean alignment, readable contrast, and zero overflow / zero console errors.

- [ ] **Step 3: Run full release-grade verification suite**

Run inside `/home/ubuntu/projects/flowrun-rust/rust`:
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p flowrun-wasm --release --target wasm32-unknown-unknown
cargo build -p flowrun-api --release
```
Expected: All commands exit 0 with zero warnings and all tests passing.

- [ ] **Step 4: Commit**

```bash
git add rust/crates/flowrun-api/src/wasm_editor.html
git commit -m "feat(ui): add Web Admin panel modal for student account search and password reset"
```
