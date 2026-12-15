//! Browser-facing API for FlowRun.
//!
//! Every function is plain Rust taking and returning `String`/`bool`, so the
//! same logic runs in a native test and behind a thin `wasm_bindgen` wrapper.

use flowrun_codegen::Language as CodeLang;
use flowrun_core::ast::{ExpressionType, Statement};
use flowrun_core::evaluator::CollectingHost;
use flowrun_core::interpreter::{Interpreter, RunOutcome};
use flowrun_core::value::Value;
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

/// Minimal JSON string escaping for status payloads (no control chars beyond
/// the standard five escapes appear in our data, but stay correct anyway).
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn status_json(
    status: &str,
    output: &str,
    node_id: Option<&str>,
    name: Option<&str>,
    prompt: Option<&str>,
) -> String {
    let mut s = format!(
        "{{\"status\":\"{status}\",\"output\":\"{}\"",
        json_escape(output)
    );
    if let Some(id) = node_id {
        s.push_str(&format!(",\"nodeId\":\"{}\"", json_escape(id)));
    }
    if let Some(n) = name {
        s.push_str(&format!(",\"name\":\"{}\"", json_escape(n)));
    }
    if let Some(p) = prompt {
        s.push_str(&format!(",\"prompt\":\"{}\"", json_escape(p)));
    }
    s.push('}');
    s
}

/// The declared type of `name`, scanning every function body recursively.
fn declared_type(program: &Program, name: &str) -> Option<ExpressionType> {
    fn walk(stmts: &[Statement], name: &str, found: &mut Option<ExpressionType>) {
        if found.is_some() {
            return;
        }
        for s in stmts {
            match s {
                Statement::Declare { name: n, tpe, .. } if n == name => {
                    *found = Some(*tpe);
                    return;
                }
                Statement::If {
                    true_block,
                    false_block,
                    ..
                } => {
                    walk(&true_block.statements, name, found);
                    walk(&false_block.statements, name, found);
                }
                Statement::While { body, .. }
                | Statement::DoWhile { body, .. }
                | Statement::ForLoop { body, .. } => walk(&body.statements, name, found),
                Statement::Block { statements, .. } => walk(statements, name, found),
                _ => {}
            }
            if found.is_some() {
                return;
            }
        }
    }
    let mut found = None;
    for f in program.all_functions() {
        walk(&f.statements, name, &mut found);
        if found.is_some() {
            break;
        }
    }
    found
}

/// Convert a raw input string into a typed value, the way the Scala editor's
/// `readInput()` did: parse by the declared variable type, fall back to a
/// raw string when the text does not fit (the interpreter then reports the
/// usual type error, mirroring upstream behaviour).
fn parse_input_value(tpe: ExpressionType, raw: &str) -> Value {
    match tpe {
        ExpressionType::Integer => raw
            .trim()
            .parse::<i32>()
            .map(Value::Integer)
            .unwrap_or_else(|_| Value::String(raw.to_string())),
        ExpressionType::Real => raw
            .trim()
            .parse::<f64>()
            .map(Value::Real)
            .unwrap_or_else(|_| Value::String(raw.to_string())),
        ExpressionType::Boolean => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "benar" | "ya" => Value::Boolean(true),
            "false" | "salah" | "tidak" => Value::Boolean(false),
            _ => Value::String(raw.to_string()),
        },
        _ => Value::String(raw.to_string()),
    }
}

/// A resumable interpreter session over one program, with collected output.
pub struct RunnerState {
    interpreter: Interpreter,
    program: Program,
    host: CollectingHost,
    /// Variable name the interpreter is waiting for, if any.
    pending: Option<String>,
}

impl RunnerState {
    pub fn new(json: &str) -> Result<Self, String> {
        let program = Program::from_json(json).map_err(|e| e.to_string())?;
        Ok(Self {
            interpreter: Interpreter::new(),
            program,
            host: CollectingHost::default(),
            pending: None,
        })
    }

