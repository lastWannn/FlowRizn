//! Shared statement walker for the brace-and-semicolon languages.
//!
//! C, C++, C#, Kotlin, Scala, PHP and Swift differ only in their spelling of the
//! same skeleton, so they supply a [`Brace`] spec and reuse this walker. The
//! walker itself is a straight port of the statement match in
//! `JavaGenerator`/`KotlinGenerator`/… — declaration, assignment, call, input,
//! output, the four control-flow forms and a comment.

use crate::{CodeGen, Gen};
use flowrun_core::{Builtin, Expression, ExpressionType, Statement};

/// Everything a brace language has to answer for itself.
pub trait Brace: CodeGen {
    /// Imports / using lines, emitted before anything else.
    fn prelude(&self, _g: &mut Gen<'_>) -> Result<(), String> {
        Ok(())
    }

    /// Optional user-defined `struct` / record definitions emitted before `main`.
    fn emit_structs(&self, _g: &mut Gen<'_>) {}

    /// Optional helper functions or forward declarations emitted before `main`.
    fn emit_helpers(&self, _g: &mut Gen<'_>) {}

    /// Emit a single `Output` statement directly from its raw expression source.
    /// Defaults to parsing the expression and calling [`Self::output_line_typed`].
    fn output_expr_line(
        &self,
        g: &mut Gen<'_>,
        expr_src: &str,
        newline: bool,
    ) -> Result<String, String> {
        let gen_value = self.parse_gen_expr(g, expr_src)?;
        Ok(self.output_line_typed(g, &gen_value, newline))
    }

    /// Optional wrapper around main and the functions (a class or an object).
    fn root_open(&self, _g: &mut Gen<'_>) -> Option<String> {
        None
    }

    fn root_close(&self) -> Option<String> {
        None
    }

    /// Extra statements the host needs at the end of `main` (`return 0;`).
    fn main_footer(&self) -> Vec<String> {
        Vec::new()
    }

    fn main_header(&self) -> String;

    /// `false` for languages whose `main` is bare top-level statements (Node).
    fn main_wrapper(&self) -> bool {
        true
    }

    fn function_header(&self, g: &Gen<'_>, f: &flowrun_core::Function) -> String;

    fn declare_line(&self, g: &Gen<'_>, name: &str, tpe: ExpressionType, init: &str) -> String;

    fn assign_line(&self, name: &str, value: &str) -> String;

    fn call_line(&self, value: &str) -> String;

    fn output_line(&self, value: &str, newline: bool) -> String;

    /// Print statement with access to the symbol table, for languages whose
    /// format specifier depends on the value's type (C's `printf`).
    fn output_line_typed(&self, _g: &Gen<'_>, value: &str, newline: bool) -> String {
        self.output_line(value, newline)
    }

    fn comment_line(&self, text: &str) -> String;

    /// Comment emission; Ruby's `=begin`/`=end` spans three lines upstream.
    fn comment_lines(&self, text: &str) -> Vec<String> {
        vec![self.comment_line(text)]
    }

    /// `return` statement text. Scala's function value is the last expression
    /// (no keyword, no semicolon); Swift/Kotlin drop the semicolon.
    fn return_line(&self, value: &str) -> String {
        format!("return {value};")
    }

    /// The original Ruby generator emits helper functions before `main`.
    fn functions_first(&self) -> bool {
        false
    }

    /// Closes an `if` / `while` / `for` body. Ruby uses `end`, everything else `}`.
    fn block_end(&self) -> &'static str {
        "}"
    }

    fn if_header(&self, cond: &str) -> String {
        format!("if ({cond}) {{")
    }

    fn else_header(&self) -> String {
        "} else {".to_string()
    }

    fn while_header(&self, cond: &str) -> String {
        format!("while ({cond}) {{")
    }

    fn do_header(&self) -> String {
        "do {".to_string()
    }

    fn do_footer(&self, cond: &str) -> String {
        format!("}} while ({cond});")
    }

    fn for_header(&self, var: &str, start: &str, end: &str, incr: &str) -> String {
        format!("for (int {var} = {start}; {var} <= {end}; {var} += {incr}) {{")
    }

    fn input_lines(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        prompt: Option<&str>,
    ) -> Result<Vec<String>, String>;

    /// Initialiser text for a declaration. `name` is passed because the C family
    /// expands an array declaration into a declaration plus a zeroing loop.
    fn decl_init(
        &self,
        g: &mut Gen<'_>,
        name: &str,
        tpe: ExpressionType,
        init_value: Option<&str>,
        len1: &str,
        len2: &str,
    ) -> Result<String, String>;
}

/// Emit a program using a brace language spec.
pub fn generate_gen<L: Brace>(lang: &L, g: &mut Gen<'_>) -> Result<(), String> {
    lang.prelude(g)?;
    let root_open = lang.root_open(g);
    if let Some(line) = root_open {
        g.add_line(&line);
        g.incr_indent();
    }

    lang.emit_structs(g);
    lang.emit_helpers(g);

    let funcs: Vec<flowrun_core::Function> = g.program.functions.clone();
    if lang.functions_first() {
        for function in &funcs {
            gen_function(lang, g, function)?;
        }
        gen_main(lang, g)?;
    } else {
        gen_main(lang, g)?;
        for function in &funcs {
            gen_function(lang, g, function)?;
        }
    }

    if let Some(line) = lang.root_close() {
        g.decr_indent();
        g.add_line(&line);
    }
    Ok(())
}

fn gen_main<L: Brace>(lang: &L, g: &mut Gen<'_>) -> Result<(), String> {
    let function = g.program.main.clone();
    g.enter_scope(&function.id(), &function.name);
    let first = crate::first_id(&function.statements);
    if lang.main_wrapper() {
        g.add_empty_line();
        g.add_line_for(&lang.main_header(), &first);
        g.incr_indent();
    }
    for stmt in &function.statements {
        gen_statement(lang, g, stmt)?;
    }
    if lang.main_wrapper() {
        for line in lang.main_footer() {
            g.add_line(&line);
        }
        g.decr_indent();
        let end = lang.block_end();
        g.add_line_for(end, &first);
    }
    g.exit_scope();
    Ok(())
}

fn gen_function<L: Brace>(
    lang: &L,
    g: &mut Gen<'_>,
    function: &flowrun_core::Function,
) -> Result<(), String> {
    g.enter_scope(&function.id(), &function.name);
    for p in &function.parameters {
        let _ = g
            .sym
            .add_struct_var(&function.id(), &p.name, p.tpe, p.struct_name.clone(), None);
    }
    let first = crate::first_id(&function.statements);
    let header = lang.function_header(g, function);
    g.add_empty_line();
    g.add_line_for(&header, &first);
    g.incr_indent();
    for stmt in &function.statements {
        gen_statement(lang, g, stmt)?;
    }
    g.decr_indent();
    let end = lang.block_end();
    g.add_line_for(end, &function.id());
    g.exit_scope();
    Ok(())
}

pub fn gen_statement<L: Brace>(lang: &L, g: &mut Gen<'_>, stmt: &Statement) -> Result<(), String> {
    match stmt {
        Statement::Begin { .. } => {}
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
            g.declare_struct(id, name, *tpe, struct_name.clone());
            let local = lang.var_name(name);
            let len1 = if length_value1.trim().is_empty() && (tpe.is_array() || tpe.is_matrix()) {
                "0"
            } else {
                length_value1.as_str()
            };
            let len2 = if length_value2.trim().is_empty() && tpe.is_matrix() {
                "0"
            } else {
                length_value2.as_str()
            };
            let init = lang.decl_init(g, &local, *tpe, init_value.as_deref(), len1, len2)?;
            let line = lang.declare_line(g, &local, *tpe, &init);
            g.add_line_for(&line, id);
        }
        Statement::Assign { id, name, value } => {
            // Upstream parses the assign target as an expression, so matrix
            // writes pick up the language's own index syntax (`m(1)(2)`, `m[1, 2]`).
            let local = lang.parse_gen_expr(g, name)?;
            let gen_value = lang.parse_gen_expr(g, value)?;
            let line = lang.assign_line(&local, &gen_value);
            g.add_line_for(&line, id);
        }
        Statement::Call { id, value } => {
            let gen_value = lang.parse_gen_expr(g, value)?;
            let line = lang.call_line(&gen_value);
            g.add_line_for(&line, id);
        }
        Statement::Input { id, name, prompt } => {
            let prompt = prompt.clone().or_else(|| {
                g.program
                    .config
                    .use_input_prompt
                    .then(|| format!("Please enter {}: ", name))
            });
            let local = lang.var_name(name);
            for line in lang.input_lines(g, &local, prompt.as_deref())? {
                g.add_line_for(&line, id);
            }
        }
        Statement::Output { id, value, newline } => {
            let line = lang.output_expr_line(g, value, *newline)?;
            g.add_line_for(&line, id);
        }
        Statement::Block { statements, .. } => block(lang, g, statements)?,
        Statement::Return { id, maybe_value } => {
            if let Some(value) = maybe_value {
                let gen_value = lang.parse_gen_expr(g, value)?;
                g.add_line_for(&lang.return_line(&gen_value), id);
            }
        }
        Statement::If {
            id,
            condition,
            true_block,
            false_block,
        } => {
            let cond = lang.parse_gen_expr(g, condition)?;
            let header = lang.if_header(&cond);
            g.add_line_for(&header, id);
            block(lang, g, &true_block.statements)?;
            let else_line = lang.else_header();
            g.add_line_for(&else_line, id);
            block(lang, g, &false_block.statements)?;
            let end = lang.block_end();
            g.add_line_for(end, id);
        }
        Statement::While {
            id,
            condition,
            body,
        } => {
            let cond = lang.parse_gen_expr(g, condition)?;
            let header = lang.while_header(&cond);
            g.add_line_for(&header, id);
            block(lang, g, &body.statements)?;
            let end = lang.block_end();
            g.add_line_for(end, id);
        }
        Statement::DoWhile {
            id,
            condition,
            body,
        } => {
            let cond = lang.parse_gen_expr(g, condition)?;
            let header = lang.do_header();
            g.add_line_for(&header, id);
            block(lang, g, &body.statements)?;
            let footer = lang.do_footer(&cond);
            g.add_line_for(&footer, id);
        }
        Statement::ForLoop {
            id,
            var_name,
            start,
            incr,
            end,
            body,
        } => {
            let gen_start = lang.parse_gen_expr(g, start)?;
            let gen_incr = lang.parse_gen_expr(g, incr)?;
            let gen_end = lang.parse_gen_expr(g, end)?;
            let header = lang.for_header(var_name, &gen_start, &gen_end, &gen_incr);
            g.add_line_for(&header, id);
            block(lang, g, &body.statements)?;
            let end = lang.block_end();
            g.add_line_for(end, id);
        }
        Statement::Comment { id, text } => {
            for line in lang.comment_lines(text) {
                g.add_line_for(&line, id);
            }
        }
    }
    Ok(())
}

fn block<L: Brace>(lang: &L, g: &mut Gen<'_>, statements: &[Statement]) -> Result<(), String> {
    g.incr_indent();
    for child in statements {
        gen_statement(lang, g, child)?;
    }
    g.decr_indent();
    Ok(())
}

/// Scalar default initialiser shared by the C family.
pub fn scalar_init(
    g: &mut Gen<'_>,
    lang: &impl Brace,
    init_value: Option<&str>,
    default: &str,
) -> Result<String, String> {
    lang.parse_gen_expr(g, init_value.unwrap_or(default))
}

/// Type name used by `gen_type` implementations.
pub fn type_name(tpe: ExpressionType) -> &'static str {
    tpe.as_str()
}

/// Convenience for languages whose `Length` is plain `.length`.
pub fn simple_length(args: &[String]) -> String {
    format!("{}.length()", args.first().cloned().unwrap_or_default())
}

/// Argument accessor shared by the `predef_fun` impls.
pub fn arg(args: &[String], i: usize) -> String {
    args.get(i).cloned().unwrap_or_default()
}

/// Parse an expression once, for the `uses_builtin`-style probes.
pub fn parse(src: &str) -> Option<Expression> {
    flowrun_core::parse_expression("dummy", src).ok()
}

/// Is this builtin referenced anywhere in a program?
pub fn program_uses(program: &flowrun_core::Program, builtin: Builtin) -> bool {
    crate::ProgramExt::uses_builtin(program, builtin)
}
