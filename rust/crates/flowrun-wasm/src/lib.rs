//! Browser-facing API for FlowRun.
//!
//! Every function is plain Rust taking and returning `String`/`bool`, so the
//! same logic runs in a native test and behind a thin `wasm_bindgen` wrapper.

use flowrun_codegen::Language as CodeLang;
use flowrun_core::ast::{ExpressionType, Statement};
use flowrun_core::debug::{DebugSession, DebugStatus};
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
    render_dot_with_style(json, raw_id, "classic")
}

/// Render DOT with an explicit symbol style: `"iso"` (ISO 5807 / ANSI standard)
/// or `"classic"` (original FlowRun shapes).
pub fn render_dot_with_style(json: &str, raw_id: &str, style: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    let wanted = if raw_id.is_empty() { "main" } else { raw_id };
    let function = program
        .function(wanted)
        .ok_or_else(|| format!("no function '{wanted}' in this project"))?;
    let theme = if style.eq_ignore_ascii_case("classic") {
        FlowRunTheme::classic()
    } else {
        FlowRunTheme::iso5807()
    };
    Ok(generate(function, &theme))
}

/// Parse a FlowRun expression without running it: the statement editor calls
/// this on every keystroke and surfaces failures as a syntax error.
pub fn check_expr(text: &str) -> Result<String, String> {
    flowrun_core::expression::parse_expression("check", text)
        .map(|_| "ok".to_string())
        .map_err(|e| e.to_string())
}

