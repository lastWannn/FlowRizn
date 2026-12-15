//! Browser-facing API for FlowRun.
//!
//! Every function is plain Rust taking and returning `String`/`bool`, so the
//! same logic runs in a native test and behind a thin `wasm_bindgen` wrapper.

use flowrun_codegen::Language as CodeLang;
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
/// This is what the editor hands to `d3-graphviz`; the geometry is ours, so a
/// re-render never triggers a global `neato` re-layout.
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

/// Generate source code for one language (`config.lang` spelling).
///
/// `golang` and `nodejs` are accepted even though the editor does not list them,
/// matching the upstream generators that exist but are commented out.
pub fn generate_code(json: &str, lang: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    let language = match CodeLang::from_name(lang) {
        Some(l) => l,
        None => match lang {
            "nodejs" => CodeLang::NodeJs,
            "golang" => CodeLang::Golang,
            _ => return Err(format!("unknown language '{lang}'")),
        },
    };
    flowrun_codegen::generate(&program, language)
        .map(|res| res.text())
        .map_err(|e| e.to_string())
}

/// Languages the editor offers, comma separated.
pub fn languages() -> String {
    CodeLang::EDITOR
        .iter()
        .map(|l| l.name())
        .collect::<Vec<_>>()
        .join(",")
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

    #[wasm_bindgen]
    pub fn generate_code(json: &str, lang: &str) -> Result<String, JsValue> {
        super::generate_code(json, lang).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn languages() -> String {
        super::languages()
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

    #[test]
    fn generates_code_through_the_browser_api() {
        let java = generate_code(FIB, "java").expect("java");
        assert!(java.contains("public class"));
        assert!(java.contains("System.out.println"));
        let python = generate_code(FIB, "python").expect("python");
        assert!(python.contains("print("));
    }

    #[test]
    fn accepts_the_unlisted_languages() {
        assert!(generate_code(FIB, "nodejs").is_ok());
        assert!(generate_code(FIB, "golang").is_ok());
    }

    #[test]
    fn rejects_unknown_languages() {
        let err = generate_code(FIB, "brainfuck").unwrap_err();
        assert!(err.contains("unknown language"));
    }

    #[test]
    fn lists_the_editor_languages() {
        let langs = languages();
        assert!(langs.starts_with("java,"));
        assert!(langs.contains("python"));
        assert!(!langs.contains("golang"));
    }
}
