# FlowRun (Rust + WebAssembly)

A fast, self-contained Rust + WebAssembly port and extension of [FlowRun](https://github.com/sacode387/FlowRun) — visual flowcharts you can build, debug, run in the browser, and export to 13 programming languages.

## Features

- **Rust + WebAssembly runtime** (`flowrun-wasm`): parses, validates, lays out, debugs, runs, and generates code directly in the browser with full `.flowrun` JSON v0.3 compatibility.
- **Interactive Flowchart Editor**: dark/light themes, responsive desktop & mobile tabs, static linter, expression/struct autocomplete, fit-width zoom, and step/breakpoint debugging with live variable inspection.
- **Rich Language & Data Structures**:
  - Primitives (`Integer`, `Real`, `String`, `Boolean`), 1D arrays, 2D matrices, and user-defined `struct` types (constructors, nested fields, array fields).
  - Dynamic `<vector>` operations, `Stack`, `Queue`, `Map`, `<ctime>` benchmarking helpers, and math/string standard library builtins.
- **13-Language Code Generation** (`flowrun-codegen`): Java, JavaScript, Python, Scala, C#, C++ (modern C++17 `g++`-verified), C, Kotlin, PHP, Swift, Ruby, Go, and Node.js.
- **Zero-dependency HTTP Server** (`flowrun-api`): serves the WASM editor at `/`, static precompressed assets (`/wasm/*`), program execution/codegen APIs (`/api/run`, `/api/codegen`), saved/shared programs (`/api/programs`), and optional Google OAuth login.

## Workspace Layout

```text
rust/
├── Cargo.toml
└── crates/
    ├── flowrun-core/     # .flowrun AST, lexer, expression parser, evaluator, interpreter, debugger, builtins
    ├── flowrun-codegen/  # 13-language source code generators + parity & g++ compile tests
    ├── flowrun-layout/   # Flowchart graph model, geometry, themes, and DOT emitter
    ├── flowrun-model/    # Document state, editing operations, undo/redo history
    ├── flowrun-wasm/     # wasm-bindgen browser bindings
    └── flowrun-api/      # Standalone HTTP API server + embedded WASM editor UI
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

## License

[Apache 2.0](LICENSE) — ported and extended from [sacode387/FlowRun](https://github.com/sacode387/FlowRun).
