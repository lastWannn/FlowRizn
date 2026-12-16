//! Port of `DotGeneratorTests.scala`.
//!
//! These assert the *geometry and edit targets* the editor depends on, not the
//! whitespace or the palette: a flowchart that renders but puts a merge circle in
//! the wrong row breaks insertion, so the coordinates are the contract.

use flowrun_core::{Block, ExpressionType, Function, Parameter, Statement};
use flowrun_layout::dot::generate;
use flowrun_layout::FlowRunTheme;

fn chart(stmts: Vec<Statement>) -> String {
    let mut all = vec![Statement::Begin { id: "begin".into() }];
    all.extend(stmts);
    all.push(Statement::Return {
        id: "return".into(),
        maybe_value: None,
    });
    let f = Function {
        raw_id: "main".into(),
        name: "main".into(),
        parameters: Vec::<Parameter>::new(),
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: all,
    };
    generate(&f, &FlowRunTheme::default())
}

fn branch(id: &str, yes: Vec<Statement>, no: Vec<Statement>) -> Statement {
    Statement::If {
        id: id.into(),
        condition: "x > 0".into(),
        true_block: Block {
            id: format!("{id}t"),
            statements: yes,
        },
        false_block: Block {
            id: format!("{id}f"),
            statements: no,
        },
    }
}

fn out(id: &str, value: &str) -> Statement {
    Statement::Output {
        id: id.into(),
        value: value.into(),
        newline: true,
    }
}

fn assign(id: &str, name: &str, value: &str) -> Statement {
    Statement::Assign {
        id: id.into(),
        name: name.into(),
        value: value.into(),
    }
}

fn comment(id: &str, text: &str) -> Statement {
    Statement::Comment {
        id: id.into(),
        text: text.into(),
    }
}

/// Read `pos="x,y!"` back out of the emitted geometry.
fn positions(dot: &str) -> std::collections::HashMap<String, (f64, f64)> {
    let mut map = std::collections::HashMap::new();
    for line in dot.lines() {
        let line = line.trim();
        let (name, rest) = match line.split_once(" [") {
            Some(parts) => parts,
            None => continue,
        };
        if let Some(idx) = rest.find("pos=\"") {
            let after = &rest[idx + 5..];
            if let Some(end) = after.find('"') {
                let raw = &after[..end];
                let raw = raw.trim_end_matches('!');
                let mut it = raw.split(',');
                if let (Some(x), Some(y)) = (it.next(), it.next()) {
                    if let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>()) {
                        map.insert(name.to_string(), (x, y));
                    }
                }
            }
        }
    }
    map
}

fn point(x: i32, y: i32) -> (f64, f64) {
    (f64::from(x) * 1.25, 10_000.0 - f64::from(y) * 0.9375)
}

fn edit_ids(dot: &str) -> std::collections::BTreeSet<String> {
    let mut set = std::collections::BTreeSet::new();
    let mut rest = dot;
    while let Some(idx) = rest.find("id=\"") {
        let after = &rest[idx + 4..];
        if let Some(end) = after.find('"') {
            let value = &after[..end];
            if value.contains('@') {
                set.insert(value.to_string());
            }
            rest = &after[end..];
        } else {
            break;
        }
    }
    set
}

fn set(items: &[&str]) -> std::collections::BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn defaults_keep_semantic_shapes_and_soft_palette() {
    let dot = chart(vec![
        assign("assign", "x", "1"),
        Statement::Input {
            id: "input".into(),
            name: "x".into(),
            prompt: None,
        },
        branch("if", vec![], vec![]),
    ]);
    assert!(dot.contains("node [penwidth=1.2"));
    assert!(dot.contains("style=\"filled\""));
    assert!(dot.contains("edge [penwidth=1.35"));
    assert!(dot.contains("color=\"#475569\""));
    assert!(dot.contains("assign [id=\"assign#Assign\""));
    assert!(dot.contains("shape=\"invtrapezium\""));
    assert!(dot.contains("shape=\"diamond\""));
}

