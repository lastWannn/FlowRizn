//! Port of the upstream `formatgen/DotGeneratorTests`.
//!
//! Reads the emitted geometry (`pos="x,y!"`) and edge ids (`id="stmt@block"`)
//! instead of comparing whitespace or colors, exactly like upstream.

use flowrun_core::Program;
use flowrun_core::{Block, ExpressionType, Function, Statement};
use flowrun_layout::generate_dot;
use flowrun_model::ProgramModel;

fn block(id: &str, statements: Vec<Statement>) -> Block {
    Block {
        id: id.into(),
        statements,
    }
}

fn output(id: &str, value: &str, newline: bool) -> Statement {
    Statement::Output {
        id: id.into(),
        value: value.into(),
        newline,
    }
}

fn chart(stmts: Vec<Statement>) -> String {
    let mut statements = vec![Statement::Begin { id: "begin".into() }];
    statements.extend(stmts);
    statements.push(Statement::Return {
        id: "return".into(),
        maybe_value: None,
    });
    let f = Function {
        raw_id: "main".into(),
        name: "main".into(),
        parameters: vec![],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements,
    };
    generate_dot(&f)
}

/// Extract `<node> [... pos="x,y!" ...]` into a map, like upstream's regex.
fn positions(dot: &str) -> std::collections::HashMap<String, (f64, f64)> {
    let mut out = std::collections::HashMap::new();
    for line in dot.lines() {
        let line = line.trim();
        let Some(bracket) = line.find(" [") else {
            continue;
        };
        let name = line[..bracket].trim();
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let Some(p) = line.find("pos=\"") else {
            continue;
        };
        let rest = &line[p + 5..];
        let Some(end) = rest.find('!') else { continue };
        let coords = &rest[..end];
        let Some((x, y)) = coords.split_once(',') else {
            continue;
        };
        if let (Ok(x), Ok(y)) = (x.trim().parse::<f64>(), y.trim().parse::<f64>()) {
            out.insert(name.to_string(), (x, y));
        }
    }
    out
}

fn point(x: i32, y: i32) -> (f64, f64) {
    (x as f64 * 1.25, 10000.0 - y as f64 * 0.9375)
}

fn if_with_condition(
    id: &str,
    condition: String,
    yes: Vec<Statement>,
    no: Vec<Statement>,
) -> Statement {
    Statement::If {
        id: id.into(),
        condition,
        true_block: block(&format!("{id}t"), yes),
        false_block: block(&format!("{id}f"), no),
    }
}

fn branch(id: &str, yes: Vec<Statement>, no: Vec<Statement>) -> Statement {
    Statement::If {
        id: id.into(),
        condition: "x > 0".into(),
        true_block: block(&format!("{id}t"), yes),
        false_block: block(&format!("{id}f"), no),
    }
}

fn edit_ids(dot: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let mut rest = dot;
    while let Some(start) = rest.find("id=\"") {
        rest = &rest[start + 4..];
        if let Some(end) = rest.find('"') {
            let value = &rest[..end];
            if value.contains('@') {
                out.insert(value.to_string());
            }
            rest = &rest[end..];
        } else {
            break;
        }
    }
    out
}

fn chain(on_true: bool) -> Statement {
    // Upstream: `link(id, yes, no) = if onTrue then branch(id, no, yes) else branch(id, yes, no)`
    // with `branch(id, yes, no) = If(id, "x > 0", Block(id+"t", yes), Block(id+"f", no))`.
    let c = branch("c", vec![], vec![]);
    let b = if on_true {
        branch("b", vec![c], vec![])
    } else {
        branch("b", vec![], vec![c])
    };
    if on_true {
        branch("a", vec![b], vec![output("chosen", "x", true)])
    } else {
        branch("a", vec![output("chosen", "x", true)], vec![b])
    }
}

