//! U4 behaviour suite: control flow, functions, arrays and matrices.
//!
//! Every program is a `.flowrun` document, so the expected strings are the
//! recorded behaviour of the flow rather than a description of the Rust code.
//! `main` is `Void`; a function that returns a value is exercised through a
//! `Call` statement, which is the only place the language lets a call site
//! observe a result.

use flowrun_core::evaluator::CollectingHost;
use flowrun_core::interpreter::{Interpreter, RunOutcome};
use flowrun_core::{Program, Value};

fn run(json: &str) -> String {
    let program = Program::from_json(json).unwrap_or_else(|e| panic!("parse: {e}"));
    let (out, _) =
        flowrun_core::interpreter::run_program(&program).unwrap_or_else(|e| panic!("run: {e}"));
    out
}

fn program(main_statements: &str, functions: &str) -> String {
    format!(
        r#"{{"id":"p","name":"u4","main":{{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{main_statements}]}},"functions":[{functions}],"version":"0.3","revision":1}}"#
    )
}

#[test]
fn early_return_inside_nested_loops_stops_the_whole_function() {
    // `stop_at` returns as soon as i == 2 even though both loops still have
    // iterations left; FlowRun propagates the return out of every block.
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Call","id":"c","value":"probe()"},
           {"@type":"Output","id":"o","value":"\"after\"","newline":true}"#,
        r#"{"rawId":"probe","name":"probe","tpe":"Void","parameters":[],"statements":[
             {"@type":"Begin","id":"pb"},
             {"@type":"Declare","id":"di","name":"i","tpe":"Integer","initValue":"0"},
             {"@type":"Declare","id":"dj","name":"j","tpe":"Integer","initValue":"0"},
             {"@type":"While","id":"w1","condition":"i < 3","body":{"id":"wb1","statements":[
                {"@type":"Assign","id":"aj","name":"j","value":"0"},
                {"@type":"While","id":"w2","condition":"j < 3","body":{"id":"wb2","statements":[
                   {"@type":"Output","id":"o1","value":"i * 10 + j","newline":true},
                   {"@type":"If","id":"if1","condition":"i == 2","trueBlock":{"id":"tb","statements":[
                      {"@type":"Return","id":"r1"}]},"falseBlock":{"id":"fb","statements":[]}},
                   {"@type":"Assign","id":"aj2","name":"j","value":"j + 1"}]}},
                {"@type":"Assign","id":"ai","name":"i","value":"i + 1"}]}}
           ]}"#,
    ));
    // i=0 prints 0,1,2 then i=1 prints 10,11,12 then i=2 prints 20 and stops.
    assert_eq!(out, "0\n1\n2\n10\n11\n12\n20\nafter\n");
}

#[test]
fn function_return_value_reaches_the_caller_expression() {
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"total","tpe":"Integer","initValue":"sum3(1, 2, 3)"},
           {"@type":"Output","id":"o","value":"total","newline":true}"#,
        r#"{"rawId":"sum3","name":"sum3","tpe":"Integer","parameters":[
             {"id":"p1","name":"a","tpe":"Integer"},
             {"id":"p2","name":"b","tpe":"Integer"},
             {"id":"p3","name":"c","tpe":"Integer"}],"statements":[
             {"@type":"Begin","id":"sb"},
             {"@type":"Return","id":"sr","maybeValue":"a + b + c"}]}"#,
    ));
    assert_eq!(out, "6\n");
}

#[test]
fn recursion_computes_factorial() {
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Output","id":"o","value":"fact(5)","newline":true}"#,
        r#"{"rawId":"fact","name":"fact","tpe":"Integer","parameters":[
             {"id":"p1","name":"n","tpe":"Integer"}],"statements":[
             {"@type":"Begin","id":"fb"},
             {"@type":"Declare","id":"dr","name":"r","tpe":"Integer","initValue":"1"},
             {"@type":"If","id":"if1","condition":"n > 1",
                "trueBlock":{"id":"tb","statements":[
                  {"@type":"Assign","id":"ar","name":"r","value":"n * fact(n - 1)"}]},
                "falseBlock":{"id":"fb2","statements":[]}},
             {"@type":"Return","id":"fr","maybeValue":"r"}]}"#,
    ));
    assert_eq!(out, "120\n");
}

