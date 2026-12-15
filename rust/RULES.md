# Migration Rules

1. Existing `.flowrun` files are compatibility inputs; never change a fixture simply to make Rust pass.
2. Every accepted statement `@type` must preserve its legacy spelling.
3. Selection and execution highlighting must not require global layout recomputation in the replacement editor.
4. Layout geometry may change; control-flow topology and executable behavior may not change without an explicit later ADR.
