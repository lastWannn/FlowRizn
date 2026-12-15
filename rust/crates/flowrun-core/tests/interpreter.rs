//! End-to-end interpreter tests against real `.flowrun` fixtures.
//!
//! Every program here is a `.flowrun` document the Scala editor can also run,
//! so the expected output is the recorded behaviour of the original
//! implementation (see `rust/app-cases/`).

use flowrun_core::evaluator::CollectingHost;
use flowrun_core::interpreter::{Interpreter, RunOutcome};
use flowrun_core::{FlowRunError, Program, Value};

fn run_fixture(name: &str) -> String {
    let path = format!("{}/../../fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let program = Program::from_json(&text).unwrap_or_else(|e| panic!("parse {path}: {e}"));
    let (output, _symbols) = flowrun_core::interpreter::run_program(&program)
        .unwrap_or_else(|e| panic!("run {path}: {e}"));
    output
}

fn run_source(json: &str) -> Result<String, FlowRunError> {
    let program = Program::from_json(json)?;
    flowrun_core::interpreter::run_program(&program).map(|(out, _)| out)
}

#[test]
fn runs_the_fibonacci_fixture_like_the_scala_editor() {
    // The fixture marks every value Output as `newline: true`, therefore
    // compatibility means preserving one value per line.
    let output = run_fixture("fibonacci_10.flowrun");
    assert_eq!(
        output,
        "Fibonacci 10 angka:\n0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n"
    );
}

fn program_with(statements: &str) -> String {
    format!(
        r#"{{"id":"p","name":"t","main":{{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{statements}]}},"functions":[],"version":"0.3","revision":1}}"#
    )
}

#[test]
fn runs_arithmetic_and_output() {
    let out = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"x","tpe":"Integer","initValue":"2 + 3 * 4"},
           {"@type":"Output","id":"o","value":"x","newline":true},
           {"@type":"Declare","id":"d2","name":"r","tpe":"Real","initValue":"1.5"},
           {"@type":"Output","id":"o2","value":"r * 2","newline":true}"#,
    ))
    .unwrap();
    assert_eq!(out, "14\n3\n");
}

#[test]
fn runs_if_else_and_while() {
    let out = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"i","tpe":"Integer","initValue":"0"},
           {"@type":"While","id":"w","condition":"i < 3","body":{"id":"wb","statements":[
              {"@type":"Output","id":"o","value":"i","newline":false},
              {"@type":"Assign","id":"a","name":"i","value":"i + 1"}]}},
           {"@type":"If","id":"if1","condition":"i == 3",
              "trueBlock":{"id":"tb","statements":[{"@type":"Output","id":"o2","value":"\"done\"","newline":true}]},
              "falseBlock":{"id":"fb","statements":[{"@type":"Output","id":"o3","value":"\"bad\"","newline":true}]}}"#,
    ))
    .unwrap();
    assert_eq!(out, "012done\n");
}

#[test]
fn runs_for_loops_with_negative_step() {
    let out = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"ForLoop","id":"f","varName":"i","start":"3","incr":"-1","end":"1",
             "body":{"id":"fb","statements":[{"@type":"Output","id":"o","value":"i","newline":false}]}}"#,
    ))
    .unwrap();
    assert_eq!(out, "321");
}

#[test]
fn runs_do_while_at_least_once() {
    let out = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"i","tpe":"Integer","initValue":"5"},
           {"@type":"DoWhile","id":"dw","condition":"i < 3","body":{"id":"db","statements":[
              {"@type":"Output","id":"o","value":"\"once\"","newline":true}]}}"#,
    ))
    .unwrap();
    assert_eq!(out, "once\n");
}

#[test]
fn runs_arrays_and_matrices() {
    let out = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"da","name":"arr","tpe":"Integer[]","lengthValue1":"3"},
           {"@type":"Assign","id":"aa","name":"arr[1]","value":"42"},
           {"@type":"Output","id":"oa","value":"arr[1]","newline":true},
           {"@type":"Output","id":"oa2","value":"length(arr)","newline":true},
           {"@type":"Declare","id":"dm","name":"m","tpe":"Integer[][]","lengthValue1":"2","lengthValue2":"3"},
           {"@type":"Assign","id":"am","name":"m[1][2]","value":"7"},
           {"@type":"Output","id":"om","value":"m[1][2]","newline":true},
           {"@type":"Output","id":"om2","value":"numRows(m)","newline":false},
           {"@type":"Output","id":"om3","value":"numCols(m)","newline":true}"#,
    ))
    .unwrap();
    assert_eq!(out, "42\n3\n7\n23\n");
}

#[test]
fn runs_user_function_calls() {
    let json = r#"{"id":"p","name":"t",
      "main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[
        {"@type":"Begin","id":"b"},
        {"@type":"Declare","id":"d","name":"x","tpe":"Integer","initValue":"5"},
        {"@type":"Call","id":"c","value":"tampil(x)"}]},
      "functions":[{"rawId":"tampil","name":"tampil","tpe":"Void",
        "parameters":[{"id":"p1","name":"v","tpe":"Integer"}],
        "statements":[{"@type":"Begin","id":"fb"},
          {"@type":"Output","id":"fo","value":"v * 2","newline":true},
          {"@type":"Return","id":"fr"}]}],
      "version":"0.3","revision":1}"#;
    assert_eq!(run_source(json).unwrap(), "10\n");
}

#[test]
fn stops_for_input_and_resumes_with_the_answer() {
    let json = program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"nama","tpe":"String"},
           {"@type":"Input","id":"i","name":"nama","prompt":"Nama?"},
           {"@type":"Output","id":"o","value":"\"Halo \" + nama","newline":true}"#,
    );
    let program = Program::from_json(&json).unwrap();
    let mut interpreter = Interpreter::new();
    let mut host = CollectingHost::default();
    let outcome = interpreter.run(&program, &mut host).unwrap();
    match outcome {
        RunOutcome::NeedsInput { name, prompt, .. } => {
            assert_eq!(name, "nama");
            assert_eq!(prompt.as_deref(), Some("Nama?"));
        }
        other => panic!("expected an input stop, got {other:?}"),
    }
    let outcome = interpreter
        .resume_with_input(&program, Value::String("Budi".into()), &mut host)
        .unwrap();
    assert_eq!(outcome, RunOutcome::Finished);
    assert_eq!(host.text(), "Halo Budi\n");
}

#[test]
fn reports_a_runtime_error_with_the_node_id() {
    let err = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"arr","tpe":"Integer[]","lengthValue1":"2"},
           {"@type":"Output","id":"boom","value":"arr[5]","newline":true}"#,
    ))
    .unwrap_err();
    assert!(
        err.to_string().contains("Array index out of bounds"),
        "{err}"
    );
    assert!(err.to_string().contains("boom"), "{err}");
}

#[test]
fn rejects_infinite_loops_instead_of_hanging() {
    let err = run_source(&program_with(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"While","id":"w","condition":"true","body":{"id":"wb","statements":[
             {"@type":"Call","id":"c","value":"abs(-1)"}]}}"#,
    ))
    .unwrap_err();
    assert!(err.to_string().contains("exceeded"), "{err}");
}
