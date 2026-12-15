//! Browser-facing API for FlowRun.
//!
//! Every function is plain Rust taking and returning `String`/`bool`, so the
//! same logic runs in a native test and behind a thin `wasm_bindgen` wrapper.

use flowrun_core::Program;
use flowrun_layout::diagram;
use flowrun_layout::dot::generate;
use flowrun_layout::FlowRunTheme;

/// Validate a `.flowrun` document and return its name and node count.
pub fn program_summary(json: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    let nodes: usize = program
        .all_functions()
        .iter()
        .map(|f| diagram(f).nodes.len())
        .sum();
    Ok(format!(
        "{}|{}|{}|{}",
        program.name, program.version, program.revision, nodes
    ))
}

/// Load a project and return its normalised JSON (ids validated, defaults filled).
pub fn normalise(json: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    program.to_json().map_err(|e| e.to_string())
}

/// Render the flowchart DOT for one function (`main` when `raw_id` is empty).
///
/// This is what the editor will hand to `d3-graphviz`; the geometry is ours, so
/// a re-render never triggers a global `neato` re-layout.
pub fn render_dot(json: &str, raw_id: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    let wanted = if raw_id.is_empty() { "main" } else { raw_id };
    let function = program
        .function(wanted)
        .ok_or_else(|| format!("no function '{wanted}' in this project"))?;
    Ok(generate(function, &FlowRunTheme::default()))
}

/// Names of every function in the project, `main` first, comma separated.
pub fn function_names(json: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    Ok(program
        .all_functions()
        .iter()
        .map(|f| f.raw_id.as_str())
        .collect::<Vec<_>>()
        .join(","))
}

#[cfg(target_arch = "wasm32")]
mod bindings {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn program_summary(json: &str) -> Result<String, JsValue> {
        super::program_summary(json).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn normalise(json: &str) -> Result<String, JsValue> {
        super::normalise(json).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn render_dot(json: &str, raw_id: &str) -> Result<String, JsValue> {
        super::render_dot(json, raw_id).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn function_names(json: &str) -> Result<String, JsValue> {
        super::function_names(json).map_err(|e| JsValue::from_str(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIB: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");

    #[test]
    fn summarises_the_fixture() {
        let out = program_summary(FIB).expect("valid project");
        assert_eq!(out, "Fibonacci 10 - FlowRun + Rust|0.3|1|13");
    }

    #[test]
    fn rejects_duplicate_ids() {
        let bad = FIB.replace("\"id_comment\"", "\"id_begin\"");
        assert!(program_summary(&bad)
            .unwrap_err()
            .contains("Duplicate statement id"));
    }

    #[test]
    fn renders_the_fixture_flowchart() {
        let dot = render_dot(FIB, "").expect("renders main");
        assert!(dot.starts_with("digraph {"));
        assert!(dot.contains("id_begin [id=\"id_begin#Begin\""));
        assert!(dot.contains("id_for:w -> false_dummy_up_id_for"));
        assert!(dot.trim_end().ends_with('}'));
    }

    #[test]
    fn reports_unknown_functions() {
        let err = render_dot(FIB, "nope").unwrap_err();
        assert!(err.contains("no function 'nope'"));
        assert_eq!(function_names(FIB).expect("names"), "main");
    }
}
