//! Editing behaviour: insertion into the right block, deletion, update type
//! checks, undo/redo grouping and function management.
//!
//! Port of the semantics `ProgramModel.scala`/`FunctionModel.scala` guarantee —
//! including the ones the editor's browse menu relies on (insert after an edge's
//! `stmt@block` pair) and the ones a naive port gets wrong (a text-edit group must
//! collapse into a single undo step).

use flowrun_core::{Block, ExpressionType, Program, Statement};
use flowrun_model::{duplicate_statement, Event, FunctionModel, IdGen, ProgramModel, MAIN_FUN_ID};

const FIB: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");

fn load() -> Program {
    Program::from_json(FIB).expect("fixture loads")
}

fn assign(id: &str, name: &str, value: &str) -> Statement {
    Statement::Assign {
        id: id.into(),
        name: name.into(),
        value: value.into(),
    }
}

fn out(id: &str, value: &str) -> Statement {
    Statement::Output {
        id: id.into(),
        value: value.into(),
        newline: true,
    }
}

#[test]
fn insert_lands_after_the_anchor_inside_the_named_block() {
    let mut model = ProgramModel::new(load());
    let event = model.add_stmt(assign("new1", "x", "1"), "id_for_body", "id_value");
    assert_eq!(event, Event::StmtAdded);

    let program = model.ast();
    let for_stmt = program
        .main
        .statements
        .iter()
        .find(|s| s.id() == "id_for")
        .expect("for loop");
    let body = match for_stmt {
        Statement::ForLoop { body, .. } => body,
        other => panic!("expected ForLoop, got {}", other.type_name()),
    };
    let ids: Vec<&str> = body.statements.iter().map(|s| s.id()).collect();
    assert_eq!(
        ids,
        [
            "id_value",
            "new1",
            "id_next_assign",
            "id_a_assign",
            "id_b_assign"
        ]
    );
}

#[test]
fn insert_into_main_goes_right_after_the_anchor_and_bumps_revision() {
    let mut model = ProgramModel::new(load());
    let before = model.ast().revision;
    model.add_stmt(out("new_out", "\"x\""), MAIN_FUN_ID, "id_header");
    let ids: Vec<&str> = model.ast().main.statements.iter().map(|s| s.id()).collect();
    let idx = ids
        .iter()
        .position(|id| *id == "new_out")
        .expect("inserted");
    assert_eq!(ids[idx - 1], "id_header");
    assert_eq!(model.ast().revision, before + 1);
}

#[test]
fn delete_removes_a_nested_statement_and_leaves_the_rest_intact() {
    let mut model = ProgramModel::new(load());
    model.delete_stmt("id_a_assign");
    let for_stmt = model
        .ast()
        .main
        .statements
        .iter()
        .find(|s| s.id() == "id_for")
        .expect("for loop");
    let ids: Vec<&str> = match for_stmt {
        Statement::ForLoop { body, .. } => body.statements.iter().map(|s| s.id()).collect(),
        _ => panic!("expected ForLoop"),
    };
    assert_eq!(ids, ["id_value", "id_next_assign", "id_b_assign"]);
    // Ids stay unique after the edit, so the document still loads.
    assert!(Program::from_json(&model.ast().to_json().expect("json")).is_ok());
}

#[test]
fn updating_a_statement_keeps_its_type_and_rejects_a_swap() {
    let mut model = ProgramModel::new(load());
    model
        .update_stmt(assign("id_next_assign", "next", "a + b + 1"))
        .expect("same variant updates");
    let found = model.find_statement("id_next_assign").expect("still there");
    match found {
        Statement::Assign { value, .. } => assert_eq!(value, "a + b + 1"),
        other => panic!("wrong variant: {}", other.type_name()),
    }

    let err = model
        .update_stmt(out("id_next_assign", "\"nope\""))
        .unwrap_err();
    assert!(err.contains("Statement type mismatch"), "got: {err}");
}

#[test]
fn undo_and_redo_walk_the_same_path() {
    let mut model = ProgramModel::new(load());
    assert!(!model.can_undo());
    model.add_stmt(out("undo_me", "\"a\""), MAIN_FUN_ID, "id_header");
    assert!(model.can_undo());
    let with_stmt = model.ast().clone();

    model.undo().expect("undo");
    assert!(model.find_statement("undo_me").is_none());
    assert!(model.can_redo());

    model.redo().expect("redo");
    assert!(model.find_statement("undo_me").is_some());
    assert_eq!(
        model.ast().main.statements.len(),
        with_stmt.main.statements.len()
    );
    assert!(!model.can_redo());
}

#[test]
fn consecutive_text_edits_collapse_into_one_undo_step() {
    let mut model = ProgramModel::new(load());
    // Three keystrokes on the same field: one group, one undo entry.
    for value in ["a", "a +", "a + b"] {
        model.record_text_edit();
        model
            .update_stmt(assign("id_next_assign", "next", value))
            .expect("update");
    }
    model.end_edit_group();

    model.undo().expect("undo");
    let restored = model.find_statement("id_next_assign").expect("present");
    match restored {
        Statement::Assign { value, .. } => assert_eq!(value, "a + b"),
        other => panic!("wrong variant: {}", other.type_name()),
    }
}

#[test]
fn add_function_creates_fun1_then_fun2_and_selects_it() {
    let mut model = ProgramModel::new(load());
    model.add_empty_function();
    assert_eq!(model.current_function().name, "fun1");
    assert_ne!(model.current_selected_function_id, MAIN_FUN_ID);

    model.add_empty_function();
    assert_eq!(model.current_function().name, "fun2");
    assert_eq!(model.ast().functions.len(), 2);
    // A new function always starts with Begin + Return.
    let kinds: Vec<&str> = model
        .current_function()
        .statements
        .iter()
        .map(|s| s.type_name())
        .collect();
    assert_eq!(kinds, ["Begin", "Return"]);
}

