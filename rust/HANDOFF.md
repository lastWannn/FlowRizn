# Handoff

Current wave: foundation.

Claimed units: U1 `.flowrun` AST/JSON compatibility, U5 stable diagram graph model, U7 WASM API.

Current deliverable: a Rust workspace with native AST validation, a sample legacy `.flowrun` fixture, topology extraction, and a browser-facing WASM API. Before marking these units done, run `cargo fmt --check`, `cargo test`, and `cargo build -p flowrun-wasm --target wasm32-unknown-unknown`; commit and push the verified result.

Next unit: U2 expression lexer/parser. First construct Scala-vs-Rust expression fixtures, including precedence, strings, arrays, booleans, and FlowRun predefined functions.

Do not begin UI replacement before U2–U4 establish execution compatibility.

## rust-anything status (verified this session)

- CLI installed: `npm install -g rust-anything` → v6.1.0 (`~/.npm-global/bin/rust-anything`). `cargo install rust-anything` was killed at 280s (exit 143), npm prebuilt binary used instead.
- `rust-anything doctor`: cargo/node/python3/cc/java/javac/php/wasm32 all ok; added `rustfmt` + `clippy`; remaining gaps are optional (go, ruby, kotlinc, dotnet, pwsh, swiftc, sandbox bwrap, Android SDK).
- `rust-anything analyze .` misreads the repo as TypeScript: it only indexes `demo/**/vendor` and `docs/static/**` JavaScript, 3 units, `ready: 0`, `blocked: 2`, `loc 114387`. It does not see the Scala sources at all. Evidence recorded in `rust/analyze.json`. This confirms ADR-003: no auto-bridge for the FlowRun original; `record`/`bridge` can only be applied to a supported-language slice (candidate: the compiled bundle loaded under Node for expression-parser characterization in U2).

## Hosting (moved off the default VPS)

The working copy now lives on the HK VPS at `~/projects/flowrun-rust` (user `ubuntu`, tailnet `100.106.128.9`, ssh alias `hk`). The copy on the default VPS was deleted to free disk; GitHub remains the source of truth (`origin` = `lastWannn/flowrun-rust`).

From the default VPS: `fr` opens a shell in `rust/`, `fr cargo test` runs a command remotely, `fr push "msg"` commits and pushes. Toolchain on HK: rustup 1.100.1 + rustfmt/clippy + wasm32-unknown-unknown, verified `cargo fmt --check`, `cargo test`, `cargo build -p flowrun-wasm --target wasm32-unknown-unknown`.
