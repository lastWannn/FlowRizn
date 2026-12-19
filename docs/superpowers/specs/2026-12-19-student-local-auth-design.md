# Desain Fitur Akun Mandiri Mahasiswa, Single-Device Session, dan Panel Admin FlowRizn

Tanggal: 19 Desember 2026
Target repo: `lastWannn/FlowRizn` (branch `rust-wasm-rebuild`, crate `flowrun-api`, `wasm_editor.html`, dan shim `rust/desktop/bridge/desktop-bridge.js`)
Lokasi arsip spec di repo setelah disetujui: `docs/superpowers/specs/2026-12-19-student-local-auth-design.md`

## 1. Tujuan & Latar Belakang (Intent & Why)

Saat ini FlowRizn Web (`https://sltwn.sbs/flowrun/`) hanya mendukung login lewat Google Sign-In. Di lingkungan perkuliahan (terutama komputer lab bersama atau browser tanpa akun Google aktif), kewajiban login Google membuat mahasiswa repot saat ingin menyimpan dan mengakses proyek flowchart mereka.

Fitur ini menambahkan sistem akun mandiri tanpa Google yang ringkas dan aman untuk mahasiswa, membatasi setiap akun agar hanya aktif di **1 perangkat pada satu waktu** (dengan dialog konfirmasi sebelum memindahkan sesi), mengirim kode pemulihan password lewat email (tidak pernah ditampilkan di layar), serta menyediakan **Panel Admin ringan di web + fallback CLI di VPS** agar dosen/admin dapat membantu reset password dan pemulihan akun.

## 2. Goals, Non-Goals, dan Anti-Goals

### Goals
- Mahasiswa dapat mendaftar sendiri dalam satu formulir ringkas (Nama Lengkap, Username/NIM, Email, Password) dan langsung masuk tanpa menunggu verifikasi inbox, lalu login memakai Username/NIM atau Email.
- Keamanan modern: hashing Argon2id untuk password dan kode OTP, token sesi 256-bit dari OS RNG (disimpan sebagai hash SHA-256), cookie `HttpOnly; SameSite=Lax; Secure`, rate-limiting persisten di SQLite yang ramah IP NAT lab kampus, serta respons anti-enumerasi akun.
- **Single-device session dengan konfirmasi:** jika akun sedang aktif di Perangkat A, login di Perangkat B meminta konfirmasi terlebih dahulu (menampilkan nama perangkat lama dan waktu terakhir aktif). Setelah dikonfirmasi, sesi Perangkat A dicabut dan Perangkat A diberitahu secara halus tanpa menghapus proyek di kanvas.
- **Lupa password via email:** kode OTP 6 digit sekali pakai (berlaku 15 menit) dikirim ke email terdaftar lewat HTTP Email API (Resend atau Brevo). Kode pemulihan tidak pernah ditampilkan di browser.
- **Panel Admin Web + CLI VPS:** admin dapat mencari akun mahasiswa, mengatur password sementara sekali tampil (wajib diganti mahasiswa saat login), memperbaiki email mahasiswa yang salah ketik, mengirim kode reset ke email, mencabut sesi aktif, dan menonaktifkan/mengaktifkan akun.
- Kompatibilitas penuh dengan akun Google yang sudah ada (migrasi otomatis satu kali dari `data/users/*.json` dan `data/sessions/*.json` ke SQLite; seluruh file proyek `.flowrun` di `data/programs/` tetap utuh).

### Non-Goals
- Aplikasi Desktop Tauri (`rust/desktop/`) **tetap offline berbasis file lokal** dan tidak memakai login cloud.
- Tidak membangun sistem kelas/LMS penuh (pengumpulan tugas, penilaian, peran asisten).
- Tidak membangun verifikasi email wajib saat pendaftaran.
- Tidak memindahkan penyimpanan file proyek `.flowrun` (`data/programs/`) ke SQLite.