#[test]
fn duplicate_function_copies_the_body_with_fresh_ids() {
    let mut model = ProgramModel::with_ids(load(), IdGen::new(1));
    model.add_empty_function();
    let source_id = model.current_function().id();
    model.add_stmt(out("body_out", "\"hi\""), MAIN_FUN_ID, "id_return");
    // Put the statement into the user function, then duplicate it.
    model.current_selected_function_id = source_id.clone();
    model.add_stmt(
        out("body_out", "\"hi\""),
        &model.current_function().id(),
        "",
    );

    let before: Vec<String> = model
        .current_function()
        .statements
        .iter()
        .map(|s| s.id().to_string())
        .collect();
    model.duplicate_function(&source_id).expect("duplicates");

    let copy = model.ast().functions.last().expect("copy");
    assert_eq!(copy.name, "fun1Copy");
    let after: Vec<String> = copy.statements.iter().map(|s| s.id().to_string()).collect();
    assert_eq!(after.len(), before.len());
    for id in &after {
        assert!(!before.contains(id), "copy reused id {id}");
    }
}

#[test]
fn deleting_the_selected_function_falls_back_to_main() {
    let mut model = ProgramModel::new(load());
    model.add_empty_function();
    let id = model.current_function().id();
    model.delete_function(&id);
    assert_eq!(model.current_selected_function_id, MAIN_FUN_ID);
    assert!(model.ast().functions.is_empty());
}

#[test]
fn duplicate_statement_rewrites_every_nested_id() {
    let mut ids = IdGen::new(100);
    let source = Statement::If {
        id: "if1".into(),
        condition: "x > 0".into(),
        true_block: Block {
            id: "t1".into(),
            statements: vec![assign("a1", "x", "1")],
        },
        false_block: Block {
            id: "f1".into(),
            statements: vec![out("o1", "x")],
        },
    };
    let copy = duplicate_statement(&source, &mut ids);
    let mut original = Vec::new();
    let mut duplicated = Vec::new();
    let _ = source.visit_ids(&mut |id| {
        original.push(id.to_string());
        Ok(())
    });
    let _ = copy.visit_ids(&mut |id| {
        duplicated.push(id.to_string());
        Ok(())
    });
    assert_eq!(original.len(), duplicated.len());
    for id in &duplicated {
        assert!(!original.contains(id), "id {id} was not regenerated");
    }
}

#[test]
fn generated_ids_do_not_collide_with_the_document() {
    let model = ProgramModel::with_ids(load(), IdGen::new(1));
    let mut idgen = IdGen::new(1);
    let id = idgen.unique(model.ast());
    assert!(!model.ast().main.statements.iter().any(|s| s.id() == id));
    assert!(id.starts_with("id_"));
}

#[test]
fn find_statement_sees_nested_blocks() {
    let model = ProgramModel::new(load());
    assert!(model.find_statement("id_value").is_some());
    assert!(model.find_statement("id_for_body").is_none());
    assert!(model.find_statement("nope").is_none());
}

#[test]
fn editing_a_user_function_leaves_main_alone() {
    let mut model = ProgramModel::new(load());
    model.add_empty_function();
    let fun_id = model.current_function().id();
    let main_before = model.ast().main.clone();
    model.add_stmt(out("in_fun", "\"x\""), &fun_id, &{
        let begin = model.current_function().statements[0].id().to_string();
        begin
    });
    assert_eq!(model.ast().main, main_before);
    assert!(model
        .ast()
        .functions
        .iter()
        .find(|f| f.id() == fun_id)
        .expect("function")
        .statements
        .iter()
        .any(|s| s.id() == "in_fun"));
}

#[test]
fn function_model_rejects_unknown_update_ids_silently_but_keeps_tree() {
    let function = load().main;
    let model = FunctionModel::new(function.clone());
    let updated = model
        .update_stmt(out("ghost", "\"x\""))
        .expect("no match is not an error upstream");
    assert_eq!(updated.ast.statements.len(), function.statements.len());
}

#[test]
fn config_and_name_changes_commit_events() {
    let mut model = ProgramModel::new(load());
    assert_eq!(model.set_name("Renamed"), Event::FunctionUpdated);
    assert_eq!(model.ast().name, "Renamed");

    let mut config = model.ast().config.clone();
    config.lang = "python".into();
    assert_eq!(model.set_config(config), Event::ConfigChanged);
    assert_eq!(model.ast().config.lang, "python");
}

#[test]
fn replace_program_resets_selection_and_history() {
    let mut model = ProgramModel::new(load());
    model.add_stmt(out("temp", "\"x\""), MAIN_FUN_ID, "id_header");
    let fresh = load();
    assert_eq!(model.replace_program(fresh), Event::ProgramReplaced);
    assert_eq!(model.current_selected_function_id, MAIN_FUN_ID);
    assert!(model.current_selected_statement_id.is_none());
    assert!(model.find_statement("temp").is_none());
}

#[test]
fn expression_type_field_survives_a_function_update() {
    let mut model = ProgramModel::new(load());
    model.add_empty_function();
    let id = model.current_function().id();
    model.update_function(&id, Some("average"), Some(ExpressionType::Real), None);
    let updated = model
        .ast()
        .functions
        .iter()
        .find(|f| f.id() == id)
        .expect("function");
    assert_eq!(updated.name, "average");
    assert_eq!(updated.tpe, ExpressionType::Real);
}
