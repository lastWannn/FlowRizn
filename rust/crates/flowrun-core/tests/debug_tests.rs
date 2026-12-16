//! Port of the upstream `eval/BreakpointTests` semantics onto the
//! [`DebugSession`] replay debugger.
//!
//! Upstream drives an asynchronous interpreter whose boundaries release via
//! polled futures; the port pauses synchronously before the same statements and
//! re-arms breakpoints on every loop visit, so the assertions below follow the
//! upstream visit order without the polling mechanics.

use std::collections::BTreeSet;

use flowrun_core::ast::*;
use flowrun_core::debug::{DebugSession, DebugStatus};
use flowrun_core::value::Value;

fn statement(tpe: &str, id: &str, extra: serde_json::Value) -> Statement {
    let mut v = serde_json::json!({ "@type": tpe, "id": id });
    if let serde_json::Value::Object(map) = &mut v {
        if let serde_json::Value::Object(fields) = extra {
            for (k, val) in fields {
                map.insert(k.clone(), val.clone());
            }
        }
    }
    serde_json::from_value(v).expect("valid statement")
}

fn program(statements: Vec<Statement>, functions: Vec<Function>) -> Program {
    let mut all = vec![statement("Begin", "b", serde_json::json!({}))];
    all.extend(statements);
    let main = Function {
        raw_id: "main".into(),
        name: "main".into(),
        parameters: vec![],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: all,
    };
    Program {
        id: "p".into(),
        name: "p".into(),
        config: FlowRunConfig::default(),
        main,
        functions,
        structs: Vec::new(),
        version: "0.3".into(),
        revision: 1,
    }
}

fn paused(status: DebugStatus) -> String {
    match status {
        DebugStatus::Paused { node_id } => node_id,
        other => panic!("expected Paused, got {other:?}"),
    }
}

#[test]
fn breakpoints_in_called_functions_rearm_in_loops_step_then_continue() {
    let f = Function {
        raw_id: "f".into(),
        name: "f".into(),
        parameters: vec![],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: vec![
            statement("Begin", "fb", serde_json::json!({})),
            statement(
                "Output",
                "out",
                serde_json::json!({ "value": "i", "newline": true }),
            ),
            statement("Return", "fr", serde_json::json!({ "maybeValue": null })),
        ],
    };
    let prog = program(
        vec![
            statement(
                "ForLoop",
                "loop",
                serde_json::json!({
                    "varName": "i", "start": "0", "incr": "1", "end": "1",
                    "body": { "id": "body", "statements": [
                        { "@type": "Call", "id": "call", "value": "f()" }
                    ]}
                }),
            ),
            statement("Return", "r", serde_json::json!({ "maybeValue": null })),
        ],
        vec![f],
    );

    let mut session = DebugSession::new(prog);
    session.toggle_breakpoint("out");
    assert_eq!(session.breakpoints(), &BTreeSet::from(["out".to_string()]));

    // Runs to the first breakpoint inside f, before `out` executes.
    assert_eq!(paused(session.continue_run().unwrap()), "out");
    assert_eq!(session.output(), "", "no output yet at the first pause");

    // Step executes `out`, pausing before `fr`.
    assert_eq!(paused(session.step().unwrap()), "fr");
    assert_eq!(session.output(), "0\n");

    // Continuing re-arms the breakpoint: the second loop visit pauses again.
    assert_eq!(paused(session.continue_run().unwrap()), "out");
    assert_eq!(paused(session.step().unwrap()), "fr");
    assert_eq!(session.output(), "0\n1\n");

    assert_eq!(session.continue_run().unwrap(), DebugStatus::Finished);
    assert!(session.finished());
}