/// Insert through the real model at every editable edge, like CtxMenu does.
fn check_insertion_targets(root: &Statement, dot: &str) {
    for id in edit_ids(dot) {
        let (after, target_block) = id.split_once('@').unwrap();
        let after = after.strip_prefix("end_").unwrap_or(after);
        let main = Function {
            raw_id: "main".into(),
            name: "main".into(),
            parameters: vec![],
            tpe: ExpressionType::Void,
            return_struct_name: None,
            statements: vec![
                Statement::Begin { id: "begin".into() },
                root.clone(),
                Statement::Return {
                    id: "return".into(),
                    maybe_value: None,
                },
            ],
        };
        let prog = Program {
            id: "p".into(),
            name: "p".into(),
            config: Default::default(),
            main,
            functions: vec![],
            structs: Vec::new(),
            version: "0.3".into(),
            revision: 1,
        };
        let mut model = ProgramModel::new(prog);
        let ins = Statement::Comment {
            id: "inserted".into(),
            text: "new".into(),
        };
        model.add_stmt(ins, target_block, after);

        let statements: Vec<Statement> = if target_block == "fun-main" {
            model.current_function().statements
        } else {
            let parent = model
                .find_statement(&target_block[..target_block.len() - 1])
                .unwrap();
            match parent {
                Statement::If {
                    true_block,
                    false_block,
                    ..
                } => {
                    if target_block.ends_with('t') {
                        true_block.statements
                    } else {
                        false_block.statements
                    }
                }
                other => panic!("block parent should be an If, got {other:?}"),
            }
        };
        // Upstream uses `indexWhere`, which is -1 when the anchor is missing;
        // `patch(0, …)` then prepends, and `index + 1 == 0` still lands on the
        // inserted statement.
        let index = statements
            .iter()
            .position(|s| s.id() == after)
            .map(|i| i as i64)
            .unwrap_or(-1);
        assert_eq!(
            statements[(index + 1) as usize].id(),
            "inserted",
            "insertion target {id}"
        );
    }
}

#[test]
fn diagram_defaults_soften_the_palette_without_changing_semantic_shapes() {
    let dot = chart(vec![
        Statement::Assign {
            id: "assign".into(),
            name: "x".into(),
            value: "1".into(),
        },
        Statement::Input {
            id: "input".into(),
            name: "x".into(),
            prompt: None,
        },
        branch("if", vec![], vec![]),
    ]);
    assert!(dot.contains("node [penwidth=1.2"), "{dot}");
    assert!(dot.contains("style=\"filled\""), "{dot}");
    assert!(dot.contains("edge [penwidth=1.35"), "{dot}");
    assert!(dot.contains("color=\"#475569\""), "{dot}");
    assert!(dot.contains("assign [id=\"assign#Assign\""), "{dot}");
    assert!(dot.contains("shape=\"invtrapezium\""), "{dot}");
    assert!(dot.contains("shape=\"diamond\""), "{dot}");
}