#[test]
fn matrix_traversal_reads_and_writes_in_loop_order() {
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"dm","name":"m","tpe":"Integer[][]","lengthValue1":"2","lengthValue2":"3"},
           {"@type":"Declare","id":"di","name":"i","tpe":"Integer","initValue":"0"},
           {"@type":"ForLoop","id":"f1","varName":"i","start":"0","incr":"1","end":"1","body":{"id":"fb1","statements":[
              {"@type":"ForLoop","id":"f2","varName":"j","start":"0","incr":"1","end":"2","body":{"id":"fb2","statements":[
                 {"@type":"Assign","id":"am","name":"m[i][j]","value":"i * 10 + j"}]}}]}},
           {"@type":"ForLoop","id":"f3","varName":"i","start":"0","incr":"1","end":"1","body":{"id":"fb3","statements":[
              {"@type":"ForLoop","id":"f4","varName":"j","start":"0","incr":"1","end":"2","body":{"id":"fb4","statements":[
                 {"@type":"Output","id":"om","value":"m[i][j]","newline":false}]}},
              {"@type":"Output","id":"onl","value":"\"\"","newline":true}]}}"#,
        "",
    ));
    assert_eq!(out, "012\n101112\n");
}

#[test]
fn array_element_assignment_through_a_loop_variable() {
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"da","name":"a","tpe":"Integer[]","lengthValue1":"4"},
           {"@type":"ForLoop","id":"f","varName":"i","start":"0","incr":"1","end":"3","body":{"id":"fb","statements":[
              {"@type":"Assign","id":"aa","name":"a[i]","value":"i * i"}]}},
           {"@type":"ForLoop","id":"f2","varName":"k","start":"0","incr":"1","end":"3","body":{"id":"fb2","statements":[
              {"@type":"Output","id":"oa","value":"a[k]","newline":false}]}}"#,
        "",
    ));
    assert_eq!(out, "0149");
}

#[test]
fn zero_iteration_loops_skip_their_body() {
    // `start` > `end` with a positive step never enters the body.
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"ForLoop","id":"f","varName":"i","start":"5","incr":"1","end":"1","body":{"id":"fb","statements":[
              {"@type":"Output","id":"o","value":"\"never\"","newline":true}]}},
           {"@type":"Output","id":"o2","value":"\"done\"","newline":true}"#,
        "",
    ));
    assert_eq!(out, "done\n");
}

#[test]
fn reading_past_the_end_of_a_matrix_reports_the_node_id() {
    let json = program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"dm","name":"m","tpe":"Integer[][]","lengthValue1":"2","lengthValue2":"2"},
           {"@type":"Output","id":"boom","value":"m[0][5]","newline":true}"#,
        "",
    );
    let program = Program::from_json(&json).unwrap();
    let err = flowrun_core::interpreter::run_program(&program).unwrap_err();
    let message = err.to_string();
    assert!(
        message.contains("Matrix column index out of bounds"),
        "{message}"
    );
    assert!(message.contains("boom"), "{message}");
}

#[test]
fn wrong_argument_count_is_reported_with_the_function_name() {
    let json = program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Output","id":"o","value":"one(1, 2)","newline":true}"#,
        r#"{"rawId":"one","name":"one","tpe":"Integer","parameters":[
             {"id":"p1","name":"a","tpe":"Integer"}],"statements":[
             {"@type":"Begin","id":"ob"},
             {"@type":"Return","id":"or","maybeValue":"a"}]}"#,
    );
    let program = Program::from_json(&json).unwrap();
    let err = flowrun_core::interpreter::run_program(&program).unwrap_err();
    assert!(
        err.to_string()
            .contains("Wrong number of arguments in function one"),
        "{err}"
    );
}

#[test]
fn nested_if_else_chains_pick_the_right_branch() {
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d","name":"x","tpe":"Integer","initValue":"7"},
           {"@type":"If","id":"if1","condition":"x > 10",
              "trueBlock":{"id":"tb1","statements":[{"@type":"Output","id":"o1","value":"\"big\"","newline":true}]},
              "falseBlock":{"id":"fb1","statements":[
                {"@type":"If","id":"if2","condition":"x > 5",
                   "trueBlock":{"id":"tb2","statements":[{"@type":"Output","id":"o2","value":"\"mid\"","newline":true}]},
                   "falseBlock":{"id":"fb2","statements":[{"@type":"Output","id":"o3","value":"\"small\"","newline":true}]}}]}}"#,
        "",
    ));
    assert_eq!(out, "mid\n");
}