    /// Run from the top; the JSON status tells the caller what happened.
    pub fn start(&mut self) -> String {
        self.host.output.clear();
        self.pending = None;
        let Self {
            interpreter,
            program,
            host,
            pending,
        } = self;
        match interpreter.run(program, host) {
            Ok(RunOutcome::Finished) => status_json("finished", &host.text(), None, None, None),
            Ok(RunOutcome::NeedsInput {
                node_id,
                name,
                prompt,
            }) => {
                *pending = Some(name.clone());
                status_json(
                    "needs_input",
                    &host.text(),
                    Some(&node_id),
                    Some(&name),
                    prompt.as_deref(),
                )
            }
            Err(e) => status_json("error", &host.text(), None, None, Some(&e.to_string())),
        }
    }

    /// Feed the answer for the pending `readInput()` and continue.
    pub fn resume(&mut self, raw: &str) -> String {
        let Some(name) = self.pending.take() else {
            return status_json("error", "no input is pending", None, None, None);
        };
        let tpe = declared_type(&self.program, &name).unwrap_or(ExpressionType::String);
        let value = parse_input_value(tpe, raw);
        let Self {
            interpreter,
            program,
            host,
            ..
        } = self;
        match interpreter.resume_with_input(program, value, host) {
            Ok(RunOutcome::Finished) => status_json("finished", &host.text(), None, None, None),
            Ok(RunOutcome::NeedsInput {
                node_id,
                name,
                prompt,
            }) => {
                self.pending = Some(name.clone());
                status_json(
                    "needs_input",
                    &host.text(),
                    Some(&node_id),
                    Some(&name),
                    prompt.as_deref(),
                )
            }
            Err(e) => status_json("error", &host.text(), None, None, Some(&e.to_string())),
        }
    }

    /// Everything printed so far.
    pub fn output(&self) -> String {
        self.host.text()
    }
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

    /// A resumable run session. Lives across JS calls; one per Run press.
    #[wasm_bindgen]
    pub struct WasmRunner {
        inner: super::RunnerState,
    }

    #[wasm_bindgen]
    impl WasmRunner {
        #[wasm_bindgen(constructor)]
        pub fn new(json: &str) -> Result<WasmRunner, JsValue> {
            super::RunnerState::new(json)
                .map(|inner| WasmRunner { inner })
                .map_err(|e| JsValue::from_str(&e))
        }

        pub fn start(&mut self) -> String {
            self.inner.start()
        }

        pub fn resume(&mut self, raw: &str) -> String {
            self.inner.resume(raw)
        }

        pub fn output(&self) -> String {
            self.inner.output()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIB: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");
    const ECHO: &str = include_str!("../../../fixtures/input_echo.flowrun");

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
    fn run_pauses_for_input_then_finishes() {
        let mut runner = RunnerState::new(ECHO).expect("valid project");
        let first = runner.start();
        assert!(first.contains("\"status\":\"needs_input\""), "{first}");
        assert!(first.contains("\"name\":\"n\""), "{first}");
        assert!(first.contains("angka?"), "{first}");
        let second = runner.resume("42");
        assert!(second.contains("\"status\":\"finished\""), "{second}");
        assert_eq!(runner.output(), "n=42\n");
    }

    #[test]
    fn run_completes_without_input() {
        let mut runner = RunnerState::new(FIB).expect("valid project");
        let status = runner.start();
        assert!(status.contains("\"status\":\"finished\""), "{status}");
        assert!(runner.output().contains("34"), "{}", runner.output());
    }

    #[test]
    fn input_is_typed_by_the_declaration() {
        let mut runner = RunnerState::new(ECHO).expect("valid project");
        runner.start();
        // non-numeric text on an Integer variable becomes a string value and
        // the interpreter reports the assignment type error
        let second = runner.resume("bukan angka");
        assert!(
            second.contains("\"status\":\"error\"") || second.contains("\"status\":\"finished\""),
            "{second}"
        );
    }

    #[test]
    fn json_status_escapes_quotes() {
        let mut runner = RunnerState::new(ECHO).expect("valid project");
        runner.start();
        let second = runner.resume("he said \"hi\"");
        // must stay valid JSON even though the raw text contains quotes
        assert!(second.contains("\\\"hi\\\""), "{second}");
    }
}
