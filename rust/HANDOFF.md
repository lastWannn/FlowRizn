# Handoff

Current wave: foundation, U1–U5 plus source-code generation landed.

Claimed units: U1 `.flowrun` AST/JSON compatibility, U5 stable diagram graph model,
U7 WASM API. U5 is now done: `flowrun-layout` emits the same DOT the Scala editor
renders, so the geometry (and therefore every edge's edit target) is testable
without a browser.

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
- `flowrun-codegen` — the 13 code generators, one `Brace` spec each plus a
  shared expression walker and the line/statement attribution the editor's code
  panel uses to highlight the executing statement.
- `flowrun-layout` — topology extraction with stable AST ids, plus the DOT
  generator ported from `formatgen` (`geometry`, `choice`, `theme`, `dot`):
  fixed `pos` cells, compact choice lanes/forks, `id="<stmt>@<block>"` on every
  edge. `dot::generate` is what the editor will feed to `d3-graphviz`.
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

## U5 acceptance evidence (this wave)

```
cargo test --workspace     # 49 + 10 + 10 + 10 + 4 passed, 0 failed
cargo clippy --workspace --all-targets -- -D warnings   # clean
neato -n2 -Tplain <fixture dot>   # 13 nodes, main column centred,
                                  # loop body offset +1.25in, no overlaps
neato -n2 -Tplain <sort project>  # 85 nodes, 9 columns, 0 overlaps
```

`rust/crates/flowrun-layout/examples/dump_dot.rs` renders any `.flowrun` file to
DOT (`cargo run -p flowrun-layout --example dump_dot -- file.flowrun`), which is
how the two renders above were produced.

## Bugs this wave caught (keep these fixed)

- `.flowrun` files exported by the editor spell array types as the Scala enum case
  (`"IntegerArray"`), not `"Integer[]"`. `ExpressionType` now parses both and
  serialises the case name, so a real project (Bubble/Selection sort) loads.
- Graphviz reads `pos` in inches in the browser but the `neato` CLI treats it as
  points; a CLI preview needs `x*72` or it renders as an unreadable sliver. Never
  "fix" the emitted DOT to make the CLI happy.

## U5b acceptance evidence (code generation)

`flowrun-codegen` ports all 13 generators from `codegen/`, including the two
upstream keeps commented out (`golang`, `nodejs`). The editor's 11 are what
`Language::EDITOR` lists; `.flowrun`'s `config.lang` resolves through
`Language::from_name`.

```
cargo test --workspace       # 49 + 10 + 10 + 10 + 7 + 8 + 7 passed, 0 failed
cargo clippy --workspace --all-targets -- -D warnings   # clean
cargo build -p flowrun-wasm --release --target wasm32-unknown-unknown
                             # flowrun_wasm.wasm, 855 803 bytes

cargo run -p flowrun-codegen --example dump_all > /tmp/codegen_out.txt
python3 crates/flowrun-codegen/verify_runtime.py
                             # 9/9 runtimes print 0 1 1 2 3 5 8 13 21 34:
                             # java javascript python c c++ php ruby nodejs golang
```

`verify_runtime.py` compiles and runs each generated program in its real
runtime and compares stdout with the interpreter's own output. Swift, Kotlin,
Scala and C# are generated and structurally tested but not executed: no
toolchain on this host.

## Upstream bugs fixed while porting (do not regress)

- C emitted `printf(expr)` with no format string, which does not compile.
  `output_line_typed` now derives `%s` / `%d` / `%lf` from the expression.
- C and PHP dropped the `newline` flag, concatenating all output into one line.
- Ruby used `}` to close blocks (`end` required), emitted `=begin` mid-line
  (must be column 0), and used Swift's `stride(...)` for loops.
- `next` is a Ruby keyword while FlowRun allows it as a variable; `var_name`
  escapes reserved words per language.
- Go's generator was written against Scala syntax (`var name Type = v` loops
  with `<-`/`to`/`by`, `Math.*`, missing imports). Rewritten to valid Go.
- PHP statements emitted bare names while expressions emitted `$name`.

## Next unit

U7 needs a browser smoke test of the wasm exports (`render_dot`,
`program_summary`, `normalise`, `function_names`; native tests already cover the
same functions). U6 (incremental layout and viewport rendering) stays blocked
until a renderer decision in `MAP.md` open questions is made.

Do not begin UI replacement before U6 and U7 have their own acceptance evidence.

## Hosting

The working copy lives on the HK VPS at `~/projects/flowrun-rust` (user `ubuntu`,
tailnet `100.106.128.9`, ssh alias `hk`). GitHub `origin` = `lastWannn/FlowRizn` (renamed from `flowrun-rust`)
is the source of truth; branch `rust-wasm-rebuild`. From another host, do not build
here: the older cargo on the default VPS cannot read the version-4 `Cargo.lock`
(`requires -Znext-lockfile-bump`), which is a toolchain mismatch, not a corrupt lock.