#[test]
fn two_inputs_resume_sequentially_and_reproduce_prior_state() {
    // The replay after the second answer must re-run the first Output exactly
    // once, not duplicate it.
    let json = program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"d1","name":"a","tpe":"Integer"},
           {"@type":"Input","id":"i1","name":"a","prompt":"A?"},
           {"@type":"Output","id":"o1","value":"a","newline":true},
           {"@type":"Declare","id":"d2","name":"b","tpe":"Integer"},
           {"@type":"Input","id":"i2","name":"b","prompt":"B?"},
           {"@type":"Output","id":"o2","value":"a + b","newline":true}"#,
        "",
    );
    let program = Program::from_json(&json).unwrap();
    let mut interpreter = Interpreter::new();
    let mut host = CollectingHost::default();

    let outcome = interpreter.run(&program, &mut host).unwrap();
    assert!(matches!(outcome, RunOutcome::NeedsInput { .. }));

    let outcome = interpreter
        .resume_with_input(&program, Value::Integer(4), &mut host)
        .unwrap();
    match outcome {
        RunOutcome::NeedsInput { name, .. } => assert_eq!(name, "b"),
        other => panic!("expected the second input stop, got {other:?}"),
    }

    let outcome = interpreter
        .resume_with_input(&program, Value::Integer(6), &mut host)
        .unwrap();
    assert_eq!(outcome, RunOutcome::Finished);
    assert_eq!(host.text(), "4\n10\n");
}

#[test]
fn boolean_and_condition_stops_while_loop_when_rhs_becomes_false() {
    // Regression: BoolOrComparison previously ignored `&&` RHS operands,
    // making `(i < 2) && (j < 1)` loop until `i == 2` and overshoot `j`.
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"di","name":"i","tpe":"Integer","initValue":"0"},
           {"@type":"Declare","id":"dj","name":"j","tpe":"Integer","initValue":"0"},
           {"@type":"While","id":"w","condition":"(i < 5) && (j < 2)","body":{"id":"wb","statements":[
              {"@type":"Output","id":"o","value":"\"\" + i + \",\" + j","newline":true},
              {"@type":"Assign","id":"aj","name":"j","value":"j + 1"}]}},
           {"@type":"Output","id":"done","value":"\"end:\" + j","newline":true}"#,
        "",
    ));
    assert_eq!(out, "0,0\n0,1\nend:2\n");
}

#[test]
fn array_and_matrix_parameters_mutate_caller_in_place() {
    // Scala FlowRun passes Array[T] / Array[Array[T]] by reference so helpers
    // like mergeSort / BubbleSort mutate the caller's array directly.
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"da","name":"a","tpe":"Integer[]","lengthValue1":"2"},
           {"@type":"Assign","id":"a0","name":"a[0]","value":"10"},
           {"@type":"Assign","id":"a1","name":"a[1]","value":"20"},
           {"@type":"Declare","id":"dr","name":"r","tpe":"Integer","initValue":"swap(a, 0, 1)"},
           {"@type":"Output","id":"o","value":"\"\" + a[0] + \",\" + a[1] + \":\" + r","newline":true}"#,
        r#"{"rawId":"swap","name":"swap","tpe":"Integer","parameters":[
             {"id":"p1","name":"arr","tpe":"Integer[]"},
             {"id":"p2","name":"x","tpe":"Integer"},
             {"id":"p3","name":"y","tpe":"Integer"}],"statements":[
             {"@type":"Begin","id":"sb"},
             {"@type":"Declare","id":"dt","name":"tmp","tpe":"Integer","initValue":"arr[x]"},
             {"@type":"Assign","id":"s1","name":"arr[x]","value":"arr[y]"},
             {"@type":"Assign","id":"s2","name":"arr[y]","value":"tmp"},
             {"@type":"Output","id":"so","value":"\"swapped\"","newline":true},
             {"@type":"Return","id":"sr","maybeValue":"1"}]}"#,
    ));
    assert_eq!(out, "swapped\n20,10:1\n");
}