#[test]
fn input_pauses_and_resumes_after_the_answer() {
    let prog = program(
        vec![
            statement(
                "Declare",
                "decl",
                serde_json::json!({ "name": "x", "tpe": "Integer", "initValue": null }),
            ),
            statement(
                "Input",
                "input",
                serde_json::json!({ "name": "x", "prompt": null }),
            ),
            statement(
                "Output",
                "out",
                serde_json::json!({ "value": "x", "newline": true }),
            ),
            statement("Return", "r", serde_json::json!({ "maybeValue": null })),
        ],
        vec![],
    );

    let mut session = DebugSession::new(prog);
    session.toggle_breakpoint("input");
    session.toggle_breakpoint("out");

    assert_eq!(paused(session.continue_run().unwrap()), "input");

    // Stepping over the Input asks for a value instead of running past it.
    match session.step().unwrap() {
        DebugStatus::NeedsInput { node_id, name, .. } => {
            assert_eq!(node_id, "input");
            assert_eq!(name, "x");
        }
        other => panic!("expected NeedsInput, got {other:?}"),
    }
    session.answer("input", Value::Integer(7));

    // The answer replays deterministically: the Input executes, then the
    // breakpoint on `out` pauses before it runs.
    assert_eq!(paused(session.step().unwrap()), "out");
    assert_eq!(session.output(), "", "output not emitted until `out` runs");
    // Continuing past the breakpoint finishes the program.
    assert_eq!(session.continue_run().unwrap(), DebugStatus::Finished);
    assert_eq!(session.output(), "7\n");
}

#[test]
fn step_mode_runs_one_statement_at_a_time_to_the_end() {
    let prog = program(
        vec![
            statement(
                "Declare",
                "d1",
                serde_json::json!({ "name": "x", "tpe": "Integer", "initValue": "2" }),
            ),
            statement(
                "Output",
                "o1",
                serde_json::json!({ "value": "x", "newline": true }),
            ),
            statement("Return", "r", serde_json::json!({ "maybeValue": null })),
        ],
        vec![],
    );

    let mut session = DebugSession::new(prog);
    let mut visited = Vec::new();
    loop {
        match session.step().unwrap() {
            DebugStatus::Paused { node_id } => visited.push(node_id),
            DebugStatus::Finished => break,
            DebugStatus::NeedsInput { .. } => panic!("no input in this program"),
        }
    }
    assert_eq!(visited, vec!["d1", "o1", "r"]);
    assert_eq!(session.output(), "2\n");
    // Stepping past the end stays finished.
    assert_eq!(session.step().unwrap(), DebugStatus::Finished);
}

#[test]
fn loop_header_breakpoints_rearm_each_iteration() {
    // Upstream re-visits the loop statement on every round, so a breakpoint on
    // the header pauses once on entry and once per iteration.
    let prog = program(
        vec![
            statement(
                "ForLoop",
                "loop",
                serde_json::json!({
                    "varName": "i", "start": "0", "incr": "1", "end": "2",
                    "body": { "id": "body", "statements": [
                        { "@type": "Output", "id": "o", "value": "i", "newline": true }
                    ]}
                }),
            ),
            statement("Return", "r", serde_json::json!({ "maybeValue": null })),
        ],
        vec![],
    );
    let mut session = DebugSession::new(prog);
    session.toggle_breakpoint("loop");

    let mut visits = 0;
    loop {
        match session.continue_run().unwrap() {
            DebugStatus::Paused { node_id } => {
                assert_eq!(node_id, "loop");
                visits += 1;
            }
            DebugStatus::Finished => break,
            other => panic!("unexpected status {other:?}"),
        }
    }
    assert_eq!(visits, 4, "entry plus three iterations");
    assert_eq!(session.output(), "0\n1\n2\n");
}

#[test]
fn breakpoint_without_debug_mode_does_not_pause_normal_runs() {
    // Plain runs are unaffected by breakpoints: `run_program` has no pause set.
    let prog = program(
        vec![statement(
            "Output",
            "o1",
            serde_json::json!({ "value": "1", "newline": true }),
        )],
        vec![],
    );
    let (out, _) = flowrun_core::interpreter::run_program(&prog).unwrap();
    assert_eq!(out, "1\n");
}
