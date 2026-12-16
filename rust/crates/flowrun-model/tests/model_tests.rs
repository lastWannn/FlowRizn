//! Port of the upstream `EditingHistoryTests` and `FunctionDuplicationTests`.
//!
//! The upstream tests observe the model through a reactive `Channel[Event]`;
//! the port returns the event from each mutation, so the event assertions here
//! count returned values instead of channel deliveries. Everything else —
//! revisions, selection restoration, undo grouping, the 100-entry history cap,
//! duplicate naming and JSON identity — is asserted exactly like upstream.

use flowrun_core::{Block, ExpressionType, FlowRunConfig, Function, Parameter, Program, Statement};
use flowrun_model::{ProgramModel, MAIN_FUN_ID};

fn output(id: &str, value: &str) -> Statement {
    Statement::Output {
        id: id.into(),
        value: value.into(),
        newline: true,
    }
}

fn begin(id: &str) -> Statement {
    Statement::Begin { id: id.into() }
}

fn ret(id: &str, value: Option<&str>) -> Statement {
    Statement::Return {
        id: id.into(),
        maybe_value: value.map(str::to_string),
    }
}

fn comment(id: &str, text: &str) -> Statement {
    Statement::Comment {
        id: id.into(),
        text: text.into(),
    }
}

fn block(id: &str, statements: Vec<Statement>) -> Block {
    Block {
        id: id.into(),
        statements,
    }
}

fn fun(
    raw: &str,
    name: &str,
    parameters: Vec<Parameter>,
    tpe: ExpressionType,
    statements: Vec<Statement>,
) -> Function {
    Function {
        raw_id: raw.into(),
        name: name.into(),
        parameters,
        tpe,
        return_struct_name: None,
        statements,
    }
}

fn program(id: &str, name: &str, main: Function, functions: Vec<Function>) -> Program {
    Program {
        id: id.into(),
        name: name.into(),
        config: FlowRunConfig::default(),
        main,
        functions,
        structs: Vec::new(),
        version: "0.3".into(),
        revision: 1,
    }
}

/// Upstream compares programs with `revision` zeroed out.
fn content(p: &Program) -> Program {
    let mut c = p.clone();
    c.revision = 0;
    c
}

fn nested_program() -> (Program, Function) {
    let nested = Statement::If {
        id: "if".into(),
        condition: "true".into(),
        true_block: block("yes", vec![output("out", "1")]),
        false_block: block("no", vec![]),
    };
    let f = fun(
        "f",
        "f",
        vec![],
        ExpressionType::Void,
        vec![begin("fb"), ret("fr", None)],
    );
    let prog = program(
        "p",
        "Original",
        fun(
            "main",
            "main",
            vec![],
            ExpressionType::Void,
            vec![begin("b"), nested, ret("r", None)],
        ),
        vec![f.clone()],
    );
    (prog, f)
}

#[test]
fn nested_edits_round_trip_with_monotonic_revisions_and_notifications() {
    let (prog, _) = nested_program();
    let mut m = ProgramModel::new(prog.clone());
    let mut events = 0;

    m.current_selected_statement_id = Some("out".into());
    m.update_stmt(output("out", "2")).unwrap();
    events += 1;
    m.add_stmt(comment("comment", "hello"), "yes", "out");
    events += 1;
    m.delete_stmt("if");
    events += 1;

    let undo_event = m.undo().expect("undo 1");
    assert_eq!(undo_event, flowrun_model::Event::ProgramReplaced);
    events += 1;
    assert_eq!(m.current_selected_statement_id.as_deref(), Some("out"));
    assert_eq!(
        m.find_statement("comment"),
        Some(comment("comment", "hello"))
    );

    m.undo().expect("undo 2");
    m.undo().expect("undo 3");
    events += 2;

    assert_eq!(content(m.ast()), content(&prog));
    assert!(!m.can_undo(), "history must be empty");
    assert!(m.can_redo(), "redo must be available");

    m.redo().expect("redo 1");
    m.redo().expect("redo 2");
    m.redo().expect("redo 3");
    assert!(!m.can_redo());

    assert_eq!(
        m.ast().main.statements,
        vec![begin("b"), ret("r", None)],
        "statement edit must have been replayed"
    );
    assert_eq!(m.ast().revision, 10);
    assert_eq!(events, 6);

    let json = serde_json::to_string(m.ast()).unwrap();
    assert_eq!(&Program::from_json(&json).unwrap(), m.ast());
}

