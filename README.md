<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/branding/flowrizn-lockup-dark.png">
    <img src="assets/branding/flowrizn-lockup-light.png" alt="FlowRizn" width="420">
  </picture>
</p>

# FlowRizn

Editor & interpreter flowchart berbasis Rust + WebAssembly — turunan (derivative) dari [FlowRun](https://github.com/sacode387/FlowRun) karya SaCode, kompatibel dengan format `.flowrun`.

## Features

- **Rust + WebAssembly runtime** (`flowrun-wasm`): parses, validates, lays out, debugs, runs, and generates code directly in the browser or desktop with full `.flowrun` JSON v0.3 compatibility.
- **Interactive Flowchart Editor**: dark/light themes, responsive desktop & mobile tabs, static linter, expression/struct autocomplete, fit-width zoom, and step/breakpoint debugging with live variable inspection.
- **Rich Language & Data Structures**:
  - Primitives (`Integer`, `Real`, `String`, `Boolean`), 1D arrays, 2D matrices, and user-defined `struct` types (constructors, nested fields, array fields).
  - Dynamic `<vector>` operations, `Stack`, `Queue`, `Map`, `<ctime>` benchmarking helpers, and math/string standard library builtins.
- **13-Language Code Generation** (`flowrun-codegen`): Java, JavaScript, Python, Scala, C#, C++ (modern C++17 `g++`-verified), C, Kotlin, PHP, Swift, Ruby, Go, and Node.js.
- **Zero-dependency HTTP Server** (`flowrun-api`): serves the WASM editor at `/`, static precompressed assets (`/wasm/*`), program execution/codegen APIs (`/api/run`, `/api/codegen`), saved/shared programs (`/api/programs`), and optional Google OAuth login.
- **Offline Desktop App** (`rust/desktop`): native Tauri 2 desktop application (**FlowRizn**) for Windows (and Linux) with local `.flowrun` file workflows, recent files, native export dialogs, file associations, and automatic updates.

## Aplikasi Desktop

**FlowRizn** tersedia sebagai aplikasi desktop offline berbasis **Tauri 2** (menggunakan WebView2 bawaan Windows, ukuran installer ringan).

### Unduh & Instalasi (Windows)

1. Buka halaman [GitHub Releases](https://github.com/lastWannn/FlowRizn/releases) dan unduh installer terbaru (`FlowRizn_*_x64-setup.exe` atau `FlowRizn_*_x64_en-US.msi`).
2. **WebView2 otomatis**: installer menyertakan bootstrapper Microsoft Edge WebView2 dan akan memasangnya otomatis bila belum ada di Windows (butuh koneksi internet saat instalasi).
3. **Catatan upgrade dari FlowRun 0.1.0**: karena identitas aplikasi berubah dari `FlowRun` (`sbs.sltwn.flowrun`) menjadi `FlowRizn` (`sbs.sltwn.flowrizn`), versi FlowRizn akan terpasang berdampingan. Silakan *uninstall* versi lama **FlowRun 0.1.0** jika sebelumnya sudah terpasang.
4. **Catatan Windows SmartScreen**: karena installer belum menggunakan sertifikat *code signing*, Windows dapat menampilkan peringatan *"Windows protected your PC"*. Klik **More info** → **Run anyway** untuk melanjutkan.
5. Mode desktop bekerja **100% offline** dan berbasis file `.flowrun` lokal (`Ctrl+N` Baru, `Ctrl+O` Buka, `Ctrl+S` Simpan, `Ctrl+Shift+S` Simpan Sebagai, `Ctrl+E` Ekspor, serta klik ganda / drag-and-drop file `.flowrun`).

### Pembaruan Otomatis (Auto-Update)

Saat dijalankan, aplikasi memeriksa pembaruan secara otomatis di latar belakang dari `latest.json` pada GitHub Releases terbaru. Jika versi baru tersedia, muncul dialog konfirmasi untuk mengunduh dan memasang pembaruan secara otomatis.

### Build Aplikasi Desktop dari Source

```bash
cd rust/desktop
npx --yes @tauri-apps/cli@2 build
```

Prasyarat tambahan untuk build di **Linux (Ubuntu/Debian)**:

```bash
sudo apt-get update && sudo apt-get install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Prasyarat di **Windows**: Rust MSVC toolchain, Visual Studio Build Tools (C++), Node.js, dan Microsoft Edge WebView2.

## Workspace Layout

```text
rust/
├── Cargo.toml
├── crates/
│   ├── flowrun-core/     # .flowrun AST, lexer, expression parser, evaluator, interpreter, debugger, builtins
│   ├── flowrun-codegen/  # 13-language source code generators + parity & g++ compile tests
│   ├── flowrun-layout/   # Flowchart graph model, geometry, themes, and DOT emitter
│   ├── flowrun-model/    # Document state, editing operations, undo/redo history
│   ├── flowrun-examples/ # 11 built-in example templates shared by web & desktop
│   ├── flowrun-wasm/     # wasm-bindgen browser bindings
│   └── flowrun-api/      # Standalone HTTP API server + embedded WASM editor UI
└── desktop/              # Standalone Tauri 2 desktop application workspace (FlowRizn)
```

Legacy upstream Scala.js reference sources (`editor/`, `interpreter/`, `demo/`) remain in the repository for parity reference only and are not used by the Rust runtime.

## Quick Start

### Prerequisites
- Rust toolchain (`rustc`, `cargo`, `rustfmt`, `clippy`)
- `wasm32-unknown-unknown` target + `wasm-bindgen-cli` (only if rebuilding browser WASM assets)
- `g++` (used by `flowrun-codegen` integration test `cpp_compile_check`)

### Test & Lint

```bash
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Build WASM Bundle

```bash
cd rust
cargo build -p flowrun-wasm --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir ../docs/static/wasm \
  target/wasm32-unknown-unknown/release/flowrun_wasm.wasm
```

### Run the Server

```bash
cd rust
cargo build -p flowrun-api --release
FLOWRUN_API_ADDR=0.0.0.0:8088 FLOWRUN_REPO=.. ./target/release/flowrun-api
```

Open `http://127.0.0.1:8088/` in your browser.

## Code Signing Policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

> **Status:** application to the SignPath Foundation open source program is pending. Windows releases up to and including `desktop-v0.2.3` are **not** code-signed yet.

### What is signed
- FlowRizn Desktop for Windows: the application binary (`flowrun-desktop.exe`), the NSIS installer (`FlowRizn_<version>_x64-setup.exe`) and the MSI installer (`FlowRizn_<version>_x64_en-US.msi`).
- All signed artifacts are built exclusively by the public GitHub Actions workflow [`.github/workflows/desktop-release.yaml`](.github/workflows/desktop-release.yaml) from `desktop-v*` tags of this repository. Nothing is built or signed on a developer machine.

### Team roles
- **Committers and reviewers:** [Wann (@lastWannn)](https://github.com/lastWannn). Contributions from outside the team are submitted as pull requests and reviewed before being merged.
- **Approvers:** [Wann (@lastWannn)](https://github.com/lastWannn). Every signing request for a release must be manually approved.
- All team members use multi-factor authentication for GitHub and SignPath.

### Privacy policy
FlowRizn Desktop does not collect telemetry, analytics or personal data, and never uploads your programs or files. It only uses the network in the following cases:
- **Update check:** at startup the app downloads `latest.json` from this repository's GitHub Releases (`github.com`) to see whether a newer version exists. An update is downloaded and installed only after you confirm it.
- **Links you click:** links such as the project website or repository open in your default web browser.

The separate web version at <https://sltwn.sbs/flowrun/> offers an optional Google sign-in that is used only to save and share projects on that server.

## Atribusi & Lisensi

- **Lisensi proyek**: [Apache License 2.0](LICENSE) — ported and extended from [sacode387/FlowRun](https://github.com/sacode387/FlowRun) (Copyright 2021 SaCode / Sakib Hadžiavdić).
- **Pemberitahuan turunan**: lihat [NOTICE](NOTICE).
- **Lisensi pustaka pihak ketiga**: lihat [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