#[test]
fn user_calls_work_inside_parens_indices_builtins_and_short_circuit() {
    let out = run(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"da","name":"a","tpe":"Integer[]","lengthValue1":"3"},
           {"@type":"Assign","id":"a0","name":"a[0]","value":"10"},
           {"@type":"Assign","id":"a1","name":"a[1]","value":"25"},
           {"@type":"Assign","id":"a2","name":"a[2]","value":"40"},
           {"@type":"Declare","id":"db","name":"idx","tpe":"Integer[]","lengthValue1":"1"},
           {"@type":"Assign","id":"b0","name":"idx[0]","value":"2"},
           {"@type":"Assign","id":"nested","name":"a[idx[0]]","value":"99"},
           {"@type":"Declare","id":"dr","name":"r","tpe":"Integer","initValue":"(inc(1) + 2) * abs(neg(3)) + a[inc(0)] + a[2]"},
           {"@type":"If","id":"sc","condition":"false && sideEffect()","trueBlock":{"id":"tb","statements":[]},"falseBlock":{"id":"fb","statements":[
              {"@type":"Output","id":"o","value":"\"r=\" + r","newline":true}]}}"#,
        r#"{"rawId":"inc","name":"inc","tpe":"Integer","parameters":[{"id":"p1","name":"x","tpe":"Integer"}],"statements":[
             {"@type":"Begin","id":"ib"},{"@type":"Return","id":"ir","maybeValue":"x + 1"}]},
           {"rawId":"neg","name":"neg","tpe":"Integer","parameters":[{"id":"p2","name":"x","tpe":"Integer"}],"statements":[
             {"@type":"Begin","id":"nb"},{"@type":"Return","id":"nr","maybeValue":"-x"}]},
           {"rawId":"se","name":"sideEffect","tpe":"Boolean","parameters":[],"statements":[
             {"@type":"Begin","id":"sb"},
             {"@type":"Output","id":"so","value":"\"BOOM\"","newline":true},
             {"@type":"Return","id":"sr","maybeValue":"true"}]}"#,
    ));
    // (inc(1) + 2) * abs(neg(3)) + a[inc(0)] + a[2] = (2 + 2) * 3 + 25 + 99 = 136
    assert_eq!(out, "r=136\n");
}

#[test]
fn input_into_array_inside_loop_collects_distinct_values_per_iteration() {
    let prog = Program::from_json(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Declare","id":"da","name":"a","tpe":"Integer[]","lengthValue1":"3"},
           {"@type":"Declare","id":"di","name":"i","tpe":"Integer","initValue":"0"},
           {"@type":"ForLoop","id":"fl","varName":"i","start":"0","incr":"1","end":"2","body":{"id":"fb","statements":[
              {"@type":"Output","id":"op","value":"\"in:\" + i","newline":true},
              {"@type":"Input","id":"in_arr","name":"a[i]"}]}},
           {"@type":"Output","id":"done","value":"\"\" + a[0] + \",\" + a[1] + \",\" + a[2]","newline":true}"#,
        "",
    ))
    .unwrap();
    let mut interp = Interpreter::new();
    let mut host = CollectingHost::default();
    let o1 = interp.run(&prog, &mut host).unwrap();
    assert!(matches!(o1, RunOutcome::NeedsInput { ref name, .. } if name == "a[i]"));
    let o2 = interp
        .resume_with_input(&prog, Value::Integer(10), &mut host)
        .unwrap();
    assert!(matches!(o2, RunOutcome::NeedsInput { ref name, .. } if name == "a[i]"));
    let o3 = interp
        .resume_with_input(&prog, Value::Integer(20), &mut host)
        .unwrap();
    assert!(matches!(o3, RunOutcome::NeedsInput { ref name, .. } if name == "a[i]"));
    let o4 = interp
        .resume_with_input(&prog, Value::Integer(30), &mut host)
        .unwrap();
    assert_eq!(o4, RunOutcome::Finished);
    assert_eq!(host.text(), "in:0\nin:1\nin:2\n10,20,30\n");
}