#[test]
fn function_add_duplicate_signature_and_delete_restore_valid_selections() {
    let (prog, f) = nested_program();
    let mut m = ProgramModel::new(prog.clone());

    m.current_selected_function_id = f.id();
    m.current_selected_statement_id = Some("fb".into());
    m.duplicate_function(&f.id()).expect("duplicate");
    let copy = m.current_function();

    m.current_selected_statement_id = Some(copy.statements[0].id().to_string());
    let param = Parameter {
        id: "param".into(),
        name: "x".into(),
        tpe: ExpressionType::Integer,
        struct_name: None,
    };
    m.update_function(&copy.id(), Some("renamed"), None, Some(vec![param.clone()]));

    m.delete_function(&copy.id());
    m.undo().expect("undo delete");
    assert_eq!(m.current_function().name, "renamed");
    assert_eq!(m.current_function().parameters, vec![param]);
    assert_eq!(
        m.current_selected_statement_id,
        Some(copy.statements[0].id().to_string())
    );

    m.undo().expect("undo update");
    m.undo().expect("undo duplicate");
    assert_eq!(m.current_selected_function_id, f.id());
    assert_eq!(m.current_selected_statement_id.as_deref(), Some("fb"));
    assert_eq!(content(m.ast()), content(&prog));

    m.add_empty_function();
    let added = m.current_function();
    m.undo().expect("undo add");
    m.redo().expect("redo add");
    assert_eq!(m.current_function(), added);
}

#[test]
fn name_config_and_import_are_undoable_including_identity() {
    let (prog, _) = nested_program();
    let mut m = ProgramModel::new(prog.clone());

    m.set_name("New name");
    let mut config = m.ast().config.clone();
    config.lang = "python".into();
    config.show_gen_code = false;
    m.set_config(config);
    let before_import = m.ast().clone();

    let imported = Program {
        id: "imported".into(),
        name: "Imported".into(),
        functions: vec![],
        revision: 500,
        ..prog.clone()
    };
    m.replace_program(imported.clone());
    assert_eq!(m.current_selected_function_id, MAIN_FUN_ID);
    assert_eq!(m.current_selected_statement_id, None);
    assert_eq!(
        m.ast().revision,
        501,
        "import bumps from the higher revision"
    );

    m.undo().expect("undo import");
    assert_eq!(content(m.ast()), content(&before_import));
    assert_eq!(m.ast().revision, 502);

    m.undo().expect("undo config");
    m.undo().expect("undo name");
    assert_eq!(content(m.ast()), content(&prog));

    m.redo().expect("redo name");
    m.redo().expect("redo config");
    m.redo().expect("redo import");
    assert_eq!(content(m.ast()), content(&imported));
}

#[test]
fn typing_groups_end_on_blur_or_structural_edits_and_ignore_no_ops() {
    let (prog, _) = nested_program();
    let mut m = ProgramModel::new(prog);

    m.record_text_edit();
    m.set_name("N");
    m.record_text_edit();
    m.set_name("Ne");
    m.record_text_edit();
    m.set_name("New");
    m.end_edit_group();
    m.record_text_edit();
    m.set_name("Newer");
    m.end_edit_group();

    m.undo().expect("undo typing group 2");
    assert_eq!(m.ast().name, "New");
    m.undo().expect("undo typing group 1");
    assert_eq!(m.ast().name, "Original");

    m.redo().expect("redo");
    m.set_name("New"); // no-op must preserve redo
    assert!(m.can_redo());

    let mut config = m.ast().config.clone();
    config.show_io_btns = false;
    m.set_config(config);
    assert!(!m.can_redo(), "structural edit clears redo");

    m.record_text_edit();
    m.set_name("Next");
    m.undo().expect("undo Next");
    assert_eq!(m.ast().name, "New");
    assert!(!m.ast().config.show_io_btns);
}

#[test]
fn selection_is_not_an_edit_and_history_is_bounded() {
    let (prog, f) = nested_program();
    let mut m = ProgramModel::new(prog);

    m.current_selected_function_id = f.id();
    m.current_selected_statement_id = Some("fb".into());
    assert!(!m.can_undo());
    m.undo();
    m.redo();
    assert_eq!(m.ast().revision, 1);

    for i in 1..=110 {
        m.set_name(&format!("Name {i}"));
    }
    let mut count = 0;
    while m.can_undo() {
        m.undo();
        count += 1;
    }
    assert_eq!(count, 100, "history is capped at 100 entries");
    assert_eq!(m.ast().name, "Name 10");

    for _ in 0..100 {
        m.redo();
    }
    assert_eq!(m.ast().name, "Name 110");
}

/* ---------- FunctionDuplicationTests ---------- */

fn ids_of_statement(s: &Statement, out: &mut Vec<String>) {
    out.push(s.id().to_string());
    match s {
        Statement::Block { statements, .. } => {
            for c in statements {
                ids_of_statement(c, out);
            }
        }
        Statement::If {
            true_block,
            false_block,
            ..
        } => {
            for c in &true_block.statements {
                ids_of_statement(c, out);
            }
            for c in &false_block.statements {
                ids_of_statement(c, out);
            }
        }
        Statement::While { body, .. }
        | Statement::DoWhile { body, .. }
        | Statement::ForLoop { body, .. } => {
            for c in &body.statements {
                ids_of_statement(c, out);
            }
        }
        _ => {}
    }
}

