# Architecture Decisions

## ADR-001: Preserve `.flowrun` version 0.3 as the initial interchange format
Status: accepted

Context: Existing users have `.flowrun` documents created by the Scala editor. The Rust rewrite must load those projects before it can replace the editor.

Decision: Implement a serde AST that accepts the existing root fields, statement `@type` discriminators, legacy `lengthValue`, and current `lengthValue1`/`lengthValue2` fields. Reject duplicate node IDs explicitly.

Consequences: The Rust model uses Rust naming internally but serde aliases maintain the legacy wire format. Format changes require a later versioned migration.

## ADR-002: Separate FlowRun core, diagram model, and browser bindings
Status: accepted

Context: The original browser editor couples Graphviz rendering to Scala.js state. That forces full re-layouts for many operations.

Decision: Keep pure project logic in `flowrun-core`, derive diagram topology in `flowrun-layout`, and expose browser entry points only from `flowrun-wasm`.

Consequences: Native tests can validate parser/interpreter/layout logic without a browser. The future renderer can change without modifying file compatibility or execution semantics.

## ADR-003: Treat the Scala implementation as behavior reference during migration
Status: accepted

Context: Rust Anything supports migration discipline but does not advertise Scala/Scala.js as an auto-bridge language.

Decision: Use original fixtures, original editor runs, and later recorded operation/output cases as the reference. Port by feature slice rather than attempting mechanical source conversion.

Consequences: Each Rust unit requires explicit compatibility fixtures and a measured check before it is marked done.