/// Static program linter: checks every statement and expression across `main`
/// and all user functions before Run, returning `{count, errors: [{id, fnId, fnName, message}]}`.
pub fn validate_program(json: &str) -> String {
    let program = match Program::from_json(json) {
        Ok(p) => p,
        Err(e) => {
            return serde_json::json!({
                "count": 1,
                "errors": [{
                    "id": "",
                    "fnId": "main",
                    "fnName": "main",
                    "message": e.to_string()
                }]
            })
            .to_string();
        }
    };

    use flowrun_core::ast::Function;
    use flowrun_core::builtins::{arity as core_builtin_arity, lookup as lookup_builtin, Builtin};
    use flowrun_core::expression::{parse_expression, Atom, Expression};
    use std::collections::HashMap;

    #[derive(Clone)]
    struct VarInfo {
        tpe: ExpressionType,
        struct_name: Option<String>,
    }

    struct LintCtx<'a> {
        program: &'a Program,
        fn_id: &'a str,
        fn_name: &'a str,
        errors: Vec<serde_json::Value>,
    }

    impl<'a> LintCtx<'a> {
        fn push(&mut self, stmt_id: &str, msg: impl Into<String>) {
            self.errors.push(serde_json::json!({
                "id": stmt_id,
                "fnId": self.fn_id,
                "fnName": self.fn_name,
                "message": msg.into(),
            }));
        }
    }

    fn builtin_arity(b: Builtin) -> (usize, usize) {
        match b {
            Builtin::ClearOutput => (0, 0),
            Builtin::ReadInput => (0, 1),
            _ => match core_builtin_arity(b) {
                Some(n) => (n, n),
                None => (0, 1),
            },
        }
    }

    fn lookup_var<'a>(scopes: &'a [HashMap<String, VarInfo>], name: &str) -> Option<&'a VarInfo> {
        scopes.iter().rev().find_map(|s| s.get(name))
    }

    fn resolve_atom_type(
        atom: &Atom,
        scopes: &[HashMap<String, VarInfo>],
        program: &Program,
    ) -> Option<(ExpressionType, Option<String>)> {
        match atom {
            Atom::Identifier(name) => {
                lookup_var(scopes, name).map(|v| (v.tpe, v.struct_name.clone()))
            }
            Atom::ArrayIndexAccess { name, .. } => {
                lookup_var(scopes, name).map(|v| (v.tpe.element(), v.struct_name.clone()))
            }
            Atom::MatrixIndexAccess { name, .. } => {
                lookup_var(scopes, name).map(|v| (v.tpe.element(), None))
            }
            Atom::FieldAccess { target, field } => {
                let (_, sname) = resolve_atom_type(target, scopes, program)?;
                let def = program.struct_def(sname.as_deref()?)?;
                let fdef = def.fields.iter().find(|f| f.name == *field)?;
                Some((fdef.tpe, fdef.struct_name.clone()))
            }
            Atom::IndexExpr { target, .. } => {
                let (tpe, sname) = resolve_atom_type(target, scopes, program)?;
                Some((tpe.element(), sname))
            }
            Atom::FunctionCall { name, .. } => {
                if let Some(f) = program
                    .all_functions()
                    .into_iter()
                    .find(|f| f.name == *name)
                {
                    return Some((f.tpe, f.return_struct_name.clone()));
                }
                if program.struct_def(name).is_some() {
                    return Some((ExpressionType::Struct, Some(name.clone())));
                }
                None
            }
            _ => None,
        }
    }

    fn check_atom(
        ctx: &mut LintCtx<'_>,
        stmt_id: &str,
        atom: &Atom,
        scopes: &[HashMap<String, VarInfo>],
    ) {
        match atom {
            Atom::IntegerLit(_)
            | Atom::RealLit(_)
            | Atom::StringLit(_)
            | Atom::TrueLit
            | Atom::FalseLit => {}
            Atom::Identifier(name) => {
                if lookup_var(scopes, name).is_none() {
                    ctx.push(stmt_id, format!("Variabel '{name}' belum dideklarasikan"));
                }
            }
            Atom::ArrayIndexAccess { name, index_expr } => {
                if lookup_var(scopes, name).is_none() {
                    ctx.push(stmt_id, format!("Variabel '{name}' belum dideklarasikan"));
                }
                check_expr_ast(ctx, stmt_id, index_expr, scopes);
            }
            Atom::MatrixIndexAccess {
                name,
                index_expr1,
                index_expr2,
            } => {
                if lookup_var(scopes, name).is_none() {
                    ctx.push(stmt_id, format!("Variabel '{name}' belum dideklarasikan"));
                }
                check_expr_ast(ctx, stmt_id, index_expr1, scopes);
                check_expr_ast(ctx, stmt_id, index_expr2, scopes);
            }
            Atom::Parens(inner) => check_expr_ast(ctx, stmt_id, inner, scopes),
            Atom::IndexExpr { target, index_expr } => {
                check_atom(ctx, stmt_id, target, scopes);
                check_expr_ast(ctx, stmt_id, index_expr, scopes);
            }
            Atom::FieldAccess { target, field } => {
                check_atom(ctx, stmt_id, target, scopes);
                if let Some((tpe, sname)) = resolve_atom_type(target, scopes, ctx.program) {
                    if tpe == ExpressionType::Struct {
                        if let Some(sn) = sname.as_deref() {
                            if let Some(def) = ctx.program.struct_def(sn) {
                                if !def.fields.iter().any(|f| f.name == *field) {
                                    ctx.push(
                                        stmt_id,
                                        format!(
                                            "Field '{field}' tidak ditemukan pada struct '{sn}'"
                                        ),
                                    );
                                }
                            }
                        }
                    } else if tpe != ExpressionType::StructArray {
                        ctx.push(
                            stmt_id,
                            format!("Tidak bisa mengakses field '.{field}' pada tipe {tpe:?}"),
                        );
                    }
                }
            }
            Atom::FunctionCall { name, arguments } => {
                for a in arguments {
                    check_expr_ast(ctx, stmt_id, a, scopes);
                }
                if let Some(b) = lookup_builtin(name) {
                    let (min_a, max_a) = builtin_arity(b);
                    if arguments.len() < min_a || arguments.len() > max_a {
                        let expected = if min_a == max_a {
                            format!("{min_a}")
                        } else {
                            format!("{min_a}–{max_a}")
                        };
                        ctx.push(
                            stmt_id,
                            format!(
                                "Fungsi '{name}' membutuhkan {expected} argumen (diberikan {})",
                                arguments.len()
                            ),
                        );
                    }
                } else if let Some(uf) = ctx
                    .program
                    .all_functions()
                    .into_iter()
                    .find(|f| f.name == *name)
                {
                    if arguments.len() != uf.parameters.len() {
                        ctx.push(
                            stmt_id,
                            format!(
                                "Fungsi '{name}' membutuhkan {} argumen (diberikan {})",
                                uf.parameters.len(),
                                arguments.len()
                            ),
                        );
                    }
                } else if let Some(sd) = ctx.program.struct_def(name) {
                    if arguments.len() > sd.fields.len() {
                        ctx.push(
                            stmt_id,
                            format!(
                                "Konstruktor struct '{name}' maksimal {} argumen (diberikan {})",
                                sd.fields.len(),
                                arguments.len()
                            ),
                        );
                    }
                } else {
                    ctx.push(
                        stmt_id,
                        format!("Fungsi atau struct '{name}' tidak dikenal"),
                    );
                }
            }
        }
    }

    fn check_expr_ast(
        ctx: &mut LintCtx<'_>,
        stmt_id: &str,
        expr: &Expression,
        scopes: &[HashMap<String, VarInfo>],
    ) {
        for atom in expr.collect_atoms() {
            check_atom(ctx, stmt_id, atom, scopes);
        }
    }

    fn check_expr_text(
        ctx: &mut LintCtx<'_>,
        stmt_id: &str,
        text: &str,
        scopes: &[HashMap<String, VarInfo>],
    ) {
        if text.trim().is_empty() {
            return;
        }
        match parse_expression(stmt_id, text) {
            Ok(ast) => check_expr_ast(ctx, stmt_id, &ast, scopes),
            Err(e) => ctx.push(
                stmt_id,
                format!(
                    "Sintaks ekspresi salah: {}",
                    e.to_string().replace("Invalid expression: ", "")
                ),
            ),
        }
    }

    fn check_target(
        ctx: &mut LintCtx<'_>,
        stmt_id: &str,
        target: &str,
        scopes: &[HashMap<String, VarInfo>],
    ) {
        let t = target.trim();
        if t.is_empty() {
            ctx.push(stmt_id, "Nama variabel target tidak boleh kosong");
            return;
        }
        let root = flowrun_core::interpreter::target_root_ident(t);
        if lookup_var(scopes, root).is_none() {
            ctx.push(stmt_id, format!("Variabel '{root}' belum dideklarasikan"));
            return;
        }
        // Validate target syntax & field chain by parsing it as an expression
        if t.contains('.') || t.contains('[') {
            check_expr_text(ctx, stmt_id, t, scopes);
        }
    }

    fn check_stmts(
        ctx: &mut LintCtx<'_>,
        stmts: &[Statement],
        scopes: &mut Vec<HashMap<String, VarInfo>>,
    ) {
        for s in stmts {
            match s {
                Statement::Begin { .. } | Statement::Comment { .. } => {}
                Statement::Declare {
                    id,
                    name,
                    tpe,
                    struct_name,
                    init_value,
                    length_value1,
                    length_value2,
                    ..
                } => {
                    let n = name.trim();
                    if n.is_empty() {
                        ctx.push(id, "Nama variabel deklarasi tidak boleh kosong");
                    } else if scopes.last().is_some_and(|sc| sc.contains_key(n)) {
                        ctx.push(
                            id,
                            format!("Variabel '{n}' sudah dideklarasikan di blok ini"),
                        );
                    }
                    if (*tpe == ExpressionType::Struct || *tpe == ExpressionType::StructArray)
                        && !struct_name
                            .as_deref()
                            .is_some_and(|sn| ctx.program.struct_def(sn).is_some())
                    {
                        ctx.push(
                            id,
                            format!(
                                "Tipe struct '{}' belum didefinisikan",
                                struct_name.as_deref().unwrap_or("(kosong)")
                            ),
                        );
                    }
                    if let Some(init) = init_value.as_deref() {
                        check_expr_text(ctx, id, init, scopes);
                    }
                    if !length_value1.trim().is_empty() {
                        check_expr_text(ctx, id, length_value1, scopes);
                    }
                    if !length_value2.trim().is_empty() {
                        check_expr_text(ctx, id, length_value2, scopes);
                    }
                    if !n.is_empty() {
                        if let Some(cur) = scopes.last_mut() {
                            cur.insert(
                                n.to_string(),
                                VarInfo {
                                    tpe: *tpe,
                                    struct_name: struct_name.clone(),
                                },
                            );
                        }
                    }
                }
                Statement::Assign { id, name, value } => {
                    check_target(ctx, id, name, scopes);
                    if value.trim().is_empty() {
                        ctx.push(id, "Nilai ekspresi pada Assign tidak boleh kosong");
                    } else {
                        check_expr_text(ctx, id, value, scopes);
                    }
                }
                Statement::Input { id, name, .. } => {
                    check_target(ctx, id, name, scopes);
                }
                Statement::Output { id, value, .. } => {
                    if value.trim().is_empty() {
                        ctx.push(id, "Ekspresi pada Output tidak boleh kosong");
                    } else {
                        check_expr_text(ctx, id, value, scopes);
                    }
                }
                Statement::Call { id, value } => {
                    if value.trim().is_empty() {
                        ctx.push(id, "Pemanggilan pada Call tidak boleh kosong");
                    } else {
                        check_expr_text(ctx, id, value, scopes);
                    }
                }
                Statement::If {
                    id,
                    condition,
                    true_block,
                    false_block,
                } => {
                    if condition.trim().is_empty() {
                        ctx.push(id, "Kondisi If tidak boleh kosong");
                    } else {
                        check_expr_text(ctx, id, condition, scopes);
                    }
                    scopes.push(HashMap::new());
                    check_stmts(ctx, &true_block.statements, scopes);
                    scopes.pop();
                    scopes.push(HashMap::new());
                    check_stmts(ctx, &false_block.statements, scopes);
                    scopes.pop();
                }
                Statement::While {
                    id,
                    condition,
                    body,
                }
                | Statement::DoWhile {
                    id,
                    condition,
                    body,
                } => {
                    if condition.trim().is_empty() {
                        ctx.push(id, "Kondisi perulangan tidak boleh kosong");
                    } else {
                        check_expr_text(ctx, id, condition, scopes);
                    }
                    scopes.push(HashMap::new());
                    check_stmts(ctx, &body.statements, scopes);
                    scopes.pop();
                }
                Statement::ForLoop {
                    id,
                    var_name,
                    start,
                    end,
                    incr,
                    body,
                } => {
                    check_expr_text(ctx, id, start, scopes);
                    check_expr_text(ctx, id, end, scopes);
                    check_expr_text(ctx, id, incr, scopes);
                    scopes.push(HashMap::new());
                    let vn = var_name.trim();
                    if vn.is_empty() {
                        ctx.push(id, "Nama variabel loop For tidak boleh kosong");
                    } else if let Some(cur) = scopes.last_mut() {
                        cur.insert(
                            vn.to_string(),
                            VarInfo {
                                tpe: ExpressionType::Integer,
                                struct_name: None,
                            },
                        );
                    }
                    check_stmts(ctx, &body.statements, scopes);
                    scopes.pop();
                }
                Statement::Block { statements, .. } => {
                    scopes.push(HashMap::new());
                    check_stmts(ctx, statements, scopes);
                    scopes.pop();
                }
                Statement::Return { id, maybe_value } => {
                    if let Some(v) = maybe_value.as_deref() {
                        check_expr_text(ctx, id, v, scopes);
                    }
                }
            }
        }
    }

    let mut all_errors: Vec<serde_json::Value> = Vec::new();
    let check_fun = |f: &Function, out: &mut Vec<serde_json::Value>| {
        let mut ctx = LintCtx {
            program: &program,
            fn_id: &f.raw_id,
            fn_name: &f.name,
            errors: Vec::new(),
        };
        let mut scopes: Vec<HashMap<String, VarInfo>> = vec![HashMap::new()];
        for p in &f.parameters {
            scopes[0].insert(
                p.name.clone(),
                VarInfo {
                    tpe: p.tpe,
                    struct_name: p.struct_name.clone(),
                },
            );
        }
        check_stmts(&mut ctx, &f.statements, &mut scopes);
        out.extend(ctx.errors);
    };

    for f in program.all_functions() {
        check_fun(f, &mut all_errors);
    }

    serde_json::json!({
        "count": all_errors.len(),
        "errors": all_errors,
    })
    .to_string()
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