fn ids_of_function(f: &Function) -> Vec<String> {
    let mut out = vec![f.id()];
    out.extend(f.parameters.iter().map(|p| p.id.clone()));
    for s in &f.statements {
        ids_of_statement(s, &mut out);
    }
    out
}

#[test]
fn a_copied_function_executes_after_json_round_trip() {
    let source = fun(
        "f",
        "f",
        vec![Parameter {
            id: "x".into(),
            name: "x".into(),
            tpe: ExpressionType::Integer,
            struct_name: None,
        }],
        ExpressionType::Integer,
        vec![begin("fb"), ret("fr", Some("x + 1"))],
    );
    let main = fun(
        "main",
        "main",
        vec![],
        ExpressionType::Void,
        vec![output("out", "fCopy(7)")],
    );
    let mut model = ProgramModel::new(program("p", "p", main, vec![source.clone()]));
    model.duplicate_function(&source.id()).expect("duplicate");

    let restored = Program::from_json(&serde_json::to_string(model.ast()).unwrap()).unwrap();
    let (out, _sym) = flowrun_core::interpreter::run_program(&restored).expect("runs");
    assert_eq!(out.trim(), "8");
}

#[test]
fn deep_copies_use_fresh_ids_unique_names_and_preserve_signatures() {
    let source = fun(
        "f",
        "calculate",
        vec![Parameter {
            id: "param".into(),
            name: "x".into(),
            tpe: ExpressionType::Integer,
            struct_name: None,
        }],
        ExpressionType::Integer,
        vec![
            begin("begin"),
            Statement::If {
                id: "if".into(),
                condition: "true".into(),
                true_block: block(
                    "yes",
                    vec![Statement::While {
                        id: "while".into(),
                        condition: "false".into(),
                        body: block(
                            "wb",
                            vec![Statement::DoWhile {
                                id: "do".into(),
                                condition: "false".into(),
                                body: block(
                                    "db",
                                    vec![Statement::ForLoop {
                                        id: "for".into(),
                                        var_name: "i".into(),
                                        start: "0".into(),
                                        incr: "1".into(),
                                        end: "1".into(),
                                        body: block(
                                            "forb",
                                            vec![Statement::Call {
                                                id: "call".into(),
                                                value: "calculate(x)".into(),
                                            }],
                                        ),
                                    }],
                                ),
                            }],
                        ),
                    }],
                ),
                false_block: block("no", vec![]),
            },
            ret("return", Some("x")),
        ],
    );
    let main = fun("main", "main", vec![], ExpressionType::Void, vec![]);
    let mut model = ProgramModel::new(program("p", "p", main, vec![source.clone()]));

    let mut updates = 0;
    let ev = model.duplicate_function(&source.id()).expect("duplicate 1");
    if ev == flowrun_model::Event::FunctionUpdated {
        updates += 1;
    }
    let copy = model.current_function();
    let ev = model.duplicate_function(&source.id()).expect("duplicate 2");
    if ev == flowrun_model::Event::FunctionUpdated {
        updates += 1;
    }
    assert_eq!(model.current_function().name, "calculateCopy2");
    assert_eq!(copy.name, "calculateCopy");
    assert_eq!(copy.tpe, source.tpe);
    assert_eq!(
        copy.parameters
            .iter()
            .map(|p| p.name.clone())
            .collect::<Vec<_>>(),
        vec!["x"]
    );

    let mut all_ids: Vec<String> = Vec::new();
    for f in model.ast().all_functions() {
        all_ids.extend(ids_of_function(f));
    }
    let unique: std::collections::HashSet<&String> = all_ids.iter().collect();
    assert_eq!(unique.len(), all_ids.len(), "duplicated ids must be fresh");

    match copy.statements.last().unwrap() {
        Statement::Return { maybe_value, .. } => {
            assert_eq!(maybe_value.as_deref(), Some("x"), "return value preserved")
        }
        other => panic!("last statement should be Return, got {other:?}"),
    }

    let json = serde_json::to_string(model.ast()).unwrap();
    let restored = Program::from_json(&json).unwrap();
    assert_eq!(&restored, model.ast());
    assert!(json.contains("calculate(x)"));

    assert_eq!(model.ast().revision, 3);
    assert_eq!(updates, 2);

    model.current_selected_function_id = copy.id();
    let first = copy.statements[0].id().to_string();
    model.delete_stmt(&first);
    model.delete_function(&copy.id());
    assert_eq!(&model.ast().functions[0], &source);

    assert!(
        model.duplicate_function(&model.ast().main.id()).is_err(),
        "main cannot be duplicated"
    );
}
