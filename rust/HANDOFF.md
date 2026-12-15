# Handoff

Current wave: foundation, U1–U4 landed.

Claimed units: U1 `.flowrun` AST/JSON compatibility, U5 stable diagram graph model, U7 WASM API.

## Last verified state (this session)

Everything below ran on the HK VPS (`ssh hk`, `~/projects/flowrun-rust/rust`), rustc 1.100.1, wasm32 target installed:

```
cargo fmt --all -- --check                              # clean
cargo test --workspace                                  # 48 + 10 + 10 + 1 + 2 passed, 0 failed
cargo clippy --workspace --all-targets -- -D warnings    # clean
cargo build -p flowrun-wasm --release --target wasm32-unknown-unknown
                                                        # flowrun_wasm.wasm, 371 957 bytes
```

Committed on branch `rust-wasm-rebuild`: the expression/evaluator/interpreter
wave, then the U4 behaviour suite that hardened it.

## What the core crate now contains

- `ast.rs` — serde AST for `.flowrun` v0.3 with duplicate-id rejection (U1).
- `lexer.rs`, `expression.rs` — tokenizer and recursive-descent expression parser
  matching the Scala grammar shape (`Expression`/`BoolOrComparison`/…/`Atom`),
  with a pre-scan nesting guard so hostile input errors instead of overflowing
  the stack (U2).
- `value.rs`, `symbol_table.rs`, `builtins.rs`, `evaluator.rs` — `RunVal` port,
  scoped symbol table with parent-chain lookup, the 19 predefined functions, and
  arithmetic/comparison promotion rules (U3).
- `interpreter.rs` — statement walker for every `@type`, plus the async edge:
  `RunOutcome::NeedsInput` + `Interpreter::resume_with_input`, which replays
  `main` from the top with answers memoised (the Scala editor's `readInput()`
  semantics).
- `flowrun-layout` — topology extraction with stable AST ids (U5).
- `flowrun-wasm` — `program_summary`/`normalise` over plain `String` APIs with a
  `#[cfg(target_arch = "wasm32")]` wrapper (U7).

## Recorded-behaviour notes worth keeping

- The Fibonacci fixture marks every value `Output` as `newline: true`, so the
  compatible output is one value per line. An earlier expectation of a single
  space-joined line was wrong and was corrected against the fixture itself.
- User functions called from a `Call` statement forward their `Output` to the
  real host; the pure expression path keeps a sink because it has no host.
- `randomInt` uses a seeded LCG so recorded runs reproduce (`Rng::new(seed)`).

## Bugs the U4 suite caught (keep these fixed)

- `eval_parsed` used to return only the first user-function call's value, so
  `n * fact(n - 1)` evaluated to the inner answer. It now resolves calls one at
  a time and substitutes each resolved call atom back into a cloned AST
  (`Expression::replace_atom_with_value`).
- Resuming after `readInput()` replayed `main` and re-emitted the Output lines
  already printed. `Interpreter` now suppresses Output until the resumed Input
  statement is reached.

## Next unit

U5 is claimed but only topology extraction exists: add diagram graph tests over
the fixture (node ids, edge order, nested blocks) to make it provable. U6
(incremental layout and viewport rendering) stays blocked until a renderer
decision in `MAP.md` open questions is made. U7 needs a browser smoke test of
the wasm exports (native tests already cover the same functions).

Do not begin UI replacement before U6 and U7 have their own acceptance evidence.

## Hosting

The working copy lives on the HK VPS at `~/projects/flowrun-rust` (user `ubuntu`,
tailnet `100.106.128.9`, ssh alias `hk`). GitHub `origin` = `lastWannn/flowrun-rust`
is the source of truth; branch `rust-wasm-rebuild`. From another host, do not build
here: the older cargo on the default VPS cannot read the version-4 `Cargo.lock`
(`requires -Znext-lockfile-bump`), which is a toolchain mismatch, not a corrupt lock.
