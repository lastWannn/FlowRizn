//! Source-code generation: turn a `.flowrun` program into real code.
//!
//! Port of the Scala `codegen` package. The editor shows this text in the code
//! panel, so the output is compared line-for-line with the Scala generators
//! rather than executed — the interpreter is what runs a flowchart.
//!
//! One trait ([`CodeGen`]) holds the shared expression walk and the line/indent
//! bookkeeping; each target language supplies only its own statement spelling.

pub mod brace;
pub mod c;
pub mod cpp;
pub mod csharp;
pub mod golang;
pub mod java;
pub mod javascript;
pub mod kotlin;
pub mod language;
pub mod nodejs;
pub mod php;
pub mod python;
pub mod ruby;
pub mod scala;
pub mod swift;

use std::collections::BTreeMap;

use flowrun_core::SymbolTable;
use flowrun_core::{
    Atom, Block, Builtin, Expression, ExpressionType, Function, Program, Statement,
};
use flowrun_core::{Token, TokenType, Unary};

pub use brace::Brace;
pub use language::Language;

/// Generated text plus the source lines that belong to each statement id.
///
/// The editor uses the line numbers to highlight the statement currently being
/// executed, so both halves matter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodeGenRes {
    pub lines: Vec<String>,
    /// Statement id -> 1-based line numbers, in emission order.
    pub stmt_line_nums: BTreeMap<String, Vec<usize>>,
}

impl CodeGenRes {
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

/// Mutable emission state shared by every language.
pub struct Gen<'a> {
    pub program: &'a Program,
    pub lines: Vec<String>,
    pub stmt_line_nums: BTreeMap<String, Vec<usize>>,
    indent: usize,
    line_num: usize,
    /// Variable types, tracked with the same scope rules as the interpreter.
    pub sym: SymbolTable,
}

impl<'a> Gen<'a> {
    pub fn new(program: &'a Program) -> Self {
        Gen {
            program,
            lines: Vec::new(),
            stmt_line_nums: BTreeMap::new(),
            indent: 0,
            line_num: 1,
            sym: SymbolTable::new(),
        }
    }

    pub fn add_line(&mut self, text: &str) {
        self.add_line_for(text, "");
    }

    /// Append one chunk (possibly containing newlines) and attribute it to
    /// `stmt_id`.
    ///
    /// Mirrors `CodeGenerator.addLine`: the chunk is one `lines` element with the
    /// current indent applied to each of its lines, and `lineNum` advances once.
    /// Multi-line chunks therefore exist only for the C-family array
    /// initialisers, exactly like the Scala side.
    pub fn add_line_for(&mut self, text: &str, stmt_id: &str) {
        let pad = " ".repeat(self.indent);
        let indented = text
            .lines()
            .map(|line| format!("{pad}{line}"))
            .collect::<Vec<_>>()
            .join("\n");
        self.lines.push(indented);
        if !stmt_id.trim().is_empty() {
            self.stmt_line_nums
                .entry(stmt_id.to_string())
                .or_default()
                .push(self.line_num);
        }
        self.line_num += 1;
    }

    pub fn add_empty_line(&mut self) {
        self.lines.push(String::new());
        self.line_num += 1;
    }

    pub fn incr_indent(&mut self) {
        self.indent += 2;
    }

    pub fn decr_indent(&mut self) {
        self.indent = self.indent.saturating_sub(2);
    }

    pub fn enter_scope(&mut self, id: &str, name: &str) {
        self.sym.enter_scope(id, name);
    }

    pub fn exit_scope(&mut self) {
        self.sym.exit_scope();
    }

    pub fn declare(&mut self, id: &str, name: &str, tpe: ExpressionType) {
        let _ = self.sym.add_var(id, name, tpe, None);
    }

    pub fn declare_struct(
        &mut self,
        id: &str,
        name: &str,
        tpe: ExpressionType,
        struct_name: Option<String>,
    ) {
        let _ = self.sym.add_struct_var(id, name, tpe, struct_name, None);
    }

    /// Struct type name of a variable visible from the innermost scope outwards.
    pub fn var_struct_name(&self, name: &str) -> Option<String> {
        let base = flowrun_core::interpreter::target_root_ident(name);
        self.sym
            .get_symbol("", base)
            .ok()
            .and_then(|s| s.struct_name)
    }

    /// Type of a variable (or struct field chain like `mhs[i].nilai`) visible
    /// from the innermost scope outwards.
    pub fn var_type(&self, name: &str) -> Option<ExpressionType> {
        let root = flowrun_core::interpreter::target_root_ident(name);
        let sym = self.sym.get_symbol("", root).ok()?;
        let mut tpe = sym.tpe;
        let mut sname = sym.struct_name;
        if let Some((receiver, fields)) = flowrun_core::interpreter::split_field_target(name) {
            if receiver.contains('[') {
                tpe = tpe.element();
            }
            for field in fields {
                let def = self.program.struct_def(sname.as_deref()?)?;
                let f = def.fields.iter().find(|f| f.name == field)?;
                tpe = f.tpe;
                sname = f.struct_name.clone();
            }
            return Some(tpe);
        }
        Some(tpe)
    }