#[test]
fn ordinary_decisions_retain_symmetric_branches_merge_and_insertion_targets() {
    let dot = chart(vec![branch(
        "a",
        vec![assign("yes", "x", "1")],
        vec![out("no", "x")],
    )]);
    let p = positions(&dot);
    assert_eq!(p["a"], point(0, 1));
    assert_eq!(p["yes"], point(1, 2));
    assert_eq!(p["no"], point(-1, 2));
    assert_eq!(p["end_a"], point(0, 3));
    assert_eq!(p["return"], point(0, 4));
    assert_eq!(
        edit_ids(&dot),
        set(&[
            "begin@fun-main",
            "a@at",
            "a@af",
            "yes@at",
            "no@af",
            "end_a@fun-main"
        ])
    );
    assert!(dot.contains("taillabel=\"true\""));
    assert!(dot.contains("taillabel=\"false\""));
}

#[test]
fn empty_decisions_and_long_labels_reserve_existing_space() {
    let empty = positions(&chart(vec![branch("a", vec![], vec![])]));
    assert_eq!(empty["end_a"], point(0, 2));

    let long = "x".repeat(40);
    let wide = positions(&chart(vec![Statement::If {
        id: "a".into(),
        condition: long,
        true_block: Block {
            id: "at".into(),
            statements: vec![],
        },
        false_block: Block {
            id: "af".into(),
            statements: vec![],
        },
    }]));
    assert_eq!(wide["true_dummy_up_a"], point(3, 1));
    assert_eq!(wide["false_dummy_up_a"], point(-3, 1));
}

#[test]
fn single_decisions_on_both_sides_align_and_retain_separate_merges() {
    let dot = chart(vec![branch(
        "a",
        vec![branch("b", vec![], vec![])],
        vec![branch("c", vec![], vec![])],
    )]);
    let p = positions(&dot);
    assert_eq!(p["b"], point(1, 1));
    assert_eq!(p["c"], point(-1, 1));
    assert_eq!(p["end_b"], point(1, 2));
    assert_eq!(p["end_c"], point(-1, 2));
    assert_eq!(p["end_a"], point(0, 2));
    assert_eq!(p["return"], point(0, 3));
    // `a` has an `if` on both sides, which is the compact-fork shape.
    assert!(dot.contains("end_a:s -> return:n"));
}

#[test]
fn while_and_for_retain_body_routing_and_following_positions() {
    let body = Block {
        id: "body".into(),
        statements: vec![assign("inc", "x", "x+1")],
    };
    let loops = vec![
        Statement::While {
            id: "loop".into(),
            condition: "true".into(),
            body: body.clone(),
        },
        Statement::ForLoop {
            id: "loop".into(),
            var_name: "i".into(),
            start: "0".into(),
            incr: "1".into(),
            end: "5".into(),
            body: body.clone(),
        },
    ];
    for stmt in loops {
        let dot = chart(vec![stmt]);
        let p = positions(&dot);
        assert_eq!(p["loop"], point(0, 1));
        assert_eq!(p["inc"], point(1, 2));
        assert_eq!(p["end_dummy_down_loop"], point(0, 3));
        assert_eq!(p["return"], point(0, 4));
    }
}

#[test]
fn do_while_starts_at_its_merge_circle() {
    let dot = chart(vec![Statement::DoWhile {
        id: "loop".into(),
        condition: "true".into(),
        body: Block {
            id: "body".into(),
            statements: vec![assign("inc", "x", "x+1")],
        },
    }]);
    let p = positions(&dot);
    assert_eq!(p["end_loop"], point(0, 1));
    assert_eq!(p["inc"], point(0, 2));
    assert_eq!(p["loop"], point(0, 3));
    assert_eq!(p["return"], point(0, 4));
    assert!(dot.contains("begin:s -> end_loop:n"));
}