#[test]
fn ordinary_decisions_retain_symmetric_branches_merge_and_insertion_targets() {
    let dot = chart(vec![branch(
        "a",
        vec![Statement::Assign {
            id: "yes".into(),
            name: "x".into(),
            value: "1".into(),
        }],
        vec![output("no", "x", true)],
    )]);
    let p = positions(&dot);
    assert_eq!(p["a"], point(0, 1));
    assert_eq!(p["yes"], point(1, 2));
    assert_eq!(p["no"], point(-1, 2));
    assert_eq!(p["end_a"], point(0, 3));
    assert_eq!(p["return"], point(0, 4));
    let expected: std::collections::BTreeSet<String> = [
        "begin@fun-main",
        "a@at",
        "a@af",
        "yes@at",
        "no@af",
        "end_a@fun-main",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(edit_ids(&dot), expected, "{dot}");
    assert!(dot.contains("taillabel=\"true\""), "{dot}");
    assert!(dot.contains("taillabel=\"false\""), "{dot}");
}

#[test]
fn empty_decisions_and_long_labels_reserve_existing_space() {
    let empty = positions(&chart(vec![branch("a", vec![], vec![])]));
    assert_eq!(empty["end_a"], point(0, 2));

    let long_condition = "x".repeat(40);
    let wide = positions(&chart(vec![if_with_condition(
        "a",
        long_condition,
        vec![],
        vec![],
    )]));
    assert_eq!(wide["true_dummy_up_a"], point(3, 1), "{wide:?}");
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
    let expected: std::collections::BTreeSet<String> = [
        "begin@fun-main",
        "a@at",
        "a@af",
        "b@bt",
        "b@bf",
        "c@ct",
        "c@cf",
        "end_b@at",
        "end_c@af",
        "end_a@fun-main",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(edit_ids(&dot), expected, "{dot}");
    assert!(dot.contains("a:e -> b:w"), "{dot}");
    assert!(dot.contains("a:w -> c:e"), "{dot}");
    assert!(dot.contains("end_b:w -> end_a:e"), "{dot}");
    assert!(dot.contains("end_c:e -> end_a:w"), "{dot}");

    let root = branch(
        "a",
        vec![branch("b", vec![], vec![])],
        vec![branch("c", vec![], vec![])],
    );
    check_insertion_targets(&root, &dot);
}

#[test]
fn while_for_and_do_while_retain_body_return_routing_and_positions() {
    let body = block(
        "body",
        vec![Statement::Assign {
            id: "inc".into(),
            name: "x".into(),
            value: "x+1".into(),
        }],
    );
    for loop_stmt in [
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
    ] {
        let dot = chart(vec![loop_stmt]);
        let p = positions(&dot);
        assert_eq!(p["loop"], point(0, 1), "{dot}");
        assert_eq!(p["inc"], point(1, 2));
        assert_eq!(p["end_dummy_down_loop"], point(0, 3));
        let expected: std::collections::BTreeSet<String> =
            ["begin@fun-main", "loop@body", "inc@body", "loop@fun-main"]
                .into_iter()
                .map(String::from)
                .collect();
        assert_eq!(edit_ids(&dot), expected, "{dot}");
    }

    let dot = chart(vec![Statement::DoWhile {
        id: "loop".into(),
        condition: "true".into(),
        body,
    }]);
    let p = positions(&dot);
    assert_eq!(p["end_loop"], point(0, 1));
    assert_eq!(p["inc"], point(0, 2));
    assert_eq!(p["loop"], point(0, 3));
    assert_eq!(p["return"], point(0, 4));
    assert!(dot.contains("begin:s -> end_loop:n"), "{dot}");
    let expected: std::collections::BTreeSet<String> =
        ["begin@fun-main", "loop@body", "inc@body", "loop@fun-main"]
            .into_iter()
            .map(String::from)
            .collect();
    assert_eq!(edit_ids(&dot), expected, "{dot}");
}

#[test]
fn straight_chains_align_conditions_and_preserve_editable_intervals() {
    for on_true in [false, true] {
        let root = chain(on_true);
        let dot = chart(vec![root]);
        let p = positions(&dot);
        assert_eq!(p["a"].1, p["b"].1, "{dot}");
        assert_eq!(p["b"].1, p["c"].1);
        assert_eq!((p["b"].0 - p["a"].0).abs(), 1.25);
        assert_eq!((p["c"].0 - p["b"].0).abs(), 1.25);
        if on_true {
            assert!(p["a"].0 < p["b"].0 && p["b"].0 < p["c"].0, "{p:?}");
        } else {
            assert!(p["a"].0 > p["b"].0 && p["b"].0 > p["c"].0, "{p:?}");
        }
        assert_eq!(p["end_c"].1, p["end_b"].1);
        assert_eq!(p["end_b"].1, p["end_a"].1);
        assert!(p["end_a"].1 > p["return"].1);

        let continuing = if on_true { "t" } else { "f" };
        let outcome = if on_true { "f" } else { "t" };
        let expected: std::collections::BTreeSet<String> = [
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
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(edit_ids(&dot), expected, "{dot}");

        let side = if on_true { "e" } else { "w" };
        let entry = if on_true { "w" } else { "e" };
        assert!(
            dot.contains(&format!("a:{side} -> b:{entry} [id=\"a@a{continuing}\"")),
            "{dot}"
        );
        assert!(dot.contains(&format!("taillabel=\"{}\"", on_true)), "{dot}");

        check_insertion_targets(&chain(on_true), &dot);
    }
}

#[test]
fn branches_allow_unequal_bodies_and_outward_chains_without_overlap() {
    let yes = branch(
        "b",
        vec![branch("d", vec![], vec![])],
        vec![output("wide", &"x".repeat(60), true)],
    );
    let no = branch(
        "c",
        vec![Statement::While {
            id: "loop".into(),
            condition: "true".into(),
            body: block("body", vec![]),
        }],
        vec![],
    );
    let p = positions(&chart(vec![branch("a", vec![yes], vec![no])]));
    assert_eq!(p["a"].1, p["b"].1);
    assert_eq!(p["a"].1, p["c"].1);
    assert_eq!(p["b"].1, p["d"].1);
    assert!(p["c"].0 < p["a"].0, "{p:?}");
    assert!(p["a"].0 < p["b"].0);
    assert!(p["b"].0 < p["d"].0);
    assert!(p["end_a"].1 < p["end_dummy_down_loop"].1);
    assert_eq!(p["end_a"].1, p["end_b"].1);
    assert_eq!(p["end_a"].1, p["end_c"].1);
    assert_eq!(p["end_a"].1, p["end_d"].1);
}

#[test]
fn long_conditions_grow_the_column_spacing_to_fit_widths() {
    let child = if_with_condition("b", "x".repeat(18), vec![], vec![]);
    let root = if_with_condition("a", "x".repeat(18), vec![], vec![child]);
    let p = positions(&chart(vec![root]));
    let distance = (p["b"].0 - p["a"].0).abs();
    assert!(
        distance >= 2.48 + 18.0 / 96.0,
        "diamonds are 2.48in wide plus clearance: {distance}"
    );
}

#[test]
fn adding_statements_and_alternating_directions_retain_nesting() {
    let original = chain(false);
    let extra = match &original {
        Statement::If {
            id,
            condition,
            false_block,
            ..
        } => Statement::If {
            id: id.clone(),
            condition: condition.clone(),
            true_block: block(&format!("{id}t"), vec![]),
            false_block: Block {
                statements: vec![comment_with("before", "keep")]
                    .into_iter()
                    .chain(false_block.statements.clone())
                    .collect(),
                ..false_block.clone()
            },
        },
        other => panic!("chain should be an If: {other:?}"),
    };
    let p = positions(&chart(vec![extra]));
    assert!(p["a"].1 > p["b"].1, "{p:?}");

    let alternate = branch(
        "a",
        vec![],
        vec![branch("b", vec![branch("c", vec![], vec![])], vec![])],
    );
    let q = positions(&chart(vec![alternate]));
    assert!(q["a"].1 > q["b"].1, "{q:?}");
    assert!(q["b"].1 > q["c"].1);
}

fn comment_with(id: &str, text: &str) -> Statement {
    Statement::Comment {
        id: id.into(),
        text: text.into(),
    }
}

#[test]
fn long_outcomes_and_loops_reserve_room_for_neighbouring_lanes() {
    let body = vec![Statement::While {
        id: "loop".into(),
        condition: "true".into(),
        body: block("body", vec![output("wide", &"x".repeat(90), true)]),
    }];
    let root = branch(
        "outer",
        vec![
            Statement::Comment {
                id: "lead".into(),
                text: "before choices".into(),
            },
            branch_with_body(false, body),
        ],
        vec![output("neighbor", "x", true)],
    );
    let p = positions(&chart(vec![root]));
    assert!(p["neighbor"].0 < p["choice_dummy_up_c"].0, "{p:?}");
    assert!(p["end_a"].1 < p["end_dummy_down_loop"].1);
    assert!(p["end_outer"].1 < p["end_a"].1);
    assert!(p["return"].1 < p["end_outer"].1);
}

/// `chain(false)` whose chosen-output body is replaced by `body`.
fn branch_with_body(on_true: bool, body: Vec<Statement>) -> Statement {
    let c = branch("c", vec![], vec![]);
    let b = if on_true {
        branch("b", vec![c], vec![])
    } else {
        branch("b", vec![], vec![c])
    };
    if on_true {
        branch("a", vec![b], body)
    } else {
        branch("a", body, vec![b])
    }
}