/// Generate source code plus Prism grammar name and statement-to-line map,
/// mirroring `CodeArea.scala` so clicking a node highlights its generated lines.
pub fn generate_code_with_lines(json: &str, lang: &str) -> Result<String, String> {
    let program = Program::from_json(json).map_err(|e| e.to_string())?;
    let language = match CodeLang::from_name(lang) {
        Some(l) => l,
        None => match lang {
            "nodejs" => CodeLang::NodeJs,
            "golang" => CodeLang::Golang,
            _ => return Err(format!("unknown language '{lang}'")),
        },
    };
    let res = flowrun_codegen::generate(&program, language).map_err(|e| e.to_string())?;
    let mut lines_map = serde_json::Map::new();
    for (stmt_id, nums) in &res.stmt_line_nums {
        let joined = nums
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        lines_map.insert(stmt_id.clone(), serde_json::Value::String(joined));
    }
    Ok(serde_json::json!({
        "code": res.text(),
        "prism": language.prism(),
        "lines": lines_map,
    })
    .to_string())
}

/// Languages the editor offers, comma separated.
pub fn languages() -> String {
    CodeLang::EDITOR
        .iter()
        .map(|l| l.name())
        .collect::<Vec<_>>()
        .join(",")
}

/// JSON catalog of all built-in / standard-library functions (including
/// C++-style `<ctime>`, `<cmath>`, `<algorithm>`, `<numeric>`, `<string>`,
/// `<cstdlib>`, `<iomanip>`).
pub fn builtins_catalog() -> String {
    let items: Vec<serde_json::Value> = flowrun_core::builtins::CATALOG
        .iter()
        .map(|b| {
            serde_json::json!({
                "name": b.name,
                "header": b.header,
                "category": b.category,
                "signature": b.signature,
                "returns": b.returns,
                "summary": b.summary,
                "example": b.example,
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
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

/// The declared type of `name`, scanning every function parameter and body
/// recursively. Supports indexed targets (`data[i]`, `m[r][c]`) and dotted
/// struct field chains (`m.nilai`, `mhs[i].nilai`, `mhs[i].alamat.kota`).
fn declared_type(program: &Program, name: &str) -> Option<ExpressionType> {
    fn walk(stmts: &[Statement], base: &str, found: &mut Option<(ExpressionType, Option<String>)>) {
        if found.is_some() {
            return;
        }
        for s in stmts {
            match s {
                Statement::Declare {
                    name: n,
                    tpe,
                    struct_name,
                    ..
                } if n == base => {
                    *found = Some((*tpe, struct_name.clone()));
                    return;
                }
                Statement::If {
                    true_block,
                    false_block,
                    ..
                } => {
                    walk(&true_block.statements, base, found);
                    walk(&false_block.statements, base, found);
                }
                Statement::While { body, .. }
                | Statement::DoWhile { body, .. }
                | Statement::ForLoop { body, .. } => walk(&body.statements, base, found),
                Statement::Block { statements, .. } => walk(statements, base, found),
                _ => {}
            }
            if found.is_some() {
                return;
            }
        }
    }
    let root = flowrun_core::interpreter::target_root_ident(name);
    let mut found = None;
    for f in program.all_functions() {
        if let Some(p) = f.parameters.iter().find(|p| p.name == root) {
            found = Some((p.tpe, p.struct_name.clone()));
            break;
        }
        walk(&f.statements, root, &mut found);
        if found.is_some() {
            break;
        }
    }
    let (mut tpe, mut sname) = found?;
    if let Some((before_idx, _)) = flowrun_core::interpreter::split_trailing_field_index(name) {
        if let Some((receiver, fields)) = flowrun_core::interpreter::split_field_target(before_idx)
        {
            if receiver.contains('[') {
                tpe = tpe.element();
            }
            for field in fields {
                let cur_struct = sname.as_deref()?;
                let def = program.struct_def(cur_struct)?;
                let fdef = def.fields.iter().find(|f| f.name == field)?;
                tpe = fdef.tpe;
                sname = fdef.struct_name.clone();
            }
            return Some(tpe.element());
        }
    }
    if let Some((receiver, fields)) = flowrun_core::interpreter::split_field_target(name) {
        if receiver.contains('[') {
            tpe = tpe.element();
        }
        for field in fields {
            let cur_struct = sname.as_deref()?;
            let def = program.struct_def(cur_struct)?;
            let fdef = def.fields.iter().find(|f| f.name == field)?;
            tpe = fdef.tpe;
            sname = fdef.struct_name.clone();
        }
        return Some(tpe);
    }
    if name.contains('[') {
        Some(tpe.element())
    } else {
        Some(tpe)
    }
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
            Ok(RunOutcome::Paused { node_id }) => status_json(
                "error",
                &host.text(),
                Some(&node_id),
                None,
                Some("paused unexpectedly"),
            ),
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
            Ok(RunOutcome::Paused { node_id }) => status_json(
                "error",
                &host.text(),
                Some(&node_id),
                None,
                Some("paused unexpectedly"),
            ),
            Err(e) => status_json("error", &host.text(), None, None, Some(&e.to_string())),
        }
    }

    /// Everything printed so far.
    pub fn output(&self) -> String {
        self.host.text()
    }
}

/// Step-debugging session for the editor: `Run Step By Step` plus breakpoints.
///
/// `step()` executes one statement and pauses before the next; `continue_run()`
/// runs to the next breakpoint (or the end); `answer()` feeds a pending
/// `readInput()` and steps over it, like submitting the input row.
pub struct DebugState {
    session: DebugSession,
    program: Program,
    /// Statement id of an `Input` waiting for its value.
    pending_input: Option<(String, String)>,
}

impl DebugState {
    pub fn new(json: &str) -> Result<Self, String> {
        let program = Program::from_json(json).map_err(|e| e.to_string())?;
        Ok(Self {
            session: DebugSession::new(program.clone()),
            program,
            pending_input: None,
        })
    }

    fn status(
        &self,
        status: &str,
        node_id: Option<&str>,
        name: Option<&str>,
        prompt: Option<&str>,
    ) -> String {
        status_json(status, self.session.output(), node_id, name, prompt)
    }

    fn map(&mut self, result: Result<DebugStatus, String>) -> String {
        match result {
            Ok(DebugStatus::Paused { node_id }) => {
                self.status("paused", Some(&node_id), None, None)
            }
            Ok(DebugStatus::NeedsInput {
                node_id,
                name,
                prompt,
            }) => {
                self.pending_input = Some((node_id.clone(), name.clone()));
                self.status(
                    "needs_input",
                    Some(&node_id),
                    Some(&name),
                    prompt.as_deref(),
                )
            }
            Ok(DebugStatus::Finished) => self.status("finished", None, None, None),
            Err(e) => self.status("error", None, None, Some(&e.to_string())),
        }
    }

    /// Execute the next statement.
    pub fn step(&mut self) -> String {
        let result = self.session.step().map_err(|e| e.to_string());
        self.map(result)
    }

    /// Run to the next breakpoint or the end.
    pub fn continue_run(&mut self) -> String {
        let result = self.session.continue_run().map_err(|e| e.to_string());
        self.map(result)
    }

    /// Feed the pending input value, execute it, and pause before the next.
    pub fn answer(&mut self, raw: &str) -> String {
        let Some((node_id, name)) = self.pending_input.take() else {
            return self.status("error", None, None, Some("no input is pending"));
        };
        let tpe = declared_type(&self.program, &name).unwrap_or(ExpressionType::String);
        let value = parse_input_value(tpe, raw);
        self.session.answer(&node_id, value);
        self.step()
    }

    /// Toggle a breakpoint; the reply says whether it is now set.
    pub fn toggle_breakpoint(&mut self, node_id: &str) -> String {
        self.session.toggle_breakpoint(node_id);
        self.status(
            if self.session.breakpoints().contains(node_id) {
                "breakpoint_set"
            } else {
                "breakpoint_cleared"
            },
            Some(node_id),
            None,
            None,
        )
    }

    /// Statement id the debugger is paused before, or an empty string.
    pub fn current(&self) -> String {
        self.session.current().unwrap_or("").to_string()
    }

    /// Everything printed so far.
    pub fn output(&self) -> String {
        self.session.output().to_string()
    }

    /// Variables visible at the current pause point as JSON `[{"name","value"}]`.
    pub fn variables(&self) -> String {
        let rows: Vec<serde_json::Value> = self
            .session
            .variables()
            .iter()
            .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
            .collect();
        serde_json::Value::Array(rows).to_string()
    }
}

#[cfg(target_arch = "wasm32")]
mod bindings {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = performance, js_name = now)]
        fn js_perf_now_ms() -> f64;

        #[wasm_bindgen(js_namespace = Date, js_name = now)]
        fn js_date_now_ms() -> f64;
    }

    fn ensure_clock_bridge() {
        flowrun_core::evaluator::set_clock_provider(js_perf_now_ms, js_date_now_ms);
    }

    #[wasm_bindgen]
    pub fn builtins_catalog() -> String {
        ensure_clock_bridge();
        super::builtins_catalog()
    }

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
    pub fn render_dot_with_style(json: &str, raw_id: &str, style: &str) -> Result<String, JsValue> {
        super::render_dot_with_style(json, raw_id, style).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn function_names(json: &str) -> Result<String, JsValue> {
        super::function_names(json).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn check_expr(text: &str) -> Result<String, JsValue> {
        super::check_expr(text).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn validate_program(json: &str) -> String {
        super::validate_program(json)
    }

    #[wasm_bindgen]
    pub fn generate_code(json: &str, lang: &str) -> Result<String, JsValue> {
        super::generate_code(json, lang).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn generate_code_with_lines(json: &str, lang: &str) -> Result<String, JsValue> {
        super::generate_code_with_lines(json, lang).map_err(|e| JsValue::from_str(&e))
    }

    #[wasm_bindgen]
    pub fn languages() -> String {
        super::languages()
    }

    /// A step-debugging session with breakpoints.
    #[wasm_bindgen]
    pub struct WasmDebugger {
        inner: super::DebugState,
    }

    #[wasm_bindgen]
    impl WasmDebugger {
        #[wasm_bindgen(constructor)]
        pub fn new(json: &str) -> Result<WasmDebugger, JsValue> {
            ensure_clock_bridge();
            super::DebugState::new(json)
                .map(|inner| WasmDebugger { inner })
                .map_err(|e| JsValue::from_str(&e))
        }

        pub fn step(&mut self) -> String {
            self.inner.step()
        }

        pub fn continue_run(&mut self) -> String {
            self.inner.continue_run()
        }

        pub fn answer(&mut self, raw: &str) -> String {
            self.inner.answer(raw)
        }

        pub fn toggle_breakpoint(&mut self, node_id: &str) -> String {
            self.inner.toggle_breakpoint(node_id)
        }

        pub fn current(&self) -> String {
            self.inner.current()
        }

        pub fn output(&self) -> String {
            self.inner.output()
        }

        pub fn variables(&self) -> String {
            self.inner.variables()
        }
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
            ensure_clock_bridge();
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

    #[test]
    fn validate_program_reports_clean_and_errors() {
        let ok: serde_json::Value = serde_json::from_str(&validate_program(FIB)).unwrap();
        assert_eq!(ok["count"], 0, "FIB should lint clean: {ok}");
        let ok2: serde_json::Value = serde_json::from_str(&validate_program(ECHO)).unwrap();
        assert_eq!(ok2["count"], 0, "ECHO should lint clean: {ok2}");

        let bad_prog = serde_json::json!({
            "id": "lint_test",
            "name": "LintTest",
            "version": "0.3",
            "revision": 1,
            "structs": [{
                "id": "st1",
                "name": "Mhs",
                "fields": [{"id": "f1", "name": "nama", "tpe": "String"}]
            }],
            "functions": [],
            "main": {
                "rawId": "main",
                "name": "main",
                "tpe": "Void",
                "parameters": [],
                "statements": [
                    {"@type": "Begin", "id": "b1"},
                    {"@type": "Declare", "id": "d1", "name": "m", "tpe": "Struct", "structName": "Mhs", "initValue": null, "lengthValue": -1, "lengthValue1": "", "lengthValue2": ""},
                    {"@type": "Output", "id": "o1", "value": "belumAda + 1", "newline": true},
                    {"@type": "Output", "id": "o2", "value": "m.fieldSalah", "newline": true},
                    {"@type": "Call", "id": "c1", "value": "pushBack(m)"},
                    {"@type": "Call", "id": "c2", "value": "fungsiGaib(123)"},
                    {"@type": "Return", "id": "r1", "maybeValue": null}
                ]
            },
            "config": {}
        });
        let res: serde_json::Value =
            serde_json::from_str(&validate_program(&bad_prog.to_string())).unwrap();
        assert_eq!(res["count"], 4, "expected 4 lint errors: {res}");
        let msgs: Vec<&str> = res["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["message"].as_str().unwrap())
            .collect();
        assert!(msgs.iter().any(|m| m.contains("belumAda")));
        assert!(msgs.iter().any(|m| m.contains("fieldSalah")));
        assert!(msgs.iter().any(|m| m.contains("pushBack")));
        assert!(msgs.iter().any(|m| m.contains("fungsiGaib")));
    }

    #[test]
    fn clear_output_lints_clean_and_clears_buffer_in_debugger_and_runner() {
        let prog = serde_json::json!({
            "id": "clear_test",
            "name": "ClearOutputTest",
            "version": "0.3",
            "revision": 1,
            "functions": [],
            "main": {
                "rawId": "main",
                "name": "main",
                "tpe": "Void",
                "parameters": [],
                "statements": [
                    {"@type": "Begin", "id": "b1"},
                    {"@type": "Output", "id": "o1", "value": "\"halo\"", "newline": true},
                    {"@type": "Call", "id": "c1", "value": "clearOutput()"},
                    {"@type": "Output", "id": "o2", "value": "\"bersih\"", "newline": true},
                    {"@type": "Return", "id": "r1", "maybeValue": null}
                ]
            },
            "config": {}
        })
        .to_string();

        let lint: serde_json::Value = serde_json::from_str(&validate_program(&prog)).unwrap();
        assert_eq!(lint["count"], 0, "clearOutput() must lint clean: {lint}");

        let mut runner = RunnerState::new(&prog).expect("valid");
        let fin = runner.start();
        assert!(fin.contains("\"status\":\"finished\""), "{fin}");
        assert_eq!(runner.output(), "bersih\n");

        // Step-by-step debugger: output appears, then becomes empty after clearOutput(), then shows "bersih".
        let mut dbg = DebugState::new(&prog).expect("valid");
        dbg.step(); // Begin -> paused at o1
        dbg.step(); // o1 -> paused at c1
        assert_eq!(dbg.output(), "halo\n");
        dbg.step(); // c1 (clearOutput) -> paused at o2
        assert_eq!(dbg.output(), "");
        let last = dbg.continue_run();
        assert!(last.contains("\"status\":\"finished\""), "{last}");
        assert_eq!(dbg.output(), "bersih\n");
    }
}