#[test]
fn clear_output_and_read_input_builtin_work_in_expressions() {
    let prog = Program::from_json(&program(
        r#"{"@type":"Begin","id":"b"},
           {"@type":"Output","id":"o1","value":"\"gone\"","newline":true},
           {"@type":"Call","id":"c1","value":"clearOutput()"},
           {"@type":"Declare","id":"dx","name":"x","tpe":"Integer","initValue":"readInput(\"num\")"},
           {"@type":"Output","id":"o2","value":"\"kept:\" + x","newline":true}"#,
        "",
    ))
    .unwrap();
    let mut interp = Interpreter::new();
    let mut host = CollectingHost::default();
    let o1 = interp.run(&prog, &mut host).unwrap();
    assert!(
        matches!(o1, RunOutcome::NeedsInput { ref name, prompt: Some(ref p), .. } if name == "x" && p == "num")
    );
    assert_eq!(host.text(), "");
    let o2 = interp
        .resume_with_input(&prog, Value::Integer(42), &mut host)
        .unwrap();
    assert_eq!(o2, RunOutcome::Finished);
    assert_eq!(host.text(), "kept:42\n");
}

#[test]
fn recursion_returning_array_assigned_to_array_variable() {
    let json = r#"{
      "id": "rec_arr", "name": "RecArray", "version": "0.3", "revision": 1,
      "main": {
        "rawId": "main", "name": "main", "tpe": "Void", "parameters": [],
        "statements": [
          {"@type":"Begin","id":"b0"},
          {"@type":"Declare","id":"d0","name":"hasil","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},
          {"@type":"Assign","id":"a0","name":"hasil","value":"buatDeret(4)"},
          {"@type":"Output","id":"o0","value":"vecJoin(hasil, \",\")","newline":true},
          {"@type":"Return","id":"r0","maybeValue":null}
        ]
      },
      "functions": [
        {
          "rawId": "f1", "name": "buatDeret", "tpe": "IntegerArray",
          "parameters": [{"id":"p1","name":"n","tpe":"Integer"}],
          "statements": [
            {"@type":"Begin","id":"fb0"},
            {"@type":"Declare","id":"fd0","name":"arr","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},
            {"@type":"If","id":"fi0","condition":"n <= 0",
              "trueBlock":{"id":"ft0","statements":[
                {"@type":"Return","id":"fr0","maybeValue":"arr"}
              ]},
              "falseBlock":{"id":"ff0","statements":[
                {"@type":"Assign","id":"fa1","name":"arr","value":"buatDeret(n - 1)"},
                {"@type":"Call","id":"fc1","value":"pushBack(arr, n * 10)"},
                {"@type":"Return","id":"fr1","maybeValue":"arr"}
              ]}
            },
            {"@type":"Return","id":"fr2","maybeValue":"arr"}
          ]
        }
      ],
      "config": {}
    }"#;

    let prog = Program::from_json(json).expect("valid program");
    let mut host = CollectingHost::default();
    let outcome = Interpreter::new()
        .run(&prog, &mut host)
        .expect("run succeeds");
    assert_eq!(outcome, RunOutcome::Finished);
    assert_eq!(host.text(), "10,20,30,40\n");
}

#[test]
fn declare_array_without_length_defaults_to_empty_array() {
    let json = r#"{
      "id": "empty_arr", "name": "EmptyArr", "version": "0.3", "revision": 1,
      "main": {
        "rawId": "main", "name": "main", "tpe": "Void", "parameters": [],
        "statements": [
          {"@type":"Begin","id":"b0"},
          {"@type":"Declare","id":"d0","name":"v","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"","lengthValue2":""},
          {"@type":"Output","id":"o0","value":"length(v)","newline":true},
          {"@type":"Call","id":"c0","value":"pushBack(v, 42)"},
          {"@type":"Output","id":"o1","value":"v[0]","newline":true},
          {"@type":"Return","id":"r0","maybeValue":null}
        ]
      },
      "functions": [],
      "config": {}
    }"#;
    let prog = Program::from_json(json).expect("valid");
    let mut host = CollectingHost::default();
    let outcome = Interpreter::new()
        .run(&prog, &mut host)
        .expect("run succeeds");
    assert_eq!(outcome, RunOutcome::Finished);
    assert_eq!(host.text(), "0\n42\n");
}