    pub fn finish(self) -> CodeGenRes {
        CodeGenRes {
            lines: self.lines,
            stmt_line_nums: self.stmt_line_nums,
        }
    }
}

/// A code-generation target.
pub trait CodeGen {
    fn generate(&self, g: &mut Gen<'_>) -> Result<(), String>;

    /// Override to translate keywords (`true` -> `True`).
    fn gen_token(&self, token: &Token) -> String {
        token.text.clone()
    }

    fn predef_fun(&self, builtin: Builtin, args: &[String]) -> String;

    fn fun_call(&self, name: &str, args: &[String]) -> String {
        format!("{name}({})", args.join(", "))
    }

    fn array_get(&self, name: &str, index: &str) -> String {
        format!("{name}[{index}]")
    }

    fn matrix_get(&self, name: &str, index1: &str, index2: &str) -> String {
        format!("{name}[{index1}][{index2}]")
    }

    fn field_get(&self, target: &str, field: &str) -> String {
        format!("{target}.{field}")
    }

    fn index_get(&self, target: &str, index: &str) -> String {
        format!("{target}[{index}]")
    }

    fn struct_construct(&self, name: &str, args: &[String]) -> String {
        format!("{name}({})", args.join(", "))
    }

    fn ident_prefix(&self) -> &str {
        ""
    }

    /// Emit a variable reference. Overridden where a language reserves a word
    /// FlowRun allows (`next` in Ruby) or prefixes variables (`$` in PHP).
    fn ident(&self, name: &str) -> String {
        format!("{}{}", self.ident_prefix(), self.var_name(name))
    }

    /// Escape a user identifier that is a keyword in this language.
    fn var_name(&self, name: &str) -> String {
        name.to_string()
    }

    /// Parse FlowRun expression text and emit the target language's spelling.
    fn parse_gen_expr(&self, g: &mut Gen<'_>, expr: &str) -> Result<String, String> {
        let parsed = flowrun_core::parse_expression("dummy", expr).map_err(|e| e.to_string())?;
        Ok(self.gen_expression(g, &parsed))
    }

    fn gen_expression(&self, g: &mut Gen<'_>, expr: &Expression) -> String {
        let join = self.gen_token(&Token {
            tpe: TokenType::Or,
            text: "||".into(),
            pos: 0,
        });
        let mut parts = vec![self.gen_bool_or(g, &expr.bool_or_comparison)];
        for boc in &expr.bool_or_comparisons {
            parts.push(format!("{join} {}", self.gen_bool_or(g, boc)));
        }
        parts.join(" ")
    }

    fn gen_bool_or(&self, g: &mut Gen<'_>, e: &flowrun_core::BoolOrComparison) -> String {
        let join = self.gen_token(&Token {
            tpe: TokenType::And,
            text: "&&".into(),
            pos: 0,
        });
        let mut parts = vec![self.gen_bool_and(g, &e.bool_and_comparison)];
        for bac in &e.bool_and_comparisons {
            parts.push(format!("{join} {}", self.gen_bool_and(g, bac)));
        }
        parts.join(" ")
    }

    fn gen_bool_and(&self, g: &mut Gen<'_>, e: &flowrun_core::BoolAndComparison) -> String {
        let mut parts = vec![self.gen_num_comparison(g, &e.num_comparison)];
        for nc in &e.num_comparisons {
            parts.push(format!(
                "{} {}",
                nc.op.text,
                self.gen_num_comparison(g, &nc.num_comparison)
            ));
        }
        parts.join(" ")
    }

    fn gen_num_comparison(&self, g: &mut Gen<'_>, nc: &flowrun_core::NumComparison) -> String {
        let mut parts = vec![self.gen_term(g, &nc.term)];
        if let Some(opt) = &nc.terms {
            parts.push(format!("{} {}", opt.op.text, self.gen_term(g, &opt.term)));
        }
        parts.join(" ")
    }

    fn gen_term(&self, g: &mut Gen<'_>, term: &flowrun_core::Term) -> String {
        let mut parts = vec![self.gen_factor(g, &term.factor)];
        for f in &term.factors {
            parts.push(format!("{} {}", f.op.text, self.gen_factor(g, &f.factor)));
        }
        parts.join(" ")
    }

    fn gen_factor(&self, g: &mut Gen<'_>, factor: &flowrun_core::Factor) -> String {
        let mut parts = vec![self.gen_unary(g, &factor.unary)];
        for u in &factor.unaries {
            parts.push(format!("{} {}", u.op.text, self.gen_unary(g, &u.unary)));
        }
        parts.join(" ")
    }

    fn gen_unary(&self, g: &mut Gen<'_>, unary: &Unary) -> String {
        match unary {
            Unary::Prefixed { op, unary } => {
                let token_text = self.gen_token(op);
                if token_text.chars().all(|c| c.is_alphabetic()) {
                    format!("{token_text} {}", self.gen_unary(g, unary))
                } else {
                    format!("{token_text}{}", self.gen_unary(g, unary))
                }
            }
            Unary::Simple(atom) => self.gen_atom(g, atom),
        }
    }

    fn gen_atom(&self, g: &mut Gen<'_>, atom: &Atom) -> String {
        match atom {
            Atom::IntegerLit(v) => v.to_string(),
            Atom::RealLit(v) => fmt_java_double(*v),
            Atom::StringLit(v) => format!("\"{v}\""),
            Atom::Identifier(name) => self.ident(name),
            Atom::TrueLit => self.gen_token(&Token {
                tpe: TokenType::True,
                text: "true".into(),
                pos: 0,
            }),
            Atom::FalseLit => self.gen_token(&Token {
                tpe: TokenType::False,
                text: "false".into(),
                pos: 0,
            }),
            Atom::Parens(e) => format!("({})", self.gen_expression(g, e)),
            Atom::FunctionCall { name, arguments } => {
                let args: Vec<String> = arguments
                    .iter()
                    .map(|a| self.gen_expression(g, a))
                    .collect();
                match flowrun_core::builtins::lookup(name) {
                    Some(builtin) => self.predef_fun(builtin, &args),
                    None if g.program.struct_def(name).is_some() => {
                        self.struct_construct(name, &args)
                    }
                    None => self.fun_call(name, &args),
                }
            }
            Atom::ArrayIndexAccess { name, index_expr } => {
                let index = self.gen_expression(g, index_expr);
                self.array_get(name, &index)
            }
            Atom::MatrixIndexAccess {
                name,
                index_expr1,
                index_expr2,
            } => {
                let i1 = self.gen_expression(g, index_expr1);
                let i2 = self.gen_expression(g, index_expr2);
                self.matrix_get(name, &i1, &i2)
            }
            Atom::FieldAccess { target, field } => {
                let recv = self.gen_atom(g, target);
                self.field_get(&recv, field)
            }
            Atom::IndexExpr { target, index_expr } => {
                let recv = self.gen_atom(g, target);
                let idx = self.gen_expression(g, index_expr);
                self.index_get(&recv, &idx)
            }
        }
    }
}

/// Render a program with the requested language.
pub fn generate(program: &Program, lang: Language) -> Result<CodeGenRes, String> {
    let mut g = Gen::new(program);
    match lang {
        Language::Java => java::Java.generate(&mut g)?,
        Language::Javascript => javascript::Javascript.generate(&mut g)?,
        Language::Python => python::Python.generate(&mut g)?,
        Language::Scala => scala::Scala.generate(&mut g)?,
        Language::CSharp => csharp::CSharp.generate(&mut g)?,
        Language::CPlusPlus => cpp::CPlusPlus.generate(&mut g)?,
        Language::C => c::C.generate(&mut g)?,
        Language::Kotlin => kotlin::Kotlin.generate(&mut g)?,
        Language::Php => php::Php.generate(&mut g)?,
        Language::Swift => swift::Swift.generate(&mut g)?,
        Language::Ruby => ruby::Ruby.generate(&mut g)?,
        Language::NodeJs => nodejs::NodeJs.generate(&mut g)?,
        Language::Golang => golang::Golang.generate(&mut g)?,
    }
    Ok(g.finish())
}

/// Java's `Double.toString` shape: `1.0`, not `1`.
pub fn fmt_java_double(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e7 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

/// A class/object/module name from a project name.
///
/// Upstream only strips whitespace, which yields `Fibonacci10-FlowRun+Rust` — not
/// a valid identifier in any of these languages. Every non-alphanumeric becomes
/// `_`, and a leading digit gets a prefix.
pub fn code_identifier(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().filter(|c| !c.is_whitespace()) {
        out.push(if c.is_alphanumeric() || c == '_' {
            c
        } else {
            '_'
        });
    }
    match out.chars().next() {
        Some(c) if c.is_alphabetic() || c == '_' => out,
        _ => format!("C{out}"),
    }
}

/// `String.toIdentifier`: strip whitespace.
pub fn to_identifier(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The default init expression for a scalar declaration.
pub fn default_init(tpe: ExpressionType) -> &'static str {
    match tpe {
        ExpressionType::Integer => "0",
        ExpressionType::Real => "0.0",
        ExpressionType::String => "\"\"",
        ExpressionType::Boolean => "false",
        _ => "",
    }
}

/// Walk every block/statement of a program, innermost included.
pub fn each_statement<'a>(program: &'a Program, mut f: impl FnMut(&'a Statement)) {
    for function in program.all_functions() {
        for stmt in &function.statements {
            walk(stmt, &mut f);
        }
    }
}

fn walk<'a>(stmt: &'a Statement, f: &mut impl FnMut(&'a Statement)) {
    f(stmt);
    match stmt {
        Statement::Block { statements, .. } => {
            for s in statements {
                walk(s, f);
            }
        }
        Statement::If {
            true_block,
            false_block,
            ..
        } => {
            for s in &true_block.statements {
                walk(s, f);
            }
            for s in &false_block.statements {
                walk(s, f);
            }
        }
        Statement::While { body, .. }
        | Statement::DoWhile { body, .. }
        | Statement::ForLoop { body, .. } => {
            for s in &body.statements {
                walk(s, f);
            }
        }
        _ => {}
    }
}

/// Program-level predicates the generators branch on.
pub trait ProgramExt {
    fn has_inputs(&self) -> bool;
    fn uses_builtin(&self, builtin: Builtin) -> bool;
    fn uses_any_builtin(&self, targets: &[Builtin]) -> bool;
}

fn expr_uses_any_builtin(expr: &Expression, targets: &[Builtin]) -> bool {
    fn atom_uses(atom: &Atom, targets: &[Builtin]) -> bool {
        match atom {
            Atom::Parens(inner) => expr_uses_any_builtin(inner, targets),
            Atom::ArrayIndexAccess { index_expr, .. } => expr_uses_any_builtin(index_expr, targets),
            Atom::MatrixIndexAccess {
                index_expr1,
                index_expr2,
                ..
            } => {
                expr_uses_any_builtin(index_expr1, targets)
                    || expr_uses_any_builtin(index_expr2, targets)
            }
            Atom::FunctionCall { name, arguments } => {
                if let Some(b) = flowrun_core::builtins::lookup(name) {
                    if targets.contains(&b) {
                        return true;
                    }
                }
                arguments.iter().any(|a| expr_uses_any_builtin(a, targets))
            }
            Atom::FieldAccess { target, .. } => atom_uses(target, targets),
            Atom::IndexExpr { target, index_expr } => {
                atom_uses(target, targets) || expr_uses_any_builtin(index_expr, targets)
            }
            _ => false,
        }
    }
    expr.collect_atoms()
        .into_iter()
        .any(|atom| atom_uses(atom, targets))
}

impl ProgramExt for Program {
    fn has_inputs(&self) -> bool {
        let mut has = false;
        each_statement(self, |s| {
            if matches!(s, Statement::Input { .. }) {
                has = true;
            }
        });
        has || self.uses_builtin(Builtin::ReadInput)
    }

    fn uses_builtin(&self, builtin: Builtin) -> bool {
        self.uses_any_builtin(&[builtin])
    }

    fn uses_any_builtin(&self, targets: &[Builtin]) -> bool {
        let mut found = false;
        each_statement(self, |s| {
            if found {
                return;
            }
            for expr in statement_expressions(s) {
                if let Ok(parsed) = flowrun_core::parse_expression("dummy", expr) {
                    if expr_uses_any_builtin(&parsed, targets) {
                        found = true;
                        break;
                    }
                }
            }
        });
        found
    }
}

/// Expression sources attached to one statement.
pub fn statement_expressions(stmt: &Statement) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    match stmt {
        Statement::Return { maybe_value, .. } => out.extend(maybe_value.as_deref()),
        Statement::Declare {
            init_value,
            length_value1,
            length_value2,
            ..
        } => {
            out.extend(init_value.as_deref());
            out.push(length_value1);
            out.push(length_value2);
        }
        Statement::Assign { value, .. }
        | Statement::Call { value, .. }
        | Statement::Output { value, .. } => out.push(value),
        Statement::If { condition, .. }
        | Statement::While { condition, .. }
        | Statement::DoWhile { condition, .. } => out.push(condition),
        Statement::ForLoop {
            start, incr, end, ..
        } => {
            out.push(start);
            out.push(incr);
            out.push(end);
        }
        _ => {}
    }
    out.retain(|e| !e.trim().is_empty());
    out
}

/// First statement id of a block, used for the header line attribution.
pub fn first_id(statements: &[Statement]) -> String {
    statements
        .first()
        .map(|s| s.id().to_string())
        .unwrap_or_default()
}

/// Empty body guard: `true` when a block emits nothing.
pub fn is_empty_block(block: &Block) -> bool {
    block.statements.is_empty()
}

/// Parameter list helper for languages that only list names.
pub fn param_names(function: &Function) -> String {
    function
        .parameters
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
