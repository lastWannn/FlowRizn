# FlowRun Rust Migration Map

## Goal

Replace the Scala/Scala.js FlowRun runtime and editor incrementally with a Rust/WASM implementation while preserving `.flowrun` JSON compatibility. The performance objective is to remove global Graphviz/SVG re-layout from common editor interactions and enable incremental, viewport-aware rendering for large diagrams.

## Baseline

- Original: Scala 3 + Scala.js; browser renderer is `d3-graphviz` using Graphviz `neato`.
- Original reference branch: `rust-codegen` (commit `aa710a7`).
- Rust migration branch: `rust-wasm-rebuild`.
- Migration root: `rust/`.

## Units

| Unit | State | Owner | Paths | Acceptance evidence |
|---|---|---|---|---|
| U1: `.flowrun` AST and JSON compatibility | done | Hermes | `rust/crates/flowrun-core/`, `rust/fixtures/` | `cargo test`; fixture loads and runs, duplicate ids rejected |
| U2: expression lexer/parser | done | Hermes | `rust/crates/flowrun-core/` | 19 parser tests: precedence, strings, arrays, matrices, booleans, builtins, nesting guard |
| U3: interpreter values and scalar statements | done | Hermes | `rust/crates/flowrun-core/` | value/promotion/error-wording tests + scalar statement suite in `tests/interpreter.rs` |
| U4: control flow, functions, arrays and matrices | done | Hermes | `rust/crates/flowrun-core/` | 10 `.flowrun` behaviour tests: loops, early return, recursion, arrays/matrices, sequential input, error paths |
| U5: stable diagram graph model | done | Hermes | `rust/crates/flowrun-layout/` | `diagram()` graph + `dot::generate` port of `formatgen`; 10 geometry/insertion-target tests over the fixture and a 85-node sort project |
| U5b: source-code generation | done | Hermes | `rust/crates/flowrun-codegen/` | 13 generators ported from `codegen/`; 7 structural tests; every generated program executed in its real runtime |
| U6: incremental layout and viewport renderer | open | — | `rust/crates/flowrun-layout/`, future web UI | interaction benchmark versus Graphviz |
| U7: WASM browser API | claimed | Hermes | `rust/crates/flowrun-wasm/` | native tests + `wasm32` build; `render_dot` exported, browser smoke test still missing |
| U8: Rust editor UI and project import/export | open | — | future `rust/web/` | load/edit/save existing fixture |

## Open questions

- UI framework: keep a minimal JS/TypeScript shell around Rust/WASM or use a Rust UI framework.
- Large-graph renderer: Canvas/WebGL, SVG virtualization, or hybrid.
- Exact compatibility bar for legacy layout geometry: semantic graph and behavior are required; pixel-identical Graphviz coordinates are out of scope.

## Out of scope in first wave

- Automatic source-code porting from Scala: rust-anything does not advertise Scala as an auto-bridge language.
- Replacing all FlowRun code generators before the interpreter and browser core are complete.