#[test]
fn straight_chains_align_conditions_in_either_direction() {
    // Mirrors the Scala `chain(onTrue)`: the nested decision goes wherever the
    // chain continues, so a lane is recognised in either direction.
    for on_true in [false, true] {
        let inner = branch("c", vec![], vec![]);
        let middle = if on_true {
            branch("b", vec![inner], vec![])
        } else {
            branch("b", vec![], vec![inner])
        };
        let root = if on_true {
            branch("a", vec![middle], vec![out("chosen", "x")])
        } else {
            branch("a", vec![out("chosen", "x")], vec![middle])
        };
        let dot = chart(vec![root]);
        let p = positions(&dot);
        assert_eq!(p["a"].1, p["b"].1, "on_true={on_true}");
        assert_eq!(p["b"].1, p["c"].1, "on_true={on_true}");
        assert!((p["b"].0 - p["a"].0).abs() - 1.25 < 0.01);
        assert!((p["c"].0 - p["b"].0).abs() - 1.25 < 0.01);
        if on_true {
            assert!(p["a"].0 < p["b"].0 && p["b"].0 < p["c"].0);
        } else {
            assert!(p["a"].0 > p["b"].0 && p["b"].0 > p["c"].0);
        }
        assert_eq!(p["end_c"].1, p["end_b"].1);
        assert_eq!(p["end_b"].1, p["end_a"].1);
        assert!(p["end_a"].1 > p["return"].1);

        let continuing = if on_true { "t" } else { "f" };
        let outcome = if on_true { "f" } else { "t" };
        let side = if on_true { "e" } else { "w" };
        let entry = if on_true { "w" } else { "e" };
        assert!(
            dot.contains(&format!("a:{side} -> b:{entry} [id=\"a@a{continuing}\"")),
            "on_true={on_true}"
        );
        assert_eq!(
            edit_ids(&dot),
            set(&[
                "begin@fun-main",
                "a@at",
                "a@af",
                "b@bt",
                "b@bf",
                "c@ct",
                "c@cf",
                &format!("chosen@a{outcome}"),
                &format!("end_b@a{continuing}"),
                &format!("end_c@b{continuing}"),
                "end_a@fun-main",
            ])
        );
    }
}

#[test]
fn long_conditions_grow_column_spacing() {
    let child = Statement::If {
        id: "b".into(),
        condition: "x".repeat(18),
        true_block: Block {
            id: "bt".into(),
            statements: vec![],
        },
        false_block: Block {
            id: "bf".into(),
            statements: vec![],
        },
    };
    let root = Statement::If {
        id: "a".into(),
        condition: "x".repeat(18),
        true_block: Block {
            id: "at".into(),
            statements: vec![],
        },
        false_block: Block {
            id: "af".into(),
            statements: vec![child],
        },
    };
    let p = positions(&chart(vec![root]));
    assert!((p["b"].0 - p["a"].0).abs() >= 2.48 + 18.0 / 96.0);
}

#[test]
fn adding_a_statement_and_alternating_directions_keep_ordinary_nesting() {
    let original = branch(
        "a",
        vec![out("chosen", "x")],
        vec![branch("b", vec![], vec![branch("c", vec![], vec![])])],
    );
    let mut no = vec![comment("before", "keep")];
    if let Statement::If { false_block, .. } = &original {
        no.extend(false_block.statements.clone());
    }
    let extra = branch("a", vec![out("chosen", "x")], no);
    let p = positions(&chart(vec![extra]));
    assert!(p["a"].1 > p["b"].1);

    let alternate = branch(
        "a",
        vec![],
        vec![branch("b", vec![branch("c", vec![], vec![])], vec![])],
    );
    let q = positions(&chart(vec![alternate]));
    assert!(q["a"].1 > q["b"].1);
    assert!(q["b"].1 > q["c"].1);
}

#[test]
fn fixture_renders_with_stable_ids() {
    let json = include_str!("../../../fixtures/fibonacci_10.flowrun");
    let program = flowrun_core::Program::from_json(json).expect("fixture loads");
    let dot = generate(&program.main, &FlowRunTheme::default());
    assert!(dot.contains("id_begin [id=\"id_begin#Begin\""));
    assert!(dot.contains("id_for [id=\"id_for#ForLoop\""));
    assert!(dot.contains("id_value [id=\"id_value#Output\""));
    assert!(dot.contains("id_begin:s -> id_comment:n"));
    assert!(dot.contains("true_dummy_down_id_for -> true_dummy_down_left_id_for"));
    assert!(dot.contains("end_dummy_down_id_for -> id_return"));
    assert!(dot.contains("id_for:w -> false_dummy_up_id_for"));
}