### Anti-Goals (Kegagalan Meski Secara Teknis Jalan)
- Pekerjaan flowchart mahasiswa di Perangkat A hilang ketika sesi dipindahkan ke Perangkat B.
- Koneksi real-time menetap (WebSocket/SSE) menghabiskan batas `MAX_CONCURRENT_CONNS = 128` di server HTTP sinkron `flowrun-api` hingga memicu `503`.
- Mahasiswa bisa mengambil alih hak admin lewat pendaftaran lokal dengan meniru email dosen/admin.
- Satu kelas mahasiswa di lab komputer kampus (IP NAT bersama) terblokir rate-limit saat daftar atau login bersamaan.
- API key email, password, atau `pendingToken` muncul di URL, log server, argumen proses (`ps aux`), atau histori browser lab.

## 3. Batasan Teknis (Constraints)

- **Arsitektur server saat ini (`rust/crates/flowrun-api/src/main.rs`):** server HTTP sinkron berbasis `std::net::TcpListener` (1 thread per koneksi, batas `MAX_CONCURRENT_CONNS = 128`) di belakang Cloudflare + reverse proxy HTTPS.
- **Akses HTTPS keluar:** server sudah memakai `/usr/bin/curl` untuk verifikasi token Google. Memanggil HTTP Email API (Resend/Brevo) lewat port 443 menghindari blokir port SMTP (25/465/587) di VPS dan tidak memerlukan crate TLS tambahan.
- **Identitas pemilik proyek:** seluruh proyek di `data/programs/` terikat pada `user.sub` yang lolos `is_valid_sub` (huruf/angka/`-`/`_`, maks. 128 karakter). Akun lokal memakai format `local_<16-hex-acak>` agar valid dan tidak pernah bertabrakan dengan `sub` numerik Google.
- **Desktop bridge (`rust/desktop/bridge/desktop-bridge.js`):** shim `/api/auth/config` untuk desktop harus mengembalikan `localAuthEnabled: false` dan `emailResetEnabled: false` agar dialog login cloud tidak muncul di desktop offline.
- **Kompatibilitas CI (`ci.yaml`):** crate baru (`rusqlite` dengan `features = ["bundled"]`, `argon2`, `sha2`) hanya ditambahkan di `rust/crates/flowrun-api/Cargo.toml` (tidak masuk ke `flowrun-wasm`) dan harus lulus `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, serta `cargo test --workspace`.

## 4. Pendekatan yang Dipertimbangkan (Approaches)

### Penyimpanan Auth & Sesi
1. **Pendekatan A (Perluas file JSON di `data_root/` + `argon2`):** ringan tanpa kompilasi C, tetapi pencarian akun Panel Admin, rate-limit persisten, dan transaksi atomik single-device takeover harus dibangun manual lewat lock file.
2. **Pendekatan B (SQLite terembedded `rusqlite` bundled khusus auth, sesi, reset OTP, rate-limit, audit log):** transaksi `BEGIN IMMEDIATE` menjamin single-device takeover bebas race condition, constraint `UNIQUE` bawaan, pencarian Panel Admin cepat, dan siap dikembangkan lebih lanjut. File proyek `.flowrun` tetap di `data/programs/`.

**Pilihan pengguna:** **Pendekatan B (SQLite terembedded)** agar selaras dengan Panel Admin web dan siap untuk pengembangan fitur admin berikutnya.

### Deteksi Sesi Dicabut di Perangkat Lama
- **WebSocket / SSE ditolak:** akan menghabiskan batas 128 thread sinkron di `main.rs` saat 128 tab terbuka bersamaan.
- **Pilihan desain:** pengecekan ringan saat tab kembali fokus (`visibilitychange`), polling ringan tiap 45 detik selama tab aktif (`document.visibilityState === 'visible'`), serta langsung saat ada aksi API (`Simpan`, `Buka Proyek`, `Hapus`). Tidak menahan koneksi terbuka.

### Pengiriman Email Kode Pemulihan
1. **HTTP Email API Resend atau Brevo lewat HTTPS (Dipilih pengguna):** kuota gratis besar untuk skala kampus, tidak rawan blokir port SMTP VPS, dan deliverability jauh lebih baik.
2. **SMTP langsung:** rentan blokir port keluar VPS dan limit/spam Gmail.

## 5. Rincian Desain

### 5.1 Skema SQLite (`<data_root>/auth.db`)

Inisialisasi saat start dengan `PRAGMA journal_mode = WAL;`, `PRAGMA foreign_keys = ON;`, `PRAGMA busy_timeout = 5000;`, serta migrasi satu kali yang idempoten dari file lama `data/users/*.json` dan `data/sessions/*.json` (file JSON lama dibiarkan sebagai cadangan dan ditandai selesai di tabel `meta`).

1. **`meta` (`key TEXT PRIMARY KEY, value TEXT NOT NULL`):** menyimpan `schema_version` dan `json_migrated_at`.
2. **`users`:**
   - `sub TEXT PRIMARY KEY` (Google: `sub` asli; Lokal: `local_<16-hex>`)
   - `provider TEXT NOT NULL CHECK (provider IN ('local', 'google'))`
   - `username TEXT` (khusus lokal: 3-32 kar., `[a-z0-9._-]`, huruf kecil; unik lewat `CREATE UNIQUE INDEX idx_users_username ON users(username) WHERE username IS NOT NULL`)
   - `email TEXT NOT NULL` (huruf kecil; unik untuk akun lokal lewat `CREATE UNIQUE INDEX idx_users_local_email ON users(email) WHERE provider = 'local'`)
   - `name TEXT NOT NULL`
   - `picture TEXT NOT NULL DEFAULT ''`
   - `password_hash TEXT` (Argon2id PHC string untuk `provider = 'local'`, `NULL` untuk `google`)
   - `must_change_password INTEGER NOT NULL DEFAULT 0`
   - `is_admin INTEGER NOT NULL DEFAULT 0`
   - `disabled INTEGER NOT NULL DEFAULT 0`
   - `created_at INTEGER NOT NULL`
   - `last_login_at INTEGER NOT NULL`
3. **`sessions`:**
   - `token_hash TEXT PRIMARY KEY` (SHA-256 hex dari token cookie 32-byte acak)
   - `user_sub TEXT NOT NULL REFERENCES users(sub) ON DELETE CASCADE`
   - `device_label TEXT NOT NULL` (ringkasan `User-Agent`, mis. `"Chrome di Windows"`)
   - `ip_hint TEXT NOT NULL` (IP termasking untuk info ringkas & audit)
   - `created_at INTEGER NOT NULL`
   - `last_seen_at INTEGER NOT NULL`
   - `expires_at INTEGER NOT NULL` (TTL 30 hari)
   - `revoked_at INTEGER` (`NULL` jika masih aktif)
   - `revoked_reason TEXT` (`'logout'`, `'replaced_by_other_device'`, `'password_reset'`, `'admin_revoked'`, `'account_disabled'`)
   - Partial unique index: `CREATE UNIQUE INDEX idx_sessions_one_active_per_user ON sessions(user_sub) WHERE revoked_at IS NULL;` (menjamin di level database maksimal 1 sesi aktif per akun).
4. **`pending_logins`:**
   - `token_hash TEXT PRIMARY KEY` (SHA-256 dari cookie `flowrun_pending_login`)
   - `user_sub TEXT NOT NULL REFERENCES users(sub) ON DELETE CASCADE`
   - `device_label TEXT NOT NULL`
   - `ip_hint TEXT NOT NULL`
   - `created_at INTEGER NOT NULL`
   - `expires_at INTEGER NOT NULL` (TTL 120 detik)
5. **`password_reset_codes`:**
   - `id INTEGER PRIMARY KEY AUTOINCREMENT`
   - `user_sub TEXT NOT NULL REFERENCES users(sub) ON DELETE CASCADE`
   - `code_hash TEXT NOT NULL` (Argon2id hash dari kode 6 digit)
   - `attempts INTEGER NOT NULL DEFAULT 0`
   - `max_attempts INTEGER NOT NULL DEFAULT 5`
   - `created_at INTEGER NOT NULL`
   - `expires_at INTEGER NOT NULL` (TTL 15 menit)
   - `used_at INTEGER`
6. **`rate_limits`:**
   - `scope_key TEXT PRIMARY KEY`
   - `window_start INTEGER NOT NULL`
   - `count INTEGER NOT NULL`
   - `locked_until INTEGER NOT NULL DEFAULT 0`
7. **`admin_audit_log`:**
   - `id INTEGER PRIMARY KEY AUTOINCREMENT`
   - `actor_sub TEXT NOT NULL` (atau `'cli'`)
   - `target_sub TEXT NOT NULL`
   - `action TEXT NOT NULL` (`'reset_password'`, `'send_reset_email'`, `'update_email'`, `'revoke_session'`, `'set_disabled'`, `'set_admin'`)
   - `detail TEXT NOT NULL DEFAULT ''`
   - `created_at INTEGER NOT NULL`

### 5.2 Hak Akses Admin & Pencegahan Pengambilalihan Admin

Karena pendaftaran lokal tidak memakai verifikasi email, **email akun lokal yang belum diverifikasi tidak boleh otomatis mewarisi hak admin dari env var**:
- Pengguna berstatus Admin (`isAdmin === true`) jika dan hanya jika:
  1. `users.is_admin == 1` di SQLite (diberikan secara eksplisit lewat VPS CLI `flowrun-api admin grant <username_or_email>`), **ATAU**
  2. `users.provider == 'google'` **dan** `users.email` (terverifikasi Google) termasuk dalam env `FLOWRUN_ADMIN_EMAILS`.
- Tidak ada `FLOWRUN_ADMIN_USERNAMES` berbasis env var; admin lokal dibuat/diberi hak hanya lewat CLI di VPS.

### 5.3 Kontrak API HTTP & Alur Single-Device Berbasis Cookie `HttpOnly`

Semua cookie memakai `Path=/; HttpOnly; SameSite=Lax` (plus `; Secure` saat HTTPS):
- `flowrun_session`: sesi aktif (TTL 30 hari).
- `flowrun_pending_login`: token konfirmasi pindah perangkat sementara (TTL 120 detik, sekali pakai). Tidak pernah ditaruh di URL query string agar tidak bocor ke log Cloudflare, `Referer`, atau histori browser lab.

#### Publik & Auth Mahasiswa
- **`GET /api/auth/config`:** mengembalikan `googleEnabled`, `googleClientId`, `oauthRedirectEnabled`, `redirectUri`, ditambah `localAuthEnabled: true`, `emailResetEnabled: bool`, dan `inviteCodeRequired: bool` (true jika `FLOWRUN_INVITE_CODE` diisi; berlaku khusus pendaftaran akun lokal).
- **`GET /api/auth/me`:**
  - Jika `flowrun_session` aktif dan user tidak `disabled`: perbarui `last_seen_at` (dithrottle maks. 1 write tiap 60 detik), balas `200 { authenticated: true, user: { sub, username, email, name, picture, provider, isAdmin, mustChangePassword } }`.
  - Jika `flowrun_session` merujuk pada sesi yang sudah di-revoke (`revoked_at IS NOT NULL`): balas `200 { authenticated: false, revokedReason: "..." }` disertai `Set-Cookie` hapus `flowrun_session`.
  - Jika tanpa cookie atau kedaluwarsa: `200 { authenticated: false }`.
- **`POST /api/auth/register`:**
  - Input: `{ name, username, email, password, inviteCode? }`.
  - Validasi: `name` (2-80 kar.), `username` (3-32 kar., `[a-z0-9._-]`), `email` (format valid, unik di akun lokal), `password` (8-128 kar.). Jika `FLOWRUN_INVITE_CODE` diset di server, `inviteCode` wajib cocok.
  - Simpan user baru (Argon2id), buat sesi aktif, pasang cookie `flowrun_session`, balas `201 { authenticated: true, user }`.
- **`POST /api/auth/login`:**
  - Input: `{ identifier, password }` (`identifier` boleh username/NIM atau email akun lokal).
  - Cek rate-limit gagal login; verifikasi Argon2id (lakukan dummy verify jika user tidak ada agar waktu respons seragam). Jika `disabled == 1`, tolak `403`.
  - Dalam transaksi `BEGIN IMMEDIATE`:
    - Cek sesi aktif milik `user_sub` (`revoked_at IS NULL AND expires_at > now`).
    - Jika tidak ada sesi aktif, **atau** request ini sudah membawa cookie `flowrun_session` yang merupakan sesi aktif milik `user_sub` yang sama: buat/rotasi sesi baru langsung, pasang cookie `flowrun_session`, balas `200 { authenticated: true, user }`.
    - Jika ada sesi aktif di perangkat lain: buat baris `pending_logins` (TTL 120 detik), pasang cookie `flowrun_pending_login` (`HttpOnly; Max-Age=120`), balas **`409 Conflict`** dengan `{ requiresConfirmation: true, activeSession: { deviceLabel, lastSeenAt } }` (tanpa menyertakan token mentah di JSON maupun URL).
- **`POST /api/auth/google` dan `GET /auth/google/callback`:**
  - Memakai aturan single-device yang sama.
  - Pada `POST /api/auth/google`, jika ada sesi aktif lain: pasang cookie `flowrun_pending_login` dan balas `409 { requiresConfirmation: true, activeSession }`.
  - Pada `GET /auth/google/callback`, jika ada sesi aktif lain: pasang cookie `flowrun_pending_login` dan redirect ke `../../?pending_login=1` (hanya flag boolean `1`, tanpa token di URL).
- **`GET /api/auth/login/pending`:**
  - Membaca cookie `flowrun_pending_login` (dipakai setelah redirect `?pending_login=1` dari Google OAuth). Jika valid dan belum kedaluwarsa, balas `200 { pending: true, activeSession: { deviceLabel, lastSeenAt } }`; jika tidak, balas `200 { pending: false }` dan hapus cookie.
- **`POST /api/auth/login/confirm`:**
  - Membaca cookie `flowrun_pending_login`. Dalam transaksi `BEGIN IMMEDIATE`: validasi belum kedaluwarsa, hapus baris `pending_logins` (sekali pakai), tandai sesi aktif lama `revoked_at = now, revoked_reason = 'replaced_by_other_device'`, buat sesi baru, pasang `flowrun_session` baru dan hapus `flowrun_pending_login`, balas `200 { authenticated: true, user }`.
- **`POST /api/auth/login/cancel`:**
  - Menghapus baris `pending_logins` terkait cookie `flowrun_pending_login` dan menghapus cookie tersebut.
- **`POST /api/auth/change-password`:** (wajib login lokal)
  - Input: `{ currentPassword, newPassword }`. Verifikasi `currentPassword`, perbarui `password_hash`, set `must_change_password = 0`, balas `200 { ok: true }`.
  - Penegakan di server: selama `must_change_password == 1`, seluruh mutasi `/api/programs` menolak dengan `403 { error: "password_change_required" }` agar pengguna wajib mengganti password sementara terlebih dahulu.
- **`POST /api/auth/forgot-password`:**
  - Input: `{ identifier }` (username/NIM atau email lokal).
  - Jika `emailResetEnabled == false`, balas `503` dengan pesan untuk menghubungi admin/dosen.
  - Cek rate-limit kirim email; jika akun lokal valid dan tidak disabled, nonaktifkan kode lama, buat kode 6 digit dari `/dev/urandom`, simpan hash Argon2id (TTL 15 menit), kirim via Resend/Brevo.
  - **Selalu balas `200 { ok: true, message: "Jika akun terdaftar, kode reset 6 digit telah dikirim ke email terdaftar." }`** untuk mencegah enumerasi akun.
- **`POST /api/auth/reset-password`:**
  - Input: `{ identifier, code, newPassword }`.
  - Verifikasi kode pada baris aktif terakhir (`used_at IS NULL AND expires_at > now AND attempts < max_attempts`). Salah kode menambah `attempts`. Jika cocok: tandai `used_at = now`, ganti `password_hash`, set `must_change_password = 0`, cabut sesi aktif dengan `revoked_reason = 'password_reset'`, balas `200 { ok: true }`.
- **`POST /api/auth/logout`:**
  - Tandai sesi saat ini `revoked_at = now, revoked_reason = 'logout'` dan hapus cookie `flowrun_session`.

#### Endpoint Admin Web (`/api/admin/*`)
Semua endpoint `/api/admin/*` wajib sesi aktif dengan hak admin (Sesuai 5.2), selain itu `403 Forbidden`.
- **`GET /api/admin/users?q=<query>&page=<n>`:** pencarian/daftar akun (maks. 50 baris/halaman) berdasarkan username, nama, atau email, beserta info sesi aktif (`deviceLabel`, `lastSeenAt`), `provider`, `disabled`, dan `mustChangePassword`.
- **`POST /api/admin/users/<sub_id>/reset-password`:** (khusus akun `provider = 'local'`; untuk akun `google` balas `400` bahwa password dikelola Google)
  - Mode 1 (`{ mode: "temp_password", tempPassword? }`): buat password sementara 10 karakter yang mudah dibaca (tanpa `0/O/1/l/I`) jika tidak diisi manual, simpan hash Argon2id, set `must_change_password = 1`, cabut sesi aktif (`revoked_reason = 'password_reset'`), catat ke `admin_audit_log`, balas `{ ok: true, tempPassword }`.
  - Mode 2 (`{ mode: "send_email" }`): kirim kode OTP 6 digit baru ke email terdaftar user lewat Resend/Brevo dan catat ke `admin_audit_log`.
- **`PATCH /api/admin/users/<sub_id>`:**
  - Mengubah `email` (khusus `provider = 'local'`, untuk memperbaiki salah ketik email mahasiswa) dan/atau `disabled` (`true`/`false`; saat `true`, langsung cabut sesi aktif dengan `revoked_reason = 'account_disabled'`). Admin tidak boleh menonaktifkan akun dirinya sendiri. Dicatat ke `admin_audit_log`.
- **`POST /api/admin/users/<sub_id>/revoke-session`:** mencabut paksa sesi aktif user (`revoked_reason = 'admin_revoked'`).

### 5.4 Fallback CLI di VPS

Subcommand pada binary `flowrun-api` (keluar otomatis tanpa menyalakan HTTP server, membaca/menulis `auth.db` yang sama):
- `flowrun-api admin grant <username_or_email>` / `flowrun-api admin revoke <username_or_email>`
- `flowrun-api admin reset-password <username_or_email> [--password <pw>]` (cetak password sementara ke stdout, set `must_change_password = 1`, cabut sesi aktif)
- `flowrun-api admin set-email <username> <new_email>`
- `flowrun-api admin list [--query <q>]`

### 5.5 Konfigurasi & Pengiriman Email (Resend / Brevo)

Environment variable (disimpan di `EnvironmentFile=/etc/flowrun/api.env` dengan permission `0600`):
- `FLOWRUN_EMAIL_PROVIDER`: `resend` atau `brevo`
- `FLOWRUN_EMAIL_API_KEY`: API key rahasia
- `FLOWRUN_EMAIL_FROM`: pengirim terverifikasi, mis. `FlowRizn <no-reply@sltwn.sbs>`
- `FLOWRUN_ADMIN_EMAILS`: daftar email Google admin dipisah koma (opsional, khusus `provider = 'google'`)
- `FLOWRUN_INVITE_CODE`: kode kelas opsional khusus pendaftaran lokal (kosong = pendaftaran terbuka)
- `FLOWRUN_TRUSTED_IPS`: daftar IP/NAT kampus dipisah koma yang dibebaskan dari batas per-IP (opsional)
- `FLOWRUN_RL_REG_PER_IP_HOUR` (default `60`), `FLOWRUN_RL_LOGIN_FAIL_PER_IP_15M` (default `40`), `FLOWRUN_RL_RESET_PER_IP_HOUR` (default `30`)

Pengiriman memakai `/usr/bin/curl --config -` (header API key dikirim lewat stdin, **bukan argumen CLI**, agar tidak terlihat di `ps aux`), timeout 10 detik. Isi email berbahasa Indonesia ringkas berisi kode 6 digit, masa berlaku 15 menit, dan catatan keamanan.

### 5.6 Alur UI di Frontend (`wasm_editor.html`)

- **Modal Login/Daftar (`dialog.flowrun-auth-dialog`):**
  - Dua tab: **Masuk** (Username/NIM atau Email + Password + tombol *"Lupa password?"*) dan **Daftar** (Nama Lengkap + Username/NIM + Email + Password + konfirmasi Password; field Kode Kelas tampil hanya jika `authConfig.inviteCodeRequired === true`).
  - Tombol Google Sign-In tetap tampil di bawah pemisah *"atau"* bila `authConfig.googleEnabled === true`.
  - Pengecekan login saat `saveToServer` diperbarui dari `authConfig.googleEnabled` menjadi `(authConfig.localAuthEnabled || authConfig.googleEnabled)`.
- **Modal Lupa Password:** langkah 1 kirim kode ke email (jika `emailResetEnabled === true`; jika belum aktif, tampilkan instruksi menghubungi admin/dosen), langkah 2 masukkan kode 6 digit + password baru.
- **Modal Konfirmasi Pindah Perangkat:** muncul otomatis saat login mendapat `409 requiresConfirmation` atau halaman dibuka dengan `?pending_login=1` (mengambil metadata dari `GET /api/auth/login/pending`). Menampilkan nama perangkat lama dan waktu aktif terakhir, dengan tombol **Batal** (`POST /api/auth/login/cancel`) dan **Ya, Pindahkan ke Sini** (`POST /api/auth/login/confirm`).
- **Modal Wajib Ganti Password:** muncul otomatis jika `user.mustChangePassword === true`.
- **Notifikasi Sesi Dicabut di Perangkat Lama:** listener `visibilitychange` + polling 45 detik (saat tab terlihat & user login) + handler `401` pada aksi Simpan/Buka. Saat `revokedReason === 'replaced_by_other_device'`, UI keluar dari sesi dan menampilkan dialog jelas *"Sesi Anda dipindahkan ke perangkat lain. Proyek yang sedang terbuka tetap tersimpan di autosave lokal."* tanpa menyentuh kanvas atau `localStorage`.
- **Modal Panel Admin (`Kelola Akun`):** item menu di popover akun khusus `authUser.isAdmin === true`, berisi pencarian akun, tabel ringkas status perangkat aktif, dan tombol aksi per baris (Reset Password sementara / kirim email OTP, Ubah Email, Cabut Sesi, Nonaktifkan/Aktifkan). Seluruh modal mendukung mode terang, mode gelap, dan mobile.

### 5.7 Keamanan & Rate-Limiting Ramah Lab Kampus

- **Entropi kriptografis:** seluruh token sesi, `pending_login`, password sementara, dan kode OTP 6 digit wajib membaca dari `/dev/urandom` (gagal dengan `500` jika OS RNG bermasalah, tanpa fallback PRNG lemah).
- **Rate-limiting persisten di SQLite (`rate_limits`):**
  - **Per akun (ketat, melindungi tiap akun meski di IP NAT yang sama):**
    - Login gagal: maks. 5 gagal berturut-turut / akun / 15 menit (kunci sementara 15 menit; reset ke 0 saat login sukses).
    - Kirim OTP email: maks. 3 kali / akun / 15 menit.
    - Tebak OTP: maks. 5 salah per kode, lalu kode langsung hangus.
  - **Per IP (ramah lab komputer kampus dengan 30-40 PC di 1 IP NAT, bisa diatur lewat env):**
    - Login **hanya menghitung kegagalan** (login sukses tidak menambah counter IP): default maks. 40 gagal / IP / 15 menit.
    - Register: default maks. 60 akun / IP / jam.
    - Kirim OTP email: default maks. 30 permintaan / IP / jam (melindungi kuota gratis Resend/Brevo).
    - IP yang tercantum di `FLOWRUN_TRUSTED_IPS` dibebaskan dari batas per-IP (batas per-akun tetap berlaku).
- **Deteksi IP:** `CF-Connecting-IP` -> entri pertama `X-Forwarded-For` -> `peer_addr()`.
- **Pembersihan berkala:** hapus `pending_logins` kadaluarsa, `password_reset_codes` > 24 jam, dan `sessions` yang telah di-revoke > 7 hari.

### 5.8 Keputusan Desain yang Saya Tetapkan (Mohon Cek Saat Membaca)

1. **Aturan 1 perangkat berlaku untuk semua akun (lokal dan Google)** agar perilaku seragam.
2. **Keamanan hak admin:** `FLOWRUN_ADMIN_EMAILS` hanya berlaku untuk akun Google terverifikasi; admin akun lokal diberikan khusus lewat CLI VPS (`flowrun-api admin grant`) agar mahasiswa tidak bisa membajak hak admin lewat pendaftaran lokal tanpa verifikasi email.
3. **Konfirmasi pindah perangkat memakai cookie `HttpOnly` (`flowrun_pending_login`)** beserta `GET /api/auth/login/pending`, bukan token di URL query string, agar aman di komputer lab bersama.
4. **Rate-limit IP dibuat ramah lab kampus (menghitung gagal login saja dengan ambang default tinggi dan bisa diatur lewat env)** sambil menjaga batas per-akun tetap ketat.
5. **Env opsional `FLOWRUN_INVITE_CODE` berlaku khusus pendaftaran lokal** (Google Sign-In tetap terbuka seperti sekarang).
6. **Reset password di Panel Admin menyediakan dua opsi** untuk akun lokal: buat password sementara sekali tampil (wajib diganti mahasiswa saat login) atau kirim ulang OTP ke email, plus tombol ubah email jika mahasiswa salah ketik.

## 6. Yang Diserahkan ke Implementer (Left to the Builder)

- Pemecahan modul Rust di `rust/crates/flowrun-api/src/` (mis. `auth_db.rs`, `auth_http.rs`, `email.rs`, `admin_cli.rs`) agar `main.rs` tetap terstruktur.
- Detail CSS/DOM modal-modal baru selama seragam dengan gaya dialog FlowRizn saat ini (terang, gelap, mobile).
- Parser ringkas `User-Agent` menjadi label perangkat yang ramah baca (`"Chrome di Windows"`, `"Safari di iPhone"`, dll.).
- Paket unit test & integration test Rust (transaksi single-device takeover, proteksi admin takeover, rate-limit, migrasi JSON -> SQLite, alur OTP dengan mock pengirim email, dan CLI admin) serta uji E2E Playwright di browser.
